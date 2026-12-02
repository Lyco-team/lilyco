//! 生产级运维网关示例：演示 T0/T1/T3 SafetyTier 安全门禁、Bearer 鉴权与 SSE 流式接口。
//!
//! 运行方式：
//! - CLI 查询（T0）：
//!   `cargo run -p lilyco --features serve --example ops_gateway -- status --service api --json`
//! - 启动无头 OpenAPI 3.1 服务（开启 Bearer 鉴权）：
//!   `LILYCO_SERVE_TOKEN=dev-secret cargo run -p lilyco --features serve --example ops_gateway -- --serve`
//! - 测试 SSE 流式端点：
//!   `curl -N -H "Authorization: Bearer dev-secret" -H "Content-Type: application/json" -d '{"service":"api"}' http://127.0.0.1:4810/api/v1/status/stream`

use lilyco::prelude::*;

const STATUS_I18N: &str = r#"
[zh-CN]
about = "查询服务节点运行状态（T0 只读，自动放行）"
[zh-CN.args]
service = "目标服务名称"

[en]
about = "Inspect service health and metrics (T0 ReadOnly)"
[en.args]
service = "Target service name"
"#;

const RESTART_I18N: &str = r#"
[zh-CN]
about = "重启生产服务（T1 需人工确认，自动化 HTTP/MCP 默认拦截）"
[zh-CN.args]
service = "目标服务名称"
graceful = "是否优雅停机"

[en]
about = "Restart a service (T1 Confirm — blocked on unattended surfaces)"
[en.args]
service = "Target service name"
graceful = "Drain in-flight requests before restarting"
"#;

const PURGE_I18N: &str = r#"
[zh-CN]
about = "清空生产数据库（T3 严禁任何自动化执行）"
[zh-CN.args]
target = "目标集群标识"

[en]
about = "Purge database cluster (T3 NeverAuto — unconditionally denied)"
[en.args]
target = "Target cluster identifier"
"#;

async fn check_status(service: String) -> Result<serde_json::Value, AppError> {
    Ok(serde_json::json!({
        "service": service,
        "state": "healthy",
        "uptime_sec": 86_400,
        "safety_tier": "T0_ReadOnly"
    }))
}

async fn restart_service(service: String, graceful: bool) -> Result<serde_json::Value, AppError> {
    Ok(serde_json::json!({
        "service": service,
        "graceful": graceful,
        "action": "restarted"
    }))
}

async fn purge_db(target: String) -> Result<serde_json::Value, AppError> {
    Ok(serde_json::json!({
        "target": target,
        "purged": true
    }))
}

fn build_registry() -> Result<Registry, RegistryError> {
    let mut reg = Registry::new();

    reg.register(
        command("status")
            .about("Inspect service health and metrics")
            .i18n(STATUS_I18N)
            .safety(SafetyTier::ReadOnly)
            .input(arg::text("service").default_val("api-gateway".into()))
            .call_async(check_status),
    )?;

    reg.register(
        command("restart")
            .about("Restart a service (requires human confirmation)")
            .i18n(RESTART_I18N)
            .safety(SafetyTier::Confirm)
            .input(arg::text("service"))
            .input(arg::flag("graceful"))
            .call_async(restart_service),
    )?;

    reg.register(
        command("purge_db")
            .about("Purge database cluster (forbidden for automation)")
            .i18n(PURGE_I18N)
            .safety(SafetyTier::NeverAuto)
            .input(arg::text("target"))
            .call_async(purge_db),
    )?;

    Ok(reg)
}

fn main() {
    let reg = match build_registry() {
        Ok(reg) => reg,
        Err(err) => {
            eprintln!("failed to build ops_gateway registry: {err}");
            std::process::exit(1);
        }
    };

    lilyco::run_registry("ops-gateway", reg);
}
