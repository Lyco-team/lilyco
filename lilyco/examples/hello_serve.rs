//! 30 秒旗舰示例：写 1 个无宏强类型 Rust 函数，同时获得：
//! - CLI：`cargo run -p lilyco --features serve --example hello_serve -- greet --name Lilyco`
//! - OpenAPI 3.1 + Scalar `/docs`：`cargo run -p lilyco --features serve --example hello_serve -- --serve`
//! - MCP（AI Agent 直调）：`cargo run -p lilyco --features serve --example hello_serve -- --mcp`

use lilyco::prelude::*;

const GREET_I18N: &str = r#"
[zh-CN]
about = "零宏强类型问候（自动派生 CLI / OpenAPI /docs / SSE / MCP）"
[zh-CN.args]
name = "问候对象"
repeat = "重复次数（1-5）"

[en]
about = "Macro-free typed greeting (CLI / OpenAPI /docs / SSE / MCP)"
[en.args]
name = "Target name"
repeat = "Repeat count (1-5)"
"#;

async fn greet_async(name: String, repeat: u8) -> Result<serde_json::Value, AppError> {
    let line = format!("Hello, {name}!");
    let lines: Vec<String> = (0..repeat).map(|_| line.clone()).collect();
    Ok(serde_json::json!({ "greeting": lines.join(" "), "count": repeat }))
}

fn main() {
    let mut reg = Registry::new();

    let cmd = command("greet")
        .about("Macro-free typed greeting")
        .i18n(GREET_I18N)
        .input(arg::text("name").default_val("world".into()))
        .input(arg::number::<u8>("repeat").range(1..=5).default_val(1))
        .call_async(greet_async);

    if let Err(err) = reg.register(cmd) {
        eprintln!("register failed: {err}");
        std::process::exit(1);
    }

    lilyco::run_registry("hello-serve", reg);
}
