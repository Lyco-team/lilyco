# Lilyco Roadmap

> 核心定位：**AI 时代的 Rust 能力运行时（Capability Runtime）**——写一次强类型 Rust 能力，自动派生 CLI、无头 OpenAPI 3.1 HTTP 服务（`rapid-server` / `lilyco-rapid`）、AI 安全 MCP（T0–T3 门控）与零配置调试台（`lilyco-gui`）。

## 架构边界（先做减法，不分散精力）

| 层次 | Lilyco 做什么 | 不做什么（交给成熟生态） |
| :--- | :--- | :--- |
| **能力与安全核** | `lilyco-core`：`Registry`、`CommandSchema` 唯一校验、统一 `executor`、`Progress` 流、T0–T3 `SafetyTier` | 不耦合任何前端框架与数据库 |
| **生产 HTTP / OpenAPI** | `rapid-server` + `lilyco-rapid`：无头 OpenAPI 3.1 + REST + `/docs` + `/llms.txt` + `/.well-known/agent.json` | 不在后端拼业务 HTML；不自研 ORM / 迁移 / 邮件队列（云端重 CRUD 可直接用 [laravel/rust](https://github.com/laravel/rust) 或 `sqlx`/`sea-orm`） |
| **动态 / AI 界面** | 通过 `Component::OpenUi` 与 `ctx.open_ui(id, source, streaming)` 输出 **OpenUI Lang**，对齐 [thesysdev/openui](https://github.com/thesysdev/openui)（MIT） | 不重复维护多套前端组件映射；`lilyco-ultra-ui` 保持冻结/实验归档状态 |
| **固定 / 精美前端** | 任意前端自由接入（React + `shadcn/ui`、Vue、Svelte、Tauri、Android WebView），经 `/openapi.json` 生成强类型 TS | 不限制前端选型 |
| **本地调试台** | `lilyco-gui`（`--gui`）：零配置单页表单控制台 + 本机文件选择器 | 仅作开发调试与小工具保底，不与独立前端竞争 |

---

## 已完成（v0.1 → v0.3.x）

- [x] **单一执行宿主与统一校验**：`core::executor` + `CommandSchema::validate_args` 跨 CLI / TUI / GUI / MCP 共享
- [x] **Rapid 无头 HTTP / OpenAPI 集成**：`rapid-core` + `rapid-server` + `lilyco-rapid`，统一路由到 CLI / Web / MCP，提供 `/openapi.json`、`/docs`、`/llms.txt` 与 `/.well-known/agent.json`
- [x] **OpenUI Lang 视图原语**：`Component::OpenUi` + `ctx.open_ui(...)`（对齐 `thesysdev/openui`）
- [x] **MCP 完整双向闭环**：零依赖 stdio 服务器，支持 `tools/list`、`tools/call`、进度通知、`sampling/createMessage`、`roots` 与 T0–T3 门控
- [x] **多命令与基准测试**：CLI/TUI/GUI/MCP 全端对齐多命令语义；`cargo bench -p lilyco-example` 覆盖 schema 生成与校验
- [x] **元 CLI 脚手架 `lilyco-dev`**：`lilyco new <name> [--web]`（可选独立 Vite + React + `openapi-typescript` 前端模板）、`lilyco build`、`lilyco run`、`lilyco doc`

---

## 近期重点（v0.4）

- [x] **OpenUI 流式渲染深化**：在 `rapid-server`（`rapid_server::openui` SSE）与 `lilyco-gui`（`GET /progress/{sid}`）打通 OpenUI Lang SSE 推送，并在 `@lyco-team/lilyco-ui` 工坊上线 `@openuidev/react-lang` 实时流式渲染示例（详见 [`docs/OPENUI_SSE.md`](./OPENUI_SSE.md)）
- [ ] **无宏低侵入 API**：落地 [API-DESIGN-RFC.md](API-DESIGN-RFC.md) 中的 Axum 风格路由/命令注册体验
- [ ] **全栈 DX 打磨**：完善 `lilyco new --web` 模板（可选 `sqlx` SQLite/PG 胶水 + `openapi-typescript` watch 模式 + 一键单二进制打包）
- [ ] **T0–T3 治理增强**：跨 CLI / HTTP / MCP 的统一审计日志与 T1/T2 交互审批回调

---

## 已知限制

- `#[derive(App)]` 仅支持具名字段 struct
- `lilyco-ultra-ui` 为历史实验模块，不再新增功能，动态 UI 统一演进至 `Component::OpenUi`（OpenUI Lang）
- schema 级嵌套子命令目前仅 CLI 渲染；多命令推荐使用 `Registry` 扁平注册

> 跨仓生态演进（`lystack` / `mpkg` / 本地 BitNet 采样闭环）见 [ECOSYSTEM_ROADMAP.md](ECOSYSTEM_ROADMAP.md)。
