# Changelog

All notable changes to the **Lilyco** core crates are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and crates adhere to [Semantic Versioning](https://semver.org/).

## [0.3.9] - 2026-12-02

### Fixed
- `lilyco`: Accept exact integral JSON floats (e.g. `2.0` from `lilyco-cli`) in `arg::number::<T>` integer extractors (`extract_i64` / `extract_u64`).

### Added
- `lilyco`: Added runnable macro-free flagship examples (`hello_serve`, `ops_gateway`, `ai_agent_tool`).
- Repository: Added 3-platform `Core CI` workflow, `CONTRIBUTING.md`, `SECURITY.md`, and rewritten flagship `readme.md`.

## [0.3.8] - 2026-12-01

### Added
- `lilyco`: Macro-free strongly-typed `arg::*` builders (`text`, `number`, `flag`, `path`, `choices`) and `TypedCommand1..4` with `.i18n(...)` and `.call_async(...)`.
- `lilyco`: New `serve` feature (`Backend::Serve`, `--serve`, `serve_openapi`) backed by `lilyco-serve v0.2.1`.
- `lilyco-serve v0.2.1`: Headless OpenAPI 3.1 + REST + SSE (`/api/v1/{cmd}/stream`) + Scalar `/docs` + `SafetyTier` HTTP gate + Bearer token auth (`LILYCO_SERVE_TOKEN`) + fixed-window rate limiter + CORS whitelist + TOML config + optional static SPA hosting (`LILYCO_STATIC_DIR`).
- `lilyco-gui v0.3.4`: Upgraded React + `shadcn/ui` fallback adapter with command navigation bar, search, and Auto-View structured table/KV rendering.

## [0.3.5] - 2026-11-28

### Added
- `lilyco-core v0.3.5`: Unified `CommandSchema`, `Registry`, `SafetyTier` (T0–T3), and policy-enforced `executor`.
