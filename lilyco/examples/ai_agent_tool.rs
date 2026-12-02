//! AI Agent (MCP) + 人类控制台 (OpenAPI 3.1 / CLI) 双端共享契约示例。
//!
//! 同一份强类型命令注册表同时服务：
//! - AI Agent (Claude / Cursor / Antigravity) 通过 stdio MCP 调用：
//!   `printf '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n' | cargo run -q -p lilyco --features serve --example ai_agent_tool -- --mcp`
//! - 人类工程师通过 CLI / Scalar Web 文档调用：
//!   `cargo run -q -p lilyco --features serve --example ai_agent_tool -- inspect --scope core --limit 3 --json`
//!   `cargo run -q -p lilyco --features serve --example ai_agent_tool -- --serve`

use lilyco::prelude::*;

const INSPECT_I18N: &str = r#"
[zh-CN]
about = "检索工作区结构化摘要（T0 只读，AI Agent 可安全直接调用）"
[zh-CN.args]
scope = "检索范围（core / serve / mcp）"
limit = "返回条目上限（1-20）"

[en]
about = "Inspect structured workspace summary (T0 ReadOnly, safe for AI agents)"
[en.args]
scope = "Inspection scope (core / serve / mcp)"
limit = "Maximum number of items to return (1-20)"
"#;

const DEPLOY_I18N: &str = r#"
[zh-CN]
about = "触发生产版本发布（T1 需人工确认，防止 AI 误发布）"
[zh-CN.args]
env = "目标环境（staging / prod）"
version = "待发布版本号"

[en]
about = "Trigger a release deployment (T1 Confirm — human approval required)"
[en.args]
env = "Target environment (staging / prod)"
version = "Release version tag"
"#;

async fn inspect_workspace(scope: String, limit: u8) -> Result<serde_json::Value, AppError> {
    let items: Vec<String> = (1..=limit)
        .map(|idx| format!("{scope}-artifact-{idx}"))
        .collect();
    Ok(serde_json::json!({
        "scope": scope,
        "count": items.len(),
        "items": items
    }))
}

async fn deploy_release(env: String, version: String) -> Result<serde_json::Value, AppError> {
    Ok(serde_json::json!({
        "env": env,
        "version": version,
        "status": "deployed"
    }))
}

fn build_registry() -> Result<Registry, RegistryError> {
    let mut reg = Registry::new();

    reg.register(
        command("inspect")
            .about("Inspect structured workspace summary")
            .i18n(INSPECT_I18N)
            .safety(SafetyTier::ReadOnly)
            .input(arg::choices("scope", ["core", "serve", "mcp"]).default_val("core".into()))
            .input(arg::number::<u8>("limit").range(1..=20).default_val(3))
            .call_async(inspect_workspace),
    )?;

    reg.register(
        command("deploy")
            .about("Trigger a release deployment (T1 Confirm)")
            .i18n(DEPLOY_I18N)
            .safety(SafetyTier::Confirm)
            .input(arg::choices("env", ["staging", "prod"]))
            .input(arg::text("version"))
            .call_async(deploy_release),
    )?;

    Ok(reg)
}

fn main() {
    let reg = match build_registry() {
        Ok(reg) => reg,
        Err(err) => {
            eprintln!("failed to build ai_agent_tool registry: {err}");
            std::process::exit(1);
        }
    };

    lilyco::run_registry("ai-agent-tool", reg);
}
