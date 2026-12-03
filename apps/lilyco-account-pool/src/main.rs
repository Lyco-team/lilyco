use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use tokio::net::TcpListener;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod auth;
mod config;
mod crypto;
mod db;
mod error;
mod providers;
mod routes;
mod scheduler;
mod state;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = config::Config::from_env()?;
    let bind = config.bind.clone();
    let db = db::PoolDb::open(PathBuf::from(&config.db_path))?;
    let app_state = Arc::new(state::AppState::new(config, db)?);
    scheduler::spawn_scheduler(app_state.clone());
    let app: Router = routes::build_router(app_state.clone());

    let addr: SocketAddr = config_bind(&bind)?;
    tracing::info!(
        bind = %addr,
        db = %app_state.config.db_path,
        env = %app_state.config.env,
        "lilyco-account-pool starting"
    );

    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn config_bind(bind: &str) -> anyhow::Result<SocketAddr> {
    if let Ok(addr) = bind.parse::<SocketAddr>() {
        return Ok(addr);
    }
    let host = env::var("LILYCO_POOL_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = bind.parse::<u16>()?;
    Ok(format!("{host}:{port}").parse()?)
}
