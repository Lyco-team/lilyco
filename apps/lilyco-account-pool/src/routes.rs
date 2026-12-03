use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::{verify_admin, CurrentUser, PoolApiKey};
use crate::crypto::{encrypt, hash_api_key, random_api_key};
use crate::error::{ApiError, Result};
use crate::providers::checkin_account;
use crate::state::AppStateRef;

pub fn build_router(state: AppStateRef) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/me", get(me))
        .route("/api/v1/pools/me", get(my_pool))
        .route("/api/v1/accounts", get(list_accounts).post(create_account))
        .route(
            "/api/v1/accounts/{id}",
            axum::routing::patch(update_account).delete(delete_account),
        )
        .route("/api/v1/checkin/run", post(run_checkin))
        .route("/api/v1/checkin/runs", get(list_checkin_runs))
        .route(
            "/api/v1/api-keys",
            get(list_api_keys).post(create_api_key_route),
        )
        .route("/api/v1/api-keys/{id}", delete(revoke_api_key_route))
        .route("/api/v1/agent/accounts", get(list_agent_accounts))
        .route("/api/v1/agent/checkin", post(agent_checkin))
        .route(
            "/api/v1/admin/schedule/config",
            get(get_schedule).post(update_schedule),
        )
        .with_state(state)
}

async fn health(State(st): State<AppStateRef>) -> Result<Json<serde_json::Value>> {
    let db = st.db.health()?;
    Ok(Json(json!({
        "ok": true,
        "service": "lilyco-account-pool",
        "env": st.config.env,
        "version": env!("CARGO_PKG_VERSION"),
        "db": db,
    })))
}

async fn me(State(st): State<AppStateRef>, user: CurrentUser) -> Result<Json<serde_json::Value>> {
    let (u, _) = st.db.ensure_user_and_pool(&user.username)?;
    Ok(ok(json!({
        "user_id": u.id,
        "username": u.username,
        "display_name": u.username,
    })))
}

async fn my_pool(
    State(st): State<AppStateRef>,
    user: CurrentUser,
) -> Result<Json<serde_json::Value>> {
    let (user, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let (_, total) = st.db.list_accounts(pool.id, None, 1, 0)?;
    Ok(ok(json!({
        "user_id": user.id,
        "pool": {
            "id": pool.id,
            "name": pool.name,
            "status": "active",
            "account_count": total,
        },
    })))
}

#[derive(Debug, Deserialize)]
struct AccountQuery {
    #[serde(default = "default_status")]
    status: String,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default, deserialize_with = "deserialize_offset")]
    offset: i64,
}

fn default_status() -> String {
    "all".into()
}
fn default_limit() -> i64 {
    50
}
fn deserialize_offset<'de, D>(de: D) -> std::result::Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let n = Option::<i64>::deserialize(de)?;
    Ok(n.unwrap_or(0))
}

async fn list_accounts(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Query(q): Query<AccountQuery>,
) -> Result<Json<serde_json::Value>> {
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let limit = q.limit.clamp(1, 200);
    let (items, total) = st
        .db
        .list_accounts(pool.id, Some(&q.status), limit, q.offset.max(0))?;
    Ok(ok(json!({ "items": items, "total": total })))
}

#[derive(Debug, Deserialize)]
struct CreateAccountRequest {
    provider: String,
    label: String,
    secret: String,
}

async fn create_account(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Json(body): Json<CreateAccountRequest>,
) -> Result<Json<serde_json::Value>> {
    validate_common(&body.provider, &body.label, &body.secret)?;
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let (ciphertext, nonce) = encrypt(body.secret.as_bytes(), &st.config.encryption_key)?;
    let account =
        st.db
            .create_account(pool.id, &body.provider, &body.label, &ciphertext, &nonce)?;
    Ok(ok(account))
}

#[derive(Debug, Deserialize)]
struct UpdateAccountRequest {
    label: Option<String>,
    status: Option<String>,
    secret: Option<String>,
}

