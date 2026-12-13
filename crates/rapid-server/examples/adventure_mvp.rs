#![forbid(unsafe_code)]

use std::{
    error::Error,
    net::SocketAddr,
    num::{NonZeroU16, NonZeroU32, NonZeroUsize},
    path::PathBuf,
};

use axum::{Router, response::Html, routing::get};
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

/// Player save & commercial battle-pass profile persisted by `rapid-server`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Adventurer {
    nickname: String,
    job_class: String,
    level: u32,
    exp: u32,
    gold: u32,
    kills: u32,
    /// Commercial tier: "free" | "gold" | "ultra"
    pass_tier: String,
}

impl Resource for Adventurer {
    const COLLECTION: &'static str = "adventurers";

    fn validate(&self, max_text_bytes: NonZeroU16) -> Result<(), FieldError> {
        validate_text("nickname", &self.nickname, max_text_bytes)?;
        validate_text("job_class", &self.job_class, max_text_bytes)?;
        match self.pass_tier.as_str() {
            "free" | "gold" | "ultra" => Ok(()),
            _ => Err(FieldError {
                field: "pass_tier",
                reason: "must be 'free', 'gold', or 'ultra'",
            }),
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt().init();

    let addr: SocketAddr = std::env::var("ADVENTURE_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8089".to_string())
        .parse()?;
    let db_path = PathBuf::from(
        std::env::var("ADVENTURE_DB").unwrap_or_else(|_| "target/adventure_mvp.db".to_string()),
    );
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let config = Config {
        project: Project {
            name: "Lilyco Adventure King MVP (2D ARPG)".to_string(),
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
            page_size: NonZeroU16::new(20).unwrap(),
            max_text_bytes: NonZeroU16::new(64).unwrap(),
        },
    };

    let mut api = Api::new();
    api.register::<Adventurer>()?;
    let api_router = api.router(&config)?;

    let app = Router::new()
        .route("/", get(|| async { Html(include_str!("adventure_mvp.html")) }))
        .route(
            "/api/gm-stream",
            get(|| async {
                let (tx, stream) = channel("gm-telemetry", 8);
                tokio::spawn(async move {
                    let _ = tx
                        .send_snapshot(
                            "root = Stack([banner])\nbanner = Viewfinder(\"ADVENTURE REALM ONLINE\", \"RAPID-SERVER SQLITE + OPENUI\")",
                        )
                        .await;
                    tokio::time::sleep(std::time::Duration::from_millis(260)).await;
                    let _ = tx
                        .finish(
                            "root = Stack([banner, pass])\n\
                             banner = Viewfinder(\"冒险王 × LILYCO\", \"60FPS WEB ARPG · 实时云存档 · 战令变现闭环\")\n\
                             pass = PassCard(\"gold\", \"冒险王赛季战令\", \"2X GOLD & GOLDEN BLADE\", \"ADV-2026-S1\", \"¥30 / 季\", \"无限存档\")",
                        )
                        .await;
                });
                sse_response(stream)
            }),
        )
        .merge(api_router);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("Adventure King MVP running at http://{addr}/  (OpenAPI: http://{addr}/docs)");
    axum::serve(listener, app).await?;
    Ok(())
}
