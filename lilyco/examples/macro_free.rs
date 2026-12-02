use lilyco::prelude::*;

fn hello(_: &Context, args: &serde_json::Value) -> Result<serde_json::Value, AppError> {
    Ok(serde_json::Value::String(format!(
        "Hello, {}",
        args["name"].as_str().unwrap_or_default()
    )))
}

fn main() -> Result<(), RegistryError> {
    let mut registry = Registry::new();
    registry.register(
        command("hello")
            .about("Say hello")
            .required("name", ArgKind::Text, "Name")
            .handle(hello),
    )?;
    lilyco::run_registry("demo", registry);
    Ok(())
}
