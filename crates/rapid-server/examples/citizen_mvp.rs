#![forbid(unsafe_code)]

use std::{
    error::Error,
    net::SocketAddr,
    num::{NonZeroU16, NonZeroU32, NonZeroUsize},
    path::PathBuf,
};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, header},
    response::Html,
    routing::get,
};
use rapid_core::{FieldError, Resource, validate_text};
use rapid_server::{
    Api,
    config::{
        Config, Connection, DocsRenderer, EngineKind, Http, Project, Resources, Storage, WebAccel,
    },
    openui::{channel, sse_response},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tower::ServiceExt;

/// Simulated game citizen identity record (demo data only).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Citizen {
    citizen_code: String,
    name: String,
    region: String,
    occupation: String,
    status: String,
}

impl Resource for Citizen {
    const COLLECTION: &'static str = "citizens";

    fn validate(&self, max_text_bytes: NonZeroU16) -> Result<(), FieldError> {
        validate_text("citizen_code", &self.citizen_code, max_text_bytes)?;
        validate_text("name", &self.name, max_text_bytes)?;
        validate_text("region", &self.region, max_text_bytes)?;
        validate_text("occupation", &self.occupation, max_text_bytes)?;
        match self.status.as_str() {
            "active" | "archived" => Ok(()),
            _ => Err(FieldError {
                field: "status",
                reason: "must be 'active' or 'archived'",
            }),
        }
    }
}

const REGIONS: &[&str] = &[
    "华北-京城",
    "华东-临安",
    "华南-羊城",
    "西南-锦官",
    "西北-长安",
    "东北-盛京",
];
const OCCUPATIONS: &[&str] = &[
    "星图测绘师",
    "冒险公会书记",
    "工坊锻造师",
    "商队护卫",
    "炼金药剂师",
    "符文工程师",
];
const SURNAMES: &[&str] = &["林", "苏", "沈", "顾", "陆", "江", "白", "周", "叶", "陈"];
const GIVEN: &[&str] = &["清", "远", "汐", "宁", "安", "辰", "墨", "澜", "岚", "川"];

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();

    let addr: SocketAddr = std::env::var("CITIZEN_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8088".to_string())
        .parse()?;
    let db_path = PathBuf::from(
        std::env::var("CITIZEN_DB").unwrap_or_else(|_| "target/citizen_mvp.db".to_string()),
    );
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let config = Config {
        project: Project {
            name: "Lilyco Citizen MVP (1000-User Demo)".to_string(),
        },
        http: Http {
            address: addr,
            max_body_bytes: NonZeroUsize::new(65_536).unwrap(),
            max_in_flight: NonZeroUsize::new(128).unwrap(),
            docs_renderer: DocsRenderer::Scalar,
            accel: WebAccel::default(),
        },
        storage: Storage {
            path: db_path,
            busy_timeout_ms: NonZeroU32::new(5_000).unwrap(),
            engine: EngineKind::Sqlite,
            connection: Connection::default(),
        },
        resources: Resources {
            page_size: NonZeroU16::new(25).unwrap(),
            max_text_bytes: NonZeroU16::new(128).unwrap(),
        },
    };

    // 1. Register Citizen resource -> auto CRUD (/api/citizens), cursor pagination, OpenAPI (/docs)
    let mut api = Api::new();
    api.register::<Citizen>()?;
    let api_router = api.router(&config)?;
    let seed_target = api_router.clone();

    // 2. Mount Moji Console (GET /) + Real 1000-user SQLite Seed OpenUI SSE (GET /api/seed-stream)
    let app = Router::new()
        .route("/", get(|| async { Html(include_str!("citizen_mvp.html")) }))
        .route(
            "/api/seed-stream",
            get(move || {
                let router = seed_target.clone();
                async move {
                    let (tx, stream) = channel("seed-1000", 32);
                    tokio::spawn(async move {
                        let total = 1000usize;
                        let mut inserted = 0usize;
                        for i in 1..=total {
                            let region = REGIONS[i % REGIONS.len()];
                            let occ = OCCUPATIONS[(i * 3) % OCCUPATIONS.len()];
                            let name = format!(
                                "{}{}{}",
                                SURNAMES[i % SURNAMES.len()],
                                GIVEN[(i / 7) % GIVEN.len()],
                                GIVEN[(i / 13) % GIVEN.len()]
                            );
                            let citizen = Citizen {
                                citizen_code: format!("CN-{:02}-{:04}", (i % 6) + 1, i),
                                name,
                                region: region.to_string(),
                                occupation: occ.to_string(),
                                status: if i % 17 == 0 {
                                    "archived".to_string()
                                } else {
                                    "active".to_string()
                                },
                            };
                            if let Ok(body) = serde_json::to_vec(&citizen) {
                                let req = Request::builder()
                                    .method(Method::POST)
                                    .uri("/api/citizens")
                                    .header(header::CONTENT_TYPE, "application/json")
                                    .body(Body::from(body))
                                    .unwrap();
                                let Ok(resp) = router.clone().oneshot(req).await;
                                if resp.status().is_success() {
                                    inserted += 1;
                                }
                            }
                            if i % 100 == 0 || i == total {
                                let lang = format!(
                                    "root = Stack([vf, stats])\n\
                                     vf = Viewfinder(\"已入库 {inserted} / {total}\", \"SQLITE + RAPID-SERVER + OPENUI SSE\")\n\
                                     stats = StatusBadge(\"当前进度 {pct}% · 覆盖 6 大模拟区域\")",
                                    pct = (i * 100) / total
                                );
                                if i < total {
                                    let _ = tx.send_snapshot(lang).await;
                                } else {
                                    let _ = tx.clone().finish(lang).await;
                                }
                            }
                        }
                    });
                    sse_response(stream)
                }
            }),
        )
        .merge(api_router);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("Citizen MVP running at http://{addr}/  (OpenAPI: http://{addr}/docs)");
    axum::serve(listener, app).await?;
    Ok(())
}
