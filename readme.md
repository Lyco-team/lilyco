<div align="center">
  <img src="docs/banner.svg" width="720" alt="Lilyco Banner">

  <h1>Lilyco</h1>

  <p><strong>Write one macro-free Rust function. Ship CLI, headless OpenAPI 3.1 + SSE, and AI-safe MCP.</strong></p>
  <p><strong>写一次无宏强类型 Rust 函数，自动派生 CLI、无头 OpenAPI 3.1 + SSE 服务与带安全门控的 MCP。</strong></p>

  <p>
    <a href="https://crates.io/crates/lilyco"><img src="https://img.shields.io/crates/v/lilyco.svg" alt="crates.io"></a>
    <a href="https://docs.rs/lilyco"><img src="https://docs.rs/lilyco/badge.svg" alt="docs.rs"></a>
    <a href="https://github.com/lilyco-42/lilyco/actions/workflows/core-ci.yml"><img src="https://github.com/lilyco-42/lilyco/actions/workflows/core-ci.yml/badge.svg" alt="Core CI"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg" alt="License"></a>
    <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/rust-1.75%2B-orange.svg" alt="Rust"></a>
  </p>
</div>

> **Mission / 愿景**：将计算机前的一切重复工作和时间归还给人类（**Token 2 Anything**）——让业务逻辑只写一次，后端零 UI 耦合，人类前端（React/`shadcn/ui`、Vue、Tauri、Android）与 AI Agent 共享同一份强类型契约与 T0–T3 安全门控。

---

## 30-Second Quick Start（零宏 · 100% IDE 补全 · 真实可运行）

```rust
use lilyco::prelude::*;

async fn greet_async(name: String, repeat: u8) -> Result<serde_json::Value, AppError> {
    let line = format!("Hello, {name}!");
    let lines: Vec<String> = (0..repeat).map(|_| line.clone()).collect();
    Ok(serde_json::json!({ "greeting": lines.join(" "), "count": repeat }))
}

fn main() {
    let mut reg = Registry::new();
    reg.register(
        command("greet")
            .about("Macro-free typed greeting")
            .i18n(include_str!("../i18n/greet.toml")) // 外置中英双语 TOML，代码零硬编码文案
            .input(arg::text("name").default_val("world".into()))
            .input(arg::number::<u8>("repeat").range(1..=5).default_val(1))
            .call_async(greet_async),
    )
    .expect("register command");

    lilyco::run_registry("hello-serve", reg);
}
```

直接运行仓库内自带的可运行示例 [lilyco/examples/hello_serve.rs](lilyco/examples/hello_serve.rs)：

```bash
# 1. CLI 终端调用（支持 --json 管道）
cargo run -p lilyco --features serve --example hello_serve -- greet --name Lilyco --repeat 2 --json

# 2. 无头 OpenAPI 3.1 + Scalar /docs + SSE 流式服务（零 UI，任意前端自由直连）
cargo run -p lilyco --features serve --example hello_serve -- --serve
# → OpenAPI 3.1: http://127.0.0.1:4810/openapi.json
# → Scalar Docs: http://127.0.0.1:4810/docs

# 3. MCP stdio 服务器（Claude / Antigravity / DSH 等 AI Agent 直接调用）
cargo run -p lilyco --features serve --example hello_serve -- --mcp
```

前端一行命令从 `/openapi.json` 生成零 `any` 强类型 TypeScript 契约：

```bash
npx openapi-typescript http://127.0.0.1:4810/openapi.json -o src/api/schema.d.ts
```

---

## Why Lilyco?（架构取舍）

