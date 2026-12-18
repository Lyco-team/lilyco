#![forbid(unsafe_code)]

pub mod app;

use axum::{Router, response::Redirect, routing::get};
use rapid_server::{Api, StartupError, config::Config};

pub async fn router(config: &Config) -> Result<Router, StartupError> {
    let mut api = Api::new();
    app_core::register_resources!(api);
    app::register(&mut api, config.resources.max_text_bytes)?;
    let settings = rapid_server::sso::Config::from_env()?;
    let mut app = api.connect(config).await?;
    // The fullstack gateway serves the workspace at /. Direct API clients
    // also need a useful landing page after the fixed login redirect.
    if config.http.accel.static_dir.is_none() {
        app = app.route("/", get(|| async { Redirect::to("/auth/me") }));
    }
    Ok(rapid_server::sso::protect(app, settings).await?)
}
