#![cfg(feature = "sso")]

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use axum::{
    Extension, Json, Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
    routing::{get, post},
};
use rapid_server::sso::{
    AccessPolicy, ClientSecret, Config, Identity, Mode, protect_with_store,
    store::{AccountStore, SqliteAccountStore},
    token::{
        LILYCO_TOKEN_PREFIX, SessionEnvelope, now_unix, sign_stateless, sign_webhook_signature,
    },
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::RwLock};
use tower::ServiceExt;

const SESSION_SECRET: &str = "rapid-test-session-secret-0123456789abcdef";
const WEBHOOK_SECRET: &str = "rapid-test-webhook-secret-0123456789abcdef";
const LILYCO_SECRET: &str = "lilyco-test-ls2-secret-0123456789abcdef";

#[derive(Clone)]
struct MockAccountState {
    mode: Arc<RwLock<MockUpstream>>,
    hits: Arc<AtomicU32>,
}

#[derive(Clone)]
enum MockUpstream {
    Active {
        id: String,
        username: String,
        email: String,
        plan: String,
        roles: Vec<String>,
    },
    Unauthorized,
    Degraded,
}

async fn spawn_mock_lilyco(initial: MockUpstream) -> (String, MockAccountState) {
    let state = MockAccountState {
        mode: Arc::new(RwLock::new(initial)),
        hits: Arc::new(AtomicU32::new(0)),
    };
    let app = Router::new().route(
        "/api/v1/account/session",
        get({
            let state = state.clone();
            move |headers: HeaderMap| {
                let state = state.clone();
                async move {
                    state.hits.fetch_add(1, Ordering::SeqCst);
                    let auth = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    if !auth.starts_with("Bearer ") {
                        return (StatusCode::UNAUTHORIZED, Json(json!({ "ok": false })));
                    }
                    match state.mode.read().await.clone() {
                        MockUpstream::Active {
                            id,
                            username,
                            email,
                            plan,
                            roles,
                        } => (
                            StatusCode::OK,
                            Json(json!({
                                "ok": true,
                                "id": id,
                                "user": {
                                    "id": id,
                                    "username": username,
                                    "email": email,
                                    "plan": plan,
                                    "expire_at": 1_893_456_000,
                                    "roles": roles,
                                }
                            })),
                        ),
                        MockUpstream::Unauthorized => {
                            (StatusCode::UNAUTHORIZED, Json(json!({ "ok": false })))
                        }
                        MockUpstream::Degraded => (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(json!({ "ok": false, "error": "d1_quota" })),
                        ),
                    }
                }
            }
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), state)
}

fn make_ls2(uid: &str, username: &str, email: &str, iat: i64, exp: i64) -> String {
    sign_stateless(
        LILYCO_SECRET,
        LILYCO_TOKEN_PREFIX,
        &json!({
            "uid": uid,
            "u": username,
            "e": email,
            "iat": iat,
            "exp": exp,
        }),
    )
    .expect("sign ls2")
}

async fn read_json(res: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    serde_json::from_slice(&bytes).expect("parse json")
}

#[tokio::test]
async fn lilyco_ls2_cookie_sync_anti_shadowing_csrf_and_graceful_fallback() {
    let (account_origin, mock) = spawn_mock_lilyco(MockUpstream::Active {
        id: "42".into(),
        username: "alice-pro".into(),
        email: "alice@lilyco42.top".into(),
        plan: "pro".into(),
        roles: vec!["pro".into()],
    })
    .await;

    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("accounts.sqlite3");
    let store: Arc<dyn AccountStore> =
        Arc::new(SqliteAccountStore::open(&db_path).expect("open sqlite"));

    let mut config = Config::lilyco(
        "http://127.0.0.1:5173",
        account_origin.clone(),
        AccessPolicy::Authenticated,
    );
    config.mode = Mode::Lilyco {
        account_origin: account_origin.clone(),
        cookie_name: "lilyco_session".into(),
        session_secret: Some(ClientSecret::new(LILYCO_SECRET.into())),
        login_url: None,
    };
    config.sync_ttl = Duration::from_secs(60);
    config.webhook_secret = Some(ClientSecret::new(WEBHOOK_SECRET.into()));

    let app = Router::new()
        .route(
            "/api/whoami",
            get(|Extension(id): Extension<Identity>| async move {
                Json(json!({
                    "account_key": id.account_key(),
                    "display_name": id.display_name(),
                    "plan": id.plan,
                }))
            }),
        )
        .route(
            "/api/action",
            post(|Extension(id): Extension<Identity>| async move {
                Json(json!({ "ok": true, "subject": id.subject }))
            }),
        );

    let router = protect_with_store(app, config, store.clone())
        .await
        .expect("protect");

    let now = now_unix();
    let ls2 = make_ls2("42", "alice", "alice@lilyco42.top", now, now + 3600);

    // 1. Duplicate stale host-only cookie MUST NOT shadow a valid .lilyco42.top ls2 cookie.
    let req = Request::builder()
        .uri("/auth/me")
        .header(
            header::COOKIE,
            format!("lilyco_session=stale-invalid; lilyco_session={ls2}"),
        )
        .body(Body::empty())
        .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let me = read_json(res).await;
    assert_eq!(me["subject"], "42");
    assert_eq!(me["username"], "alice-pro");
    assert_eq!(me["plan"], "pro");
    assert_eq!(mock.hits.load(Ordering::SeqCst), 1);

    // 2. Second request within sync_ttl hits cache (0 extra upstream calls).
    let req = Request::builder()
        .uri("/api/whoami")
        .header(header::COOKIE, format!("lilyco_session={ls2}"))
        .body(Body::empty())
        .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = read_json(res).await;
    assert_eq!(body["account_key"], format!("{account_origin}|42"));
    assert_eq!(mock.hits.load(Ordering::SeqCst), 1);

    // 3. Cookie POST requires matching Origin (CSRF), whereas Bearer CLI POST works without Origin.
    let cookie_post = Request::builder()
        .method(Method::POST)
        .uri("/api/action")
        .header(header::COOKIE, format!("lilyco_session={ls2}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        router.clone().oneshot(cookie_post).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );

    let bearer_post = Request::builder()
        .method(Method::POST)
        .uri("/api/action")
        .header(header::AUTHORIZATION, format!("Bearer {ls2}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        router.clone().oneshot(bearer_post).await.unwrap().status(),
        StatusCode::OK
    );

    // 4. Upstream updates plan -> POST /auth/sync refreshes immediately and updates SQLite store.
    *mock.mode.write().await = MockUpstream::Active {
        id: "42".into(),
        username: "alice-max".into(),
        email: "alice@lilyco42.top".into(),
        plan: "enterprise".into(),
        roles: vec!["pro".into(), "admin".into()],
    };
    let sync_req = Request::builder()
        .method(Method::POST)
        .uri("/auth/sync")
        .header(header::ORIGIN, "http://127.0.0.1:5173")
        .header(header::COOKIE, format!("lilyco_session={ls2}"))
        .body(Body::empty())
        .unwrap();
    let sync_res = router.clone().oneshot(sync_req).await.unwrap();
    assert_eq!(sync_res.status(), StatusCode::OK);
    let synced = read_json(sync_res).await;
    assert_eq!(synced["username"], "alice-max");
    assert_eq!(synced["plan"], "enterprise");

    let persisted = store
        .get(&account_origin, "42")
        .await
        .expect("sqlite get")
        .expect("account persisted");
    assert_eq!(persisted.identity.username.as_deref(), Some("alice-max"));
    assert_eq!(persisted.identity.plan.as_deref(), Some("enterprise"));

    // 5. Upstream degrades (503 D1 quota): verified ls2.* STILL authenticates gracefully!
    *mock.mode.write().await = MockUpstream::Degraded;
    let ls2_new = make_ls2("99", "bob-offline", "bob@lilyco42.top", now, now + 3600);
    let req = Request::builder()
        .uri("/auth/me")
        .header(header::COOKIE, format!("lilyco_session={ls2_new}"))
        .body(Body::empty())
        .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bob = read_json(res).await;
    assert_eq!(bob["subject"], "99");
    assert_eq!(bob["username"], "bob-offline");

    // 6. Upstream explicitly returns 401 -> rejected (no stale trust).
    *mock.mode.write().await = MockUpstream::Unauthorized;
    let ls2_banned = make_ls2("100", "banned", "banned@lilyco42.top", now, now + 3600);
    let req = Request::builder()
        .uri("/auth/me")
        .header(header::COOKIE, format!("lilyco_session={ls2_banned}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        router.clone().oneshot(req).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn webhook_sync_updates_roles_revokes_and_deletes_across_restarts() {
    let (account_origin, _mock) = spawn_mock_lilyco(MockUpstream::Active {
        id: "7".into(),
        username: "carol".into(),
        email: "carol@lilyco42.top".into(),
        plan: "pro".into(),
        roles: vec!["editor".into()],
    })
    .await;

    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("sync.sqlite3");

    let build_instance = |db: std::path::PathBuf, account: String| async move {
        let mut config = Config::lilyco(
            "http://127.0.0.1:5174",
            account.clone(),
            AccessPolicy::Roles(BTreeSet::from(["editor".into()])),
        );
        config.mode = Mode::Lilyco {
            account_origin: account,
            cookie_name: "lilyco_session".into(),
            session_secret: Some(ClientSecret::new(LILYCO_SECRET.into())),
            login_url: None,
        };
        config.webhook_secret = Some(ClientSecret::new(WEBHOOK_SECRET.into()));
        config.session_secret = Some(ClientSecret::new(SESSION_SECRET.into()));
        let store: Arc<dyn AccountStore> =
            Arc::new(SqliteAccountStore::open(&db).expect("open sqlite"));
        let app = Router::new().route("/api/ping", get(|| async { StatusCode::OK }));
        (
            protect_with_store(app, config, store.clone())
                .await
                .expect("protect"),
            store,
        )
    };

    let (instance_a, store_a) = build_instance(db_path.clone(), account_origin.clone()).await;
    let now = now_unix();
    let ls2 = make_ls2("7", "carol", "carol@lilyco42.top", now, now + 3600);

    // Carol starts with role `editor` -> allowed.
    let res = instance_a
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/ping")
                .header(header::COOKIE, format!("lilyco_session={ls2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Unsigned webhook is rejected with 401.
    let update_payload = serde_json::to_vec(&json!({
        "event": "account.updated",
        "issuer": account_origin,
        "subject": "7",
        "username": "carol-viewer",
        "roles": ["viewer"],
    }))
    .unwrap();
    let bad_hook = Request::builder()
        .method(Method::POST)
        .uri("/auth/sso/sync")
        .header("x-rapid-signature", "sha256=deadbeef")
        .body(Body::from(update_payload.clone()))
        .unwrap();
    assert_eq!(
        instance_a.clone().oneshot(bad_hook).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    // Signed `account.updated` downgrades Carol's role from `editor` -> `viewer`.
    let sig = sign_webhook_signature(WEBHOOK_SECRET, &update_payload);
    let good_hook = Request::builder()
        .method(Method::POST)
        .uri("/auth/sso/sync")
        .header("x-rapid-signature", sig)
        .body(Body::from(update_payload))
        .unwrap();
    assert_eq!(
        instance_a
            .clone()
            .oneshot(good_hook)
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );

    // Instance B (fresh memory, shared SQLite DB) immediately enforces the downgraded role (403)!
    let (instance_b, _store_b) = build_instance(db_path.clone(), account_origin.clone()).await;
    let res = instance_b
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/ping")
                .header(header::COOKIE, format!("lilyco_session={ls2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Signed `account.deleted` wipes PII from SQLite AND keeps revocation tombstone.
    let delete_payload = serde_json::to_vec(&json!({
        "event": "account.deleted",
        "issuer": account_origin,
        "subject": "7",
    }))
    .unwrap();
    let del_sig = sign_webhook_signature(WEBHOOK_SECRET, &delete_payload);
    let del_hook = Request::builder()
        .method(Method::POST)
        .uri("/auth/sso/sync")
        .header("x-rapid-signature", del_sig)
        .body(Body::from(delete_payload))
        .unwrap();
    assert_eq!(
        instance_b.clone().oneshot(del_hook).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );

    // Profile PII is gone, revocation is persisted, and Carol's token is now 401 Unauthorized.
    assert!(
        store_a
            .get(&account_origin, "7")
            .await
            .expect("get")
            .is_none()
    );
    assert!(
        store_a
            .is_revoked(&account_origin, "7", now)
            .await
            .expect("revoked")
    );
    let res = instance_b
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/ping")
                .header(header::COOKIE, format!("lilyco_session={ls2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn stateless_session_envelope_roundtrip_and_tamper_resistance() {
    let now = now_unix();
    let mut id = Identity::minimal("https://issuer.example.org", "u-1");
    id.username = Some("tester".into());
    id.roles = vec!["member".into()];
    let env = SessionEnvelope {
        identity: id.clone(),
        iat: now,
        exp: now + 300,
    };
    let sealed = env.seal(SESSION_SECRET).expect("seal");
    assert!(sealed.starts_with("rs1."));

    let opened = SessionEnvelope::open(SESSION_SECRET, &sealed, now).expect("open");
    assert_eq!(opened.identity, id);

    // Expired token rejected.
    assert!(SessionEnvelope::open(SESSION_SECRET, &sealed, now + 301).is_none());
    // Wrong secret rejected.
    assert!(SessionEnvelope::open("different-secret-0123456789abcdef", &sealed, now).is_none());
    // Tampered token rejected.
    let mut tampered = sealed.clone();
    tampered.push('x');
    assert!(SessionEnvelope::open(SESSION_SECRET, &tampered, now).is_none());
}
