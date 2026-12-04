use std::path::Path;

use lilyco::{
    prelude::Registry,
    rapid::{ApiError, Config, Operation, RapidApp},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// cargo run -p lilyco --features rapid,web --example rapid_bridge -- --gui
// cargo run -p lilyco --features rapid,web --example rapid_bridge -- --mcp
// cargo run -p lilyco --features rapid,web --example rapid_bridge -- greet --input '{"name":"Lilyco"}'
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config_path = std::env::var_os("RAPID_CONFIG").unwrap_or_else(|| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../lilyco-rapid/Rapid.toml").into()
    });
    let config = Config::load(Path::new(&config_path))?;

    let mut app = RapidApp::new();
    app.get_query(
        Operation::new("greet", "Greet a visitor by name"),
        "/api/greet",
        greet,
    )?;

    let runtime = tokio::runtime::Runtime::new()?;
    let app = runtime.block_on(app.connect(&config))?;
    if std::env::args().any(|arg| arg == "--http") {
        return runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind(config.http.address).await?;
            eprintln!("Rapid HTTP: http://{}", listener.local_addr()?);
            axum::serve(listener, app.router())
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
            Ok(())
        });
    }
    let mut registry = Registry::new();
    app.register_commands(&mut registry)?;
    lilyco::run_registry("rapid-bridge", registry);
    Ok(())
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Greeting {
    name: String,
}

#[derive(Serialize, JsonSchema)]
struct Reply {
    message: String,
}

async fn greet(input: Greeting) -> Result<Reply, ApiError> {
    Ok(Reply {
        message: format!("Hello, {}!", input.name),
    })
}
