//! Run the same command under `--gui` and `--serve` with `--features web,serve`.
use lilyco::prelude::*;
use serde_json::json;

#[derive(App)]
#[app(
    name = "report",
    run = "report",
    about = "Return a stream of OpenUI view updates"
)]
struct Report {
    #[arg(default = "Lilyco")]
    name: String,
}

fn report(input: &Report, ctx: &Context) -> Result<serde_json::Value, AppError> {
    let greeting = format!("Hello, {}!", input.name);
    let title = serde_json::to_string(&greeting)?;
    let heading = format!("root = Stack([card])\ncard = ResultCard({title}, [details])\n");
    ctx.open_ui("report", &heading, true);
    let source = format!("{heading}details = CommandButton(\"Next command\", \"next\")\n");
    ctx.open_ui("report", source, false);
    Ok(json!({ "greeting": greeting }))
}

#[derive(App)]
#[app(
    name = "next",
    run = "next",
    about = "Confirm the next command through the original form"
)]
struct Next {}

fn next(_input: &Next, _ctx: &Context) -> Result<serde_json::Value, AppError> {
    Ok(json!({ "confirmed": true }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new().with_default_command("report");
    registry.register(RegisteredCommand::from_app::<Report>())?;
    registry.register(RegisteredCommand::from_app::<Next>())?;
    lilyco::run_registry("openui", registry);
    Ok(())
}
