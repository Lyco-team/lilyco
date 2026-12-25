<div align="center">
  <img src="docs/banner.svg" width="720" alt="banner">
</div>

# Lilyco

**The universal software framework for the AI era.**

**面向 AI 时代的通用软件框架。**

**Build new AI-native software. Bring existing software and games into the AI era.**

LYCO Team's mission is to accelerate **Token 2 Anything**: let intelligence flow into the real world, reduce repetitive computer operation, and give humans more freedom. 让智能流动，让人类远离重复操作。

## Project Snapshot · 项目速览

| Item | Details |
|---|---|
| One-line intro (EN) | Rust framework that turns one `#[derive(App)]` struct into a CLI, TUI, Web UI, and MCP server, with a shared runtime for AI-native and bridged software. |
| 一句话简介 | Rust 通用软件框架：一个 `#[derive(App)]` 结构体同时生成 CLI / TUI / Web UI / MCP 服务，为 AI 原生软件与现有软件桥接提供统一运行时。 |
| Public evidence (2026-12-25) | **8★ · 0 forks · 46 releases · 117 release assets · 715 total downloads** · MIT · homepage: https://lyco-team.github.io/lilyco/ |
| Screenshots / Demo | `docs/banner.svg`; live docs site above; run the five-minute derive example below, then `cargo run -- --mcp` or connect it to Claude Desktop / Cursor / Codex. |
| Role / 我的职责 | Creator and core maintainer (`lilyco-42`): core crates (`lilyco-core`, derive macros, CLI/TUI/Web/MCP runtime, `no_std` core), examples, documentation, CI, and releases (845 commits on the default branch; 91 merged PRs). |
| External feedback / contributors | No external human contributors yet; GitHub API lists `lilyco-42` (845), `github-actions[bot]` (34), `lilyco42` (1). Open issues are 1 upstream review bot item and 2 architecture/ecosystem tasks. |
| Install / use | See [Quick Start](#quick-start--existing-derive-api-5-minute-example) below or `install.sh`; requires Rust 1.75+. |

Lilyco currently provides a shared Rust command schema and execution runtime for **CLI, TUI, Web UI and MCP**. One struct can already expose a tool to humans and agents; CLI + MCP are available without optional UI features. The next direction is a low-intrusion, type-safe, Axum-inspired API and authorized integration of existing software and games — not a requirement to rewrite every application.

| Direction | Focus |
|---|---|
| Native | Build new software with one capability contract and multiple interfaces. |
| Bridge | Integrate existing apps and games through official APIs, plugins, CLI, SDK/FFI or permitted source adaptation. Rewrite only when worthwhile. |
| Trust | Share validation, authorization, execution, progress and structured results; preserve stable IDs across locales. |

### Ecosystem boundaries / 生态分工

- **Headless API vs built-in Web GUI**: Production frontends connect to headless OpenAPI 3.1 / REST (`rapid-server` + `lilyco-rapid`) via `openapi-typescript` using any frontend framework (React/`shadcn/ui`, Vue, Svelte, Tauri, Android WebView); `lilyco-gui` (`--gui`) serves as the zero-config local debug console.
- **Generative / streaming UI**: Dynamic UI aligns with [thesysdev/openui](https://github.com/thesysdev/openui) (MIT) via `Component::OpenUi` and `ctx.open_ui(...)` (OpenUI Lang), superseding the experimental `lilyco-ultra-ui`.
- **Database & web framework freedom**: Lilyco does **not** lock you into an ORM or database (`sqlx`, `sea-orm`, SQLite, Postgres, or local state all work). For traditional database-heavy cloud CRUD apps, use [laravel/rust](https://github.com/laravel/rust) directly; Lilyco focuses on the AI-native capability runtime (CLI + MCP + OpenAPI + T0–T3 safety + single-binary local/bridge delivery).

These are development goals, not claims of already implemented universal integration. Existing derive and registry APIs remain the compatibility baseline.

- [Vision and roadmap / 愿景与路线](docs/VISION.md)
- [15 API design candidates / 15 种 API 代码风格](docs/API-DESIGN-RFC.md) — draft, not released APIs.

### API direction (proposal, not yet implemented)

```rust,ignore
fn hello(name: String) -> String {
    format!("Hello, {name}")
}

Router::new()
    .command("hello", arg::<String>("name"), hello)
    .run()?;
```

The proposal keeps business functions independent of UI and locale resources. The existing working derive example follows below.

[![Crates.io](https://img.shields.io/crates/v/lilyco.svg)](https://crates.io/crates/lilyco)
[![Docs.rs](https://docs.rs/lilyco/badge.svg)](https://docs.rs/lilyco)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.75%2B-orange.svg)](https://www.rust-lang.org)
[![CI](https://img.shields.io/github/actions/workflow/status/Lyco-team/lilyco/ci.yml?branch=main&label=CI)](https://github.com/Lyco-team/lilyco/actions)
[![Release](https://img.shields.io/github/v/release/Lyco-team/lilyco)](https://github.com/Lyco-team/lilyco/releases)

---

## Quick Start — existing derive API (5-minute example)

Add `lilyco` to your `Cargo.toml` (use `features = ["full"]` for CLI + TUI + Web + MCP, or omit features for headless CLI + MCP on Android/Termux):

```toml
[dependencies]
lilyco = { git = "https://github.com/Lyco-team/lilyco.git", features = ["full"] }
serde_json = "1"
```

Paste into `src/main.rs`:

```rust
use std::path::PathBuf;
use lilyco::prelude::*;

#[derive(App)]
#[app(run = "run_compress")]
struct ImgCompress {
    #[arg(must_exist = true)]
    input: PathBuf,
    #[arg(default = 75, range = 1..=100)]
    quality: u8,
}

fn run_compress(app: &ImgCompress, ctx: &Context) -> Result<serde_json::Value, AppError> {
    // your logic here; ctx emits progress, logs, cancellation
    Ok(serde_json::json!({ "input": app.input, "quality": app.quality, "done": true }))
}

fn main() {
    lilyco::run::<ImgCompress>();
}
```

From one struct you get:
- `cargo run -- --input photo.jpg --quality 50` — CLI
- Interactive TUI form (when run in a terminal)
- `cargo run -- --gui` — Web UI with SSE progress
- `cargo run -- --mcp` — MCP stdio server (AI agents call it directly)

### Connect to Claude Desktop / Cursor / Codex (MCP)

```json
{
  "mcpServers": {
    "imgpress": {
      "command": "/path/to/imgpress",
      "args": ["--mcp"]
    }
  }
}
```

---

## Framework Crates (`crates/`)

| Crate | What it does |
|---|---|
| [`lilyco-core`](crates/lilyco-core) | Context, Progress, AppError, SafetyTier, traits |
| [`lilyco-macros`](crates/lilyco-macros) | `#[derive(App)]` — generates CLI/TUI/Web/MCP |
| [`lilyco-cli`](crates/lilyco-cli) | clap-based CLI front-end |
| [`lilyco-tui`](crates/lilyco-tui) | crossterm interactive form |
| [`lilyco-gui`](crates/lilyco-gui) | Web UI (SSE progress) |
| [`lilyco-mcp`](crates/lilyco-mcp) | MCP stdio server |
| [`lilyco-ultra-ui`](crates/lilyco-ultra-ui) | JSON UI spec & renderer |
| [`lilyco`](crates/lilyco) | Facade — `lilyco::run::<T>()` dispatches all four ends |
| [`lilyco-dev`](crates/lilyco-dev) | Meta CLI (`lilyco new / build / run / doc`) |
| [`lilyco-example`](crates/lilyco-example) | Minimal 30-line four-surface example |
| [`lilyco-no_std`](crates/lilyco-no_std) | 无分配 Agent 核心（`no_std`，桌面依赖由 feature 隔离） |
| [`rapid-core`](crates/rapid-core) | 类型化 API 核心（serde，可选 JSON Schema） |
| [`rapid-server`](crates/rapid-server) | Axum 运行时 + OpenAPI/交互文档 + 多存储驱动 |
| [`lilyco-rapid`](crates/lilyco-rapid) | 脚手架 CLI：生成并运行类型化全栈项目 |

## Application Theme Repositories (Topic: `#lilyco`)

Application crates have been split into independent theme repositories (all tagged with GitHub topic **`lilyco`**, see [docs/THEME-REPOS.md](docs/THEME-REPOS.md)):

| Binary | Crate | Repository | What it does |
|---|---|---|---|
| `lenv` | `lilyco-env-cli` | [Lyco-team/lilyco-env](https://github.com/Lyco-team/lilyco-env) | Cross-platform env doctor, JSON/TOML/YAML/INI editor, chsrc-style mirrors & kiri forge |
| `lbin` | `lilyco-binfmt` | [Lyco-team/lilyco-tools](https://github.com/Lyco-team/lilyco-tools) | Office file reader (docx/xlsx/pptx/odt) |
| `lgrep` | `lilyco-grep` | [Lyco-team/lilyco-tools](https://github.com/Lyco-team/lilyco-tools) | Fast grep |
| `lfiles` | `lilyco-files` | [Lyco-team/lilyco-tools](https://github.com/Lyco-team/lilyco-tools) | File ops |
| `lplc` | `lilyco-plc` | [Lyco-team/lilyco-tools](https://github.com/Lyco-team/lilyco-tools) | PLC / companion board control |
| `lbrush` | `lilyco-brush` | [Lyco-team/lilyco-media](https://github.com/Lyco-team/lilyco-media) | Rust-native bash on Windows |
| `lffmpeg` | `lilyco-ffmpeg` | [Lyco-team/lilyco-media](https://github.com/Lyco-team/lilyco-media) | ffmpeg transcode/resize/trim with live progress |
| `lvision` | `lilyco-vision` | [Lyco-team/lilyco-media](https://github.com/Lyco-team/lilyco-media) | Vision / OCR |
| `lsrt` | `lilyco-srt` | [Lyco-team/lilyco-media](https://github.com/Lyco-team/lilyco-media) | Auto-subtitle: faster-whisper ASR + ffmpeg burn-in |
| `lpet` | `lilyco-pet` | [Lyco-team/lilyco-media](https://github.com/Lyco-team/lilyco-media) | Pet companion |
| `laic` | `lilyco-aic` | [Lyco-team/lilyco-ai](https://github.com/Lyco-team/lilyco-ai) | Alice in Cradle tooling |
| `lmpkg` | `lilyco-mpkg` | [Lyco-team/lilyco-ai](https://github.com/Lyco-team/lilyco-ai) | Memory package registry |
| — | UI / Desktop shells | [Lyco-team/lilyco-ui](https://github.com/Lyco-team/lilyco-ui) | Tauri, Graphite, GTK4 native-ui, floating window |
| — | Desktop Studios | [Lyco-team/lilyco-studios](https://github.com/Lyco-team/lilyco-studios) | asset-studio, vision-studio, media-studio |
| — | Agent & Manager | [Lyco-team/lilyco-agent](https://github.com/Lyco-team/lilyco-agent) | lilyco-manager, lilyco-toolhub, tiny-agent, tiny_lilyco |

Install any app binary:
```bash
cargo binstall lilyco-ffmpeg   # or lilyco-srt, lilyco-brush, ...
```

---

## Documentation

- [Why Lilyco](docs/WHY.md) — the problem and design motivation
- [Quick Start](docs/QUICKSTART.md) — full worked example (imgpress)
- [Architecture](docs/ARCHITECTURE.md) — how the four ends dispatch
- [Architecture detail](docs/ARCH-DETAIL.md) — design principles + ASCII diagram
- [Crate Reference](docs/CRATE-REFERENCE.md) — core traits, types, macros, per-crate API
- [Type → Widget mapping](docs/TYPE-WIDGET.md)
- [AI Integration](docs/AI-INTEGRATION.md) — MCP, JSON Schema, progress protocol
- [Examples](docs/EXAMPLES.md) — more apps built on lilyco
- [UI Guidelines](docs/ui/README.md) — 入门介绍 + 手把手教程 + 设计语言 + 组件参考（内置 Web 端与 React 映射）
- [Lilyco Rapid](docs/rapid/README.md) — 全栈框架：8 章教程 + CLI / 配置 / API 参考
- [DSH Integration](docs/DSH.md)
- [Testing](docs/TESTING.md)
- [Port Allocation](docs/PORT-ALLOCATION.md) — 4200 金融、4300 游戏…按用途分段；manager 段内分配、冲突漂移、`GET /api/ports` 预警
- [Development Standards](docs/DEVELOPMENT-STANDARDS.md) — 模块五件套、测试矩阵、端口规则、发布三件套
- [Installation](docs/INSTALL.md)
- [Roadmap](docs/ROADMAP.md)
- [Research & references](docs/RESEARCH.md)

---

## License

MIT OR Apache-2.0