async fn update_account(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<UpdateAccountRequest>,
) -> Result<Json<serde_json::Value>> {
    if let Some(label) = body.label.as_deref() {
        if label.trim().is_empty() || label.len() > 120 {
            return Err(ApiError::bad_request("label 长度必须在 1..=120"));
        }
    }
    if let Some(status) = body.status.as_deref() {
        if !matches!(status, "active" | "paused" | "invalid") {
            return Err(ApiError::bad_request("status 必须是 active/paused/invalid"));
        }
    }
    if let Some(secret) = body.secret.as_deref() {
        if secret.is_empty() || secret.len() > 16 * 1024 {
            return Err(ApiError::bad_request("secret 长度必须在 1..=16384"));
        }
    }
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let cipher = if let Some(secret) = body.secret.as_deref() {
        let (c, n) = encrypt(secret.as_bytes(), &st.config.encryption_key)?;
        (Some(c), Some(n))
    } else {
        (None, None)
    };
    let updated = st.db.update_account(
        pool.id,
        id,
        body.label.as_deref(),
        body.status.as_deref(),
        cipher.0.as_deref(),
        cipher.1.as_deref(),
    )?;
    updated
        .map(ok)
        .ok_or_else(|| ApiError::not_found("账号不存在"))
}

async fn delete_account(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    if !st.db.delete_account(pool.id, id)? {
        return Err(ApiError::not_found("账号不存在"));
    }
    Ok(ok(json!({ "id": id, "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct CheckinRunRequest {
    #[serde(default)]
    account_ids: Vec<i64>,
    #[serde(default)]
    dry_run: bool,
}

async fn run_checkin(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Json(body): Json<CheckinRunRequest>,
) -> Result<Json<serde_json::Value>> {
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    run_checkin_for_pool(&st, pool.id, body.account_ids, body.dry_run).await
}

async fn run_checkin_for_pool(
    st: &AppStateRef,
    pool_id: i64,
    mut account_ids: Vec<i64>,
    dry_run: bool,
) -> Result<Json<serde_json::Value>> {
    if account_ids.is_empty() {
        let (items, _) = st.db.list_accounts(pool_id, Some("active"), 200, 0)?;
        account_ids = items.into_iter().map(|a| a.id).collect();
    }
    if account_ids.is_empty() || account_ids.len() > 200 {
        return Err(ApiError::bad_request(
            "没有可签到的 active 账号，或 account_ids 超过 200",
        ));
    }
    let user_id = st.db.user_id_for_pool(pool_id)?;
    let run_id = st.db.create_run(pool_id, user_id, account_ids.len())?;
    let mut items = Vec::new();
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    for account_id in &account_ids {
        let account = st.db.get_account(pool_id, *account_id)?;
        let result = match account {
            Some(row) => checkin_account(&st.db, &st.config, &st.buddy, &row, dry_run),
            None => Err(ApiError::not_found("账号不存在")),
        };
        let item = match result {
            Ok(result) => {
                if result.status == "dry_run" {
                    // dry-run must not mutate account status.
                } else {
                    let _ = st.db.mark_account_checkin(
                        pool_id,
                        *account_id,
                        &result.status,
                        &result.message,
                    );
                }
                if result.status != "dry_run" {
                    succeeded += 1;
                }
                json!({
                    "account_id": account_id,
                    "status": result.status,
                    "message": result.message,
                    "detail": result.detail,
                })
            }
            Err(e) => {
                failed += 1;
                json!({ "account_id": account_id, "status": "failed", "message": e.to_string() })
            }
        };
        items.push(item);
    }
    st.db.finish_run(run_id, succeeded, failed)?;
    Ok(ok(json!({
        "run_id": run_id,
        "status": if failed == 0 { "completed" } else { "failed" },
        "total": account_ids.len(),
        "succeeded": succeeded,
        "failed": failed,
        "items": items,
    })))
}

#[derive(Debug, Deserialize)]
struct RunQuery {
    #[serde(default = "default_run_limit")]
    limit: i64,
}

fn default_run_limit() -> i64 {
    50
}

async fn list_checkin_runs(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Query(q): Query<RunQuery>,
) -> Result<Json<serde_json::Value>> {
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let items = st.db.list_checkin_runs(pool.id, q.limit.clamp(1, 200))?;
    Ok(ok(json!({ "items": items })))
}

async fn list_api_keys(
    State(st): State<AppStateRef>,
    user: CurrentUser,
) -> Result<Json<serde_json::Value>> {
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let items = st.db.list_api_keys(pool.id)?;
    let items: Vec<serde_json::Value> = items
        .into_iter()
        .map(|k| {
            json!({
                "id": k.id,
                "pool_id": k.pool_id,
                "name": k.name,
                "prefix": k.prefix,
                "status": k.status,
                "last_used_at": k.last_used_at,
                "expires_at": k.expires_at,
                "created_at": k.created_at,
                "updated_at": k.updated_at,
            })
        })
        .collect();
    Ok(ok(json!({ "items": items })))
}

#[derive(Debug, Deserialize)]
struct CreateApiKeyRequest {
    name: String,
}

async fn create_api_key_route(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Json(body): Json<CreateApiKeyRequest>,
) -> Result<Json<serde_json::Value>> {
    if body.name.trim().is_empty() || body.name.len() > 80 {
        return Err(ApiError::bad_request("name 长度必须在 1..=80"));
    }
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    let token = random_api_key()?;
    let (prefix, hash) = hash_api_key(&token, &st.config.auth_secret)?;
    let key = st.db.create_api_key(pool.id, &body.name, &hash, &prefix)?;
    Ok(ok(json!({
        "id": key.id,
        "name": key.name,
        "prefix": key.prefix,
        "token": token,
        "status": key.status,
        "created_at": key.created_at,
    })))
}

async fn revoke_api_key_route(
    State(st): State<AppStateRef>,
    user: CurrentUser,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    let (_, pool) = st.db.ensure_user_and_pool(&user.username)?;
    if !st.db.revoke_api_key(pool.id, id)? {
        return Err(ApiError::not_found("API Key 不存在"));
    }
    Ok(ok(json!({ "id": id, "revoked": true })))
}

async fn list_agent_accounts(
    State(st): State<AppStateRef>,
    key: PoolApiKey,
) -> Result<Json<serde_json::Value>> {
    let (items, total) = st.db.list_accounts(key.pool_id, None, 200, 0)?;
    Ok(ok(json!({ "items": items, "total": total })))
}

#[derive(Debug, Deserialize)]
struct AgentCheckinRequest {
    #[serde(default)]
    account_ids: Vec<i64>,
    #[serde(default)]
    dry_run: bool,
}

async fn agent_checkin(
    State(st): State<AppStateRef>,
    key: PoolApiKey,
    Json(body): Json<AgentCheckinRequest>,
) -> Result<Json<serde_json::Value>> {
    run_checkin_for_pool(&st, key.pool_id, body.account_ids, body.dry_run).await
}

async fn get_schedule(
    State(st): State<AppStateRef>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    verify_admin(&headers, &st.config.admin_secret)?;
    let cfg = st.db.get_schedule_config()?;
    Ok(ok(cfg))
}

#[derive(Debug, Deserialize)]
struct UpdateScheduleRequest {
    enabled: bool,
    cron: String,
    timezone: String,
    max_concurrency: i64,
    retry_limit: i64,
}

async fn update_schedule(
    State(st): State<AppStateRef>,
    headers: HeaderMap,
    Json(body): Json<UpdateScheduleRequest>,
) -> Result<Json<serde_json::Value>> {
    verify_admin(&headers, &st.config.admin_secret)?;
    if body.cron.is_empty() || body.timezone.is_empty() {
        return Err(ApiError::bad_request("cron/timezone 不能为空"));
    }
    if body.max_concurrency < 1 || body.max_concurrency > 32 {
        return Err(ApiError::bad_request("max_concurrency 必须在 1..=32"));
    }
    if body.retry_limit < 0 || body.retry_limit > 10 {
        return Err(ApiError::bad_request("retry_limit 必须在 0..=10"));
    }
    let cfg = st.db.update_schedule_config(
        body.enabled,
        &body.cron,
        &body.timezone,
        body.max_concurrency,
        body.retry_limit,
    )?;
    Ok(ok(cfg))
}

fn validate_common(provider: &str, label: &str, secret: &str) -> Result<()> {
    if provider.is_empty() || provider.len() > 64 {
        return Err(ApiError::bad_request("provider 长度必须在 1..=64"));
    }
    if label.trim().is_empty() || label.len() > 120 {
        return Err(ApiError::bad_request("label 长度必须在 1..=120"));
    }
    if secret.is_empty() || secret.len() > 16 * 1024 {
        return Err(ApiError::bad_request("secret 长度必须在 1..=16384"));
    }
    Ok(())
}

fn ok<T: Serialize>(data: T) -> Json<serde_json::Value> {
    Json(json!({ "ok": true, "data": data }))
}
