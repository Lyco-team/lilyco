# Security Policy

## Supported Versions

Security fixes are backported to the latest minor release of the Core 6 crates:

| Crate | Supported Version |
| :--- | :--- |
| `lilyco` | `0.3.x` |
| `lilyco-core` | `0.3.x` |
| `lilyco-serve` | `0.2.x` |
| `lilyco-cli` / `lilyco-tui` / `lilyco-mcp` | `0.3.x` |

## Security Model (`SafetyTier` T0–T3)

Lilyco enforces command-level safety tiers uniformly across CLI, HTTP (`lilyco-serve`), and AI Agent (`lilyco-mcp`) surfaces:

- **T0 (`ReadOnly`)**: Safe read-only queries; allowed on automated surfaces.
- **T1 (`Confirm`)**: State-changing operations; requires human-in-the-loop confirmation and is blocked on unattended automated HTTP/MCP calls by default.
- **T2 (`Token`)**: Privileged operations; requires explicit capability token approval and authentication.
- **T3 (`NeverAuto`)**: Destructive operations; unconditionally denied on all automated surfaces.

When exposing `lilyco-serve` beyond `127.0.0.1`, always configure:
1. `LILYCO_SERVE_TOKEN` (Bearer authentication)
2. Explicit CORS `allowed_origins`
3. Rate limiting (`rate_limit_per_minute`) and `max_body_bytes`

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.
Instead, use GitHub's **Private Vulnerability Reporting** ("Security" → "Report a vulnerability") on `lilyco-42/lilyco`, including reproduction steps and affected crate versions. We aim to acknowledge reports within 48 hours.