| 能力 | 传统手写栈（Clap + Axum + MCP） | **Lilyco（无宏契约优先）** |
| :--- | :--- | :--- |
| **参数校验 & IDE 补全** | 宏属性无补全或各端重复校验 | `arg::text / number / path / choices` 纯 Rust 类型推导，`rust-analyzer` 100% 补全 |
| **前端耦合度** | 后端拼 HTML 或 CLI 表单式 GUI 反人类 | **`lilyco-serve` 后端零 UI**：只吐 OpenAPI 3.1 + REST + SSE，React/`shadcn/ui`/Vue/Tauri 自由组合 |
| **AI 权限安全** | 无统一安全分级，易误触发危险操作 | 内置 **T0 只读 / T1 需确认 / T2 需令牌 / T3 禁止远程**，CLI / HTTP / MCP 三端统一门控 |
| **交付方式** | 需额外配 Nginx + Node.js | 支持 `static_dir = "./web/dist"`，单二进制同时托管 API 与编译好的前端 SPA |
| **动态 AI 界面** | 手写协议或多前端重复适配 | 原生兼容 [thesysdev/openui](https://github.com/thesysdev/openui)（`ctx.open_ui(...)` 流式输出 OpenUI Lang，React/Vue/Svelte/Angular 通用渲染） |

### 生态分工：不重复造轮子，按层自由组合

- **前端 UI 自由**：固定业务界面（大屏、控制台、门户）走 `lilyco-serve`（OpenAPI 3.1 + `openapi-typescript`）接任意前端（React/`shadcn/ui`、Vue、Svelte、Tauri、Android WebView）；动态 / AI 生成界面直接用 [thesysdev/openui](https://github.com/thesysdev/openui)（MIT）流式渲染 `OpenUI Lang`。
- **数据库自由**：Lilyco **不绑定 ORM 与数据库**，业务函数内自由选用 `sqlx`、`sea-orm`、SQLite、PostgreSQL、Redis 或纯本机状态。
- **与 `laravel/rust` 的边界**：[laravel/rust](https://github.com/laravel/rust) 擅长传统云端重数据库 CRUD 全栈（ORM + 迁移 + 队列 + Inertia）；**Lilyco 专注 AI-Native 能力运行时**（同一份 Rust 契约同时出 CLI / MCP / OpenAPI+SSE + T0–T3 AI 安全门控 + 单二进制本机/跨端交付），二者互补而非替代。
- **`--serve` vs `--gui`**：正式产品与独立前端一律走 **`lilyco-serve`（`--serve`）**；`lilyco-gui`（`--gui`）仅定位为零配置本地调试/保底控制台；早期实验性的 `lilyco-ultra-ui` 已冻结，动态界面统一收口到 OpenUI Lang。

---

## Core Framework Crates（核心 6 件套）

| Crate | Crates.io | 职责 |
| :--- | :--- | :--- |
| **`lilyco`** | `0.3.x` | 统一门面：`default = []`（纯 Rust 无头 CLI + MCP），按需启用 `features = ["serve", "tui", "web"]` |
| **`lilyco-core`** | `0.3.x` | 唯一真相源：`CommandSchema`、`Registry`、统一 `executor`、T0–T3 `SafetyTier` |
| **`lilyco-serve`** | `0.2.x` | 生产级无头 OpenAPI 3.1 + REST + SSE + Scalar `/docs` + 鉴权/限流/CORS/静态 SPA 托管 |
| **`lilyco-cli`** | `0.3.x` | 基于 `clap` 的标准 CLI 与 `--schema` 能力导出 |
| **`lilyco-tui`** | `0.3.x` | 基于 `ratatui` 的交互式终端表单 |
| **`lilyco-mcp`** | `0.3.x` | MCP stdio 服务器，让 AI Agent 安全发现并调用所有可见能力 |

> 兼容保留：`lilyco-macros`（`#[derive(App)]` 宏写法）与 `lilyco-gui`（零配置调试保底控制台）。完整生态选型见 [docs/CRATE_CATALOG.md](docs/CRATE_CATALOG.md)。

---

## Runnable Examples（开箱即用示例）

- [hello_serve.rs](lilyco/examples/hello_serve.rs) — 30 秒无宏入门（CLI / OpenAPI 3.1 + Scalar / MCP）
- [openui.rs](lilyco/examples/openui.rs) — `ctx.open_ui(...)` 流式输出 OpenUI Lang（`--serve` 与 `--gui` 共享同一契约）
- [ops_gateway.rs](lilyco/examples/ops_gateway.rs) — 生产级运维网关（T0/T1/T3 `SafetyTier` 门控 + Bearer 鉴权 + SSE 流式输出）
- [ai_agent_tool.rs](lilyco/examples/ai_agent_tool.rs) — AI Agent 与人类双端共享契约（同一注册表同时服务 `--mcp` 与 `--serve`）

---

## Real-World Showcase（真实生产样板）

- **[lilyco-nlecloud](https://github.com/lilyco-42/lilyco-nlecloud)**：新大陆物联网云平台 100% 完整 Rust SDK（`nlecloud-core`）+ 五端工具 `lnle` + 无头 OpenAPI 3.1 服务 `lnle-server` + 独立 `React + shadcn/ui + Recharts` 实时传感器监控大屏（`openapi-typescript` 自动生成强类型契约），支持 `cargo binstall lilyco-nlecloud` 秒装。

---

## Community & License

- [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md) · [CHANGELOG.md](CHANGELOG.md)
- Dual-licensed under **MIT OR Apache-2.0**（商业友好，无 AGPL/GPL 传染）。
