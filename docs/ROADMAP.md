# Lilyco Roadmap

> 核心定位：**AI 时代的 Rust 能力运行时（Capability Runtime）**——写一次无宏强类型 Rust 能力，自动派生 CLI、无头 OpenAPI 3.1 + SSE（`lilyco-serve`）、AI 安全 MCP（T0–T3 门控）与零配置调试台（`lilyco-gui`）。

## 架构边界（先做减法，不分散精力）

| 层次 | Lilyco 做什么 | 不做什么（交给成熟生态） |
| :--- | :--- | :--- |
| **能力与安全核** | `lilyco-core`：`Registry`、`CommandSchema` 唯一校验、统一 `executor`、`Progress` 流、T0–T3 `SafetyTier` | 不耦合任何前端框架与数据库 |
| **生产 Web 后端** | `lilyco-serve`（`--serve`）：无头 OpenAPI 3.1 + REST + SSE + Scalar `/docs` + 托管文件/后台任务 + `static_dir` 单二进制托管 SPA | 不在后端拼业务 HTML；不自研 ORM / 迁移 / 邮件队列（云端重 CRUD 可直接用 [laravel/rust](https://github.com/laravel/rust) 或 `sqlx`/`sea-orm`） |
| **动态 / AI 界面** | 通过 `ctx.open_ui(id, source, streaming)` 输出 **OpenUI Lang**，对齐 [thesysdev/openui](https://github.com/thesysdev/openui)（MIT） | 不重复维护多套前端组件映射；`lilyco-ultra-ui` 保持冻结/实验归档状态 |
| **固定 / 精美前端** | 任意前端自由接入（React + `shadcn/ui`、Vue、Svelte、Tauri、Android WebView），经 `/openapi.json` 生成强类型 TS | 不限制前端选型 |
| **本地调试台** | `lilyco-gui`（`--gui`）：零配置单页表单控制台 + 本机文件选择器 | 仅作开发调试与小工具保底，不与独立前端竞争 |

---

## 已完成（v0.1 → v0.3.x）

- [x] **单一执行宿主与统一校验**：`core::executor` + `CommandSchema::validate_args` 跨 CLI / TUI / GUI / Serve / MCP 共享
- [x] **无宏强类型构造器**：`command("name").input(arg::text/number/path/choices).call_async(...)`，100% `rust-analyzer` 补全
- [x] **生产级无头后端 `lilyco-serve`**：OpenAPI 3.1 + Scalar `/docs` + SSE 流式推送 + Bearer 鉴权/限流/CORS + 托管文件上传与后台任务 + 静态 SPA 托管
- [x] **OpenUI Lang 流式视图**：`Component::OpenUi` + `ctx.open_ui(...)`，`--serve` 与 `--gui` 共享同一流式视图契约
- [x] **MCP 完整双向闭环**：零依赖 stdio 服务器，支持 `tools/list`、`tools/call`、进度通知、`sampling/createMessage`、`roots` 与 T0–T3 门控
- [x] **多命令与基准测试**：CLI/TUI/GUI/Serve/MCP 全端对齐多命令语义；`cargo bench -p lilyco-example` 覆盖 schema 生成与校验
- [x] **元 CLI 脚手架 `lilyco-dev`**：`lilyco new <name> [--web]`、`lilyco build`、`lilyco run --surface serve|web|tui|mcp`、`lilyco doc`

---

## 近期重点（v0.4）

- [ ] **OpenUI 生态深化**：提供官方 `@openuidev/react` 独立前端示例，直连 `lilyco-serve` 的 `/api/v1/{cmd}/stream` SSE `view` 事件，验证 LLM 流式 UI + 命令按钮回调用闭环
- [ ] **全栈 DX 打磨**：完善 `lilyco new --web` 模板（可选 `sqlx` SQLite/PG 胶水 + `openapi-typescript` watch 模式 + 一键单二进制发布脚本）
- [ ] **T0–T3 治理增强**：跨 CLI / HTTP / MCP 的统一审计日志与 T1/T2 交互审批回调
- [ ] **`#[app(subcommands)]` 宏支持**：补齐 derive 宏侧的嵌套子命令声明

---

## 已知限制

- `#[derive(App)]` 仅支持具名字段 struct（无宏 `command(...)` 构造器无此限制）
- `lilyco-ultra-ui` 为历史实验模块，不再新增功能，动态 UI 统一演进至 `Component::OpenUi`（OpenUI Lang）
- schema 级嵌套子命令目前仅 CLI 渲染；多命令推荐使用 `Registry` 扁平注册

> 跨仓生态演进（`lystack` / `mpkg` / 本地 BitNet 采样闭环）见 [ECOSYSTEM_ROADMAP.md](ECOSYSTEM_ROADMAP.md)。
