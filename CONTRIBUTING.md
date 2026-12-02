# Contributing to Lilyco

Thank you for your interest in **Lilyco**! We welcome bug reports, documentation improvements, examples, and pull requests targeting the **Core 6 Crates** (`lilyco`, `lilyco-core`, `lilyco-serve`, `lilyco-cli`, `lilyco-tui`, `lilyco-mcp`).

## Engineering Principles

Before opening a PR, please ensure your changes follow Lilyco's core design standards:

1. **Headless-First Facade**: `lilyco` MUST keep `default = []` (pure Rust CLI + MCP with zero GUI/WebView dependencies). Optional surfaces (`serve`, `tui`, `web`) stay behind feature flags.
2. **Backend Zero-UI**: `lilyco-serve` exposes OpenAPI 3.1, REST, SSE, and optional static SPA hosting (`LILYCO_STATIC_DIR`). Do not embed server-rendered HTML dashboards or frontend build pipelines into Rust crates.
3. **Zero-Trust Error Handling**: Never use `.unwrap()` or `.expect()` in production library code paths. Return typed `AppError` / `Result` values with actionable hints.
4. **Macro-Free First**: Prefer pure-Rust typed builders (`lilyco::arg::*`, `TypedCommand`) for full `rust-analyzer` autocomplete and fast compile times.
5. **Externalized Config & i18n**: Keep user-facing strings in TOML i18n blocks/files and runtime settings in TOML/env config rather than hardcoding them in business logic.
6. **Permissive Licensing**: All dependencies must be MIT / Apache-2.0 / BSD / ISC / Zlib compatible (no GPL/AGPL).

## Local Verification

Run these checks before submitting a PR:

```bash
# 1. Verify headless facade invariant
cargo check -p lilyco --no-default-features

# 2. Format & lint
cargo fmt --check -p lilyco -p lilyco-serve
cargo clippy --no-deps -p lilyco --features serve -p lilyco-serve --all-targets -- -D warnings

# 3. Run unit, integration, and example tests
cargo test -p lilyco --features serve --all-targets
cargo test -p lilyco-core -p lilyco-serve -p lilyco-cli -p lilyco-mcp
```

## License

By contributing to Lilyco, you agree that your contributions will be dual-licensed under **MIT OR Apache-2.0**.
