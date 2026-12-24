//! Web and edge performance scanner domain model, TOML budget loader, and audit engine.
//!
//! Designed for zero-trust, deterministic CI gating and human-readable latency triage:
//! traces redirect chains, parses `Server-Timing` (`cfEdge`, `cfOrigin`, `cfWorker`),
//! inspects HTML-linked critical assets, and flags double-bridge redirects, uncached edge
//! assets, uncompressed payloads, slow origins, and third-party blocking scripts.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(feature = "perf-probe")]
pub mod probe;

/// Errors returned while loading budgets or scanning an endpoint.
#[derive(Debug, Error)]
pub enum PerfError {
    #[error("invalid perf budget TOML: {0}")]
    InvalidBudget(String),
    #[error("invalid URL '{url}': {reason}")]
    InvalidUrl { url: String, reason: String },
    #[error("HTTP transport failed for '{url}': {reason}")]
    Transport { url: String, reason: String },
    #[error("redirect loop detected at '{url}'")]
    RedirectLoop { url: String },
}

/// Externalized performance budget loaded from `perf.toml`.
/// DTO exception (>4 fields): mirrors flat TOML configuration keys directly.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct PerfBudget {
    pub max_hops: usize,
    pub max_ttfb_ms: u64,
    pub max_total_ms: u64,
    pub max_origin_ms: f64,
    pub max_asset_kb: u64,
    pub require_edge_cache: bool,
    pub require_compression: bool,
    pub forbid_third_party_scripts: bool,
}

impl Default for PerfBudget {
    fn default() -> Self {
        Self {
            max_hops: 2,
            max_ttfb_ms: 250,
            max_total_ms: 900,
            max_origin_ms: 80.0,
            max_asset_kb: 120,
            require_edge_cache: true,
            require_compression: true,
            forbid_third_party_scripts: true,
        }
    }
}

impl PerfBudget {
    /// Parse a performance budget from TOML text.
    pub fn from_toml_str(raw: &str) -> Result<Self, PerfError> {
        toml::from_str(raw).map_err(|err| PerfError::InvalidBudget(err.to_string()))
    }

    /// Render a commented starter `perf.toml` template.
    pub fn starter_toml() -> &'static str {
        r#"# Lilyco Rapid performance scan budget (used by `lilyco-rapid perf scan --budget perf.toml`)
max_hops = 2
max_ttfb_ms = 250
max_total_ms = 900
max_origin_ms = 80.0
max_asset_kb = 120
require_edge_cache = true
require_compression = true
forbid_third_party_scripts = true
"#
    }
}

/// Parsed `Server-Timing` metrics emitted by Cloudflare or compatible edges.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ServerTiming {
    pub edge_ms: Option<f64>,
    pub origin_ms: Option<f64>,
    pub worker_ms: Option<f64>,
    pub cache_desc: Option<String>,
}

/// Target URL and status observed for one HTTP hop or asset request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProbeTarget {
    pub url: String,
    pub status: u16,
    pub location: Option<String>,
}

/// Measured timing and wire byte size for one request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProbeTiming {
    pub ttfb_ms: u64,
    pub total_ms: u64,
    pub bytes: u64,
    pub server_timing: ServerTiming,
}

/// Caching and encoding headers captured for diagnostics.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProbeHeaders {
    pub cache_control: Option<String>,
    pub cf_cache_status: Option<String>,
    pub content_encoding: Option<String>,
    pub content_type: Option<String>,
}

/// Single navigation or redirect hop result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HopProbe {
    pub target: ProbeTarget,
    pub timing: ProbeTiming,
    pub headers: ProbeHeaders,
}

/// Asset category extracted from an HTML document.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Script,
    Stylesheet,
    Preload,
}

/// Single critical asset fetch result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssetProbe {
    pub kind: AssetKind,
    pub target: ProbeTarget,
    pub timing: ProbeTiming,
    pub headers: ProbeHeaders,
}

/// Severity of an audit finding.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warn,
    Error,
}

/// Actionable performance diagnostic finding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub code: String,
    pub target: String,
    pub message: String,
}

/// High-level summary of a performance scan run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfSummary {
    pub hop_count: usize,
    pub total_ms: u64,
    pub asset_bytes: u64,
    pub passed: bool,
}

/// Complete performance scan report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PerfReport {
    pub summary: PerfSummary,
    pub hops: Vec<HopProbe>,
    pub assets: Vec<AssetProbe>,
    pub findings: Vec<Finding>,
}

/// Parse one or more `Server-Timing` header values into structured metrics.
pub fn parse_server_timing(raw: &str) -> ServerTiming {
    let mut out = ServerTiming::default();
    for entry in raw.split(',') {
        let mut parts = entry.split(';').map(str::trim);
        let Some(name) = parts.next() else {
            continue;
        };
        let dur = parts
            .clone()
            .find_map(|p| p.strip_prefix("dur=").and_then(|v| v.parse::<f64>().ok()));
        let desc = parts.find_map(|p| {
            p.strip_prefix("desc=")
                .map(|v| v.trim_matches('"').to_owned())
        });
        match name.to_ascii_lowercase().as_str() {
            "cfedge" => out.edge_ms = dur,
            "cforigin" => out.origin_ms = dur,
            "cfworker" => out.worker_ms = dur,
            "cfcachestatus" => out.cache_desc = desc,
            _ => {}
        }
    }
    out
}

/// Extract critical `<script src=...>` and `<link rel="stylesheet" href=...>` URLs from HTML.
pub fn extract_html_assets(base_url: &str, html: &str) -> Vec<(AssetKind, String)> {
    let mut found = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;

    while let Some(rel) = lower[cursor..].find('<') {
        let start = cursor + rel;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag_raw = &html[start..=start + end_rel];
        let tag_low = &lower[start..=start + end_rel];
        cursor = start + end_rel + 1;

        if tag_low.starts_with("<script") {
            if let Some(src) = extract_attr(tag_raw, "src") {
                push_unique(&mut found, AssetKind::Script, resolve_url(base_url, &src));
            }
        } else if tag_low.starts_with("<link") {
            let rel_val = extract_attr(tag_raw, "rel")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let kind = if rel_val.contains("stylesheet") {
                Some(AssetKind::Stylesheet)
            } else if rel_val.contains("modulepreload") || rel_val.contains("preload") {
                Some(AssetKind::Preload)
            } else {
                None
            };
            if let (Some(kind), Some(href)) = (kind, extract_attr(tag_raw, "href")) {
                push_unique(&mut found, kind, resolve_url(base_url, &href));
            }
        }
    }
    found
}

/// Evaluate measured hops and assets against a `PerfBudget`.
pub fn evaluate_report(
    hops: Vec<HopProbe>,
    assets: Vec<AssetProbe>,
    budget: &PerfBudget,
) -> PerfReport {
    let mut findings = Vec::new();
    let hop_count = hops.len();
    let hop_ms: u64 = hops.iter().map(|h| h.timing.total_ms).sum();
    let asset_ms: u64 = assets.iter().map(|a| a.timing.total_ms).max().unwrap_or(0);
    let total_ms = hop_ms.saturating_add(asset_ms);
    let asset_bytes: u64 = assets.iter().map(|a| a.timing.bytes).sum();

    audit_hops(&hops, budget, &mut findings);
    audit_assets(&hops, &assets, budget, &mut findings);

    if total_ms > budget.max_total_ms {
        findings.push(Finding {
            severity: Severity::Error,
            code: "E_TOTAL_BUDGET".into(),
            target: hops
                .first()
                .map(|h| h.target.url.clone())
                .unwrap_or_default(),
            message: format!(
                "critical path total {total_ms}ms exceeds budget {}ms (redirects {hop_ms}ms + slowest asset {asset_ms}ms)",
                budget.max_total_ms
            ),
        });
    }

    let passed = !findings.iter().any(|f| f.severity == Severity::Error);
    PerfReport {
        summary: PerfSummary {
            hop_count,
            total_ms,
            asset_bytes,
            passed,
        },
        hops,
        assets,
        findings,
    }
}

fn audit_hops(hops: &[HopProbe], budget: &PerfBudget, findings: &mut Vec<Finding>) {
    if hops.len() > budget.max_hops {
        findings.push(Finding {
            severity: Severity::Error,
            code: "E_TOO_MANY_HOPS".into(),
            target: hops
                .first()
                .map(|h| h.target.url.clone())
                .unwrap_or_default(),
            message: format!(
                "redirect chain has {} hops (budget <= {}); collapse intermediate bridge redirects",
                hops.len(),
                budget.max_hops
            ),
        });
    }

    for pair in hops.windows(2) {
        if same_host(&pair[0].target.url, &pair[1].target.url) && is_redirect(pair[1].target.status)
        {
            findings.push(Finding {
                severity: Severity::Warn,
                code: "W_DOUBLE_BRIDGE".into(),
                target: pair[1].target.url.clone(),
                message: format!(
                    "same-host double redirect detected ({} -> {}); jump directly to the final IdP/endpoint",
                    pair[0].target.url, pair[1].target.url
                ),
            });
        }
    }

    for hop in hops {
        if hop.timing.ttfb_ms > budget.max_ttfb_ms {
            findings.push(Finding {
                severity: Severity::Error,
                code: "E_TTFB_BUDGET".into(),
                target: hop.target.url.clone(),
                message: format!(
                    "TTFB {}ms exceeds budget {}ms",
                    hop.timing.ttfb_ms, budget.max_ttfb_ms
                ),
            });
        }
        if let Some(origin_ms) = hop.timing.server_timing.origin_ms
            && origin_ms > budget.max_origin_ms
        {
            findings.push(Finding {
                severity: Severity::Warn,
                code: "W_SLOW_ORIGIN".into(),
                target: hop.target.url.clone(),
                message: format!(
                    "cfOrigin {origin_ms:.1}ms exceeds budget {:.1}ms; check DB/upstream calls before redirect",
                    budget.max_origin_ms
                ),
            });
        }
    }
}

fn audit_assets(
    hops: &[HopProbe],
    assets: &[AssetProbe],
    budget: &PerfBudget,
    findings: &mut Vec<Finding>,
) {
    let page_url = hops
        .last()
        .map(|h| h.target.url.as_str())
        .unwrap_or_default();
    let max_bytes = budget.max_asset_kb.saturating_mul(1024);

    for asset in assets {
        let url = &asset.target.url;
        if budget.forbid_third_party_scripts
            && asset.kind == AssetKind::Script
            && !page_url.is_empty()
            && !same_host(page_url, url)
        {
            findings.push(Finding {
                severity: Severity::Warn,
                code: "W_THIRD_PARTY_SCRIPT".into(),
                target: url.clone(),
                message: "external script inside critical HTML adds DNS/TLS latency and risks CSP violations".into(),
            });
        }
        if asset.timing.bytes > max_bytes {
            findings.push(Finding {
                severity: Severity::Error,
                code: "E_ASSET_SIZE_BUDGET".into(),
                target: url.clone(),
                message: format!(
                    "asset size {:.1} KB exceeds budget {} KB",
                    asset.timing.bytes as f64 / 1024.0,
                    budget.max_asset_kb
                ),
            });
        }
        if budget.require_edge_cache && same_host(page_url, url) {
            let cf = asset
                .headers
                .cf_cache_status
                .as_deref()
                .unwrap_or("")
                .to_ascii_uppercase();
            let cc = asset
                .headers
                .cache_control
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            if cf != "HIT" && cf != "REVALIDATED" && cf != "STALE" {
                findings.push(Finding {
                    severity: Severity::Warn,
                    code: "W_EDGE_CACHE_MISS".into(),
                    target: url.clone(),
                    message: format!(
                        "asset did not hit edge cache (cf-cache-status={}, cache-control='{}'); wire caches.default or static CDN path",
                        if cf.is_empty() { "NONE" } else { &cf },
                        cc
                    ),
                });
            }
        }
        if budget.require_compression && asset.timing.bytes > 4096 {
            let enc = asset
                .headers
                .content_encoding
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            if !enc.contains("zstd") && !enc.contains("br") && !enc.contains("gzip") {
                findings.push(Finding {
                    severity: Severity::Warn,
                    code: "W_UNCOMPRESSED".into(),
                    target: url.clone(),
                    message: format!(
                        "asset ({} bytes) lacks zstd/br/gzip Content-Encoding",
                        asset.timing.bytes
                    ),
                });
            }
        }
    }
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn extract_host(url: &str) -> Option<&str> {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest)?;
    let authority = after_scheme.split('/').next()?;
    let host = authority.split('@').next_back()?;
    Some(host.split(':').next().unwrap_or(host))
}

fn same_host(a: &str, b: &str) -> bool {
    match (extract_host(a), extract_host(b)) {
        (Some(ha), Some(hb)) => ha.eq_ignore_ascii_case(hb),
        _ => false,
    }
}

fn resolve_url(base: &str, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_owned();
    }
    let Some((scheme, rest)) = base.split_once("://") else {
        return trimmed.to_owned();
    };
    let origin = rest.split('/').next().unwrap_or_default();
    if trimmed.starts_with("//") {
        return format!("{scheme}:{trimmed}");
    }
    if trimmed.starts_with('/') {
        return format!("{scheme}://{origin}{trimmed}");
    }
    let dir = base
        .rsplit_once('/')
        .map(|(prefix, _)| prefix)
        .unwrap_or(base);
    format!("{dir}/{trimmed}")
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr}=");
    let mut offset = 0;
    while let Some(pos) = lower[offset..].find(&needle) {
        let abs = offset + pos;
        let prev = tag[..abs].chars().next_back();
        if prev.is_some_and(|c| !c.is_ascii_whitespace()) {
            offset = abs + needle.len();
            continue;
        }
        let val_start = abs + needle.len();
        let rest = &tag[val_start..];
        let mut chars = rest.chars();
        let first = chars.next()?;
        if first == '"' || first == '\'' {
            let end = rest[1..].find(first)?;
            return Some(rest[1..1 + end].to_owned());
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .unwrap_or(rest.len());
        return Some(rest[..end].to_owned());
    }
    None
}

fn push_unique(items: &mut Vec<(AssetKind, String)>, kind: AssetKind, url: String) {
    if !url.is_empty() && !items.iter().any(|(_, existing)| existing == &url) {
        items.push((kind, url));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cloudflare_server_timing_and_extracts_html_assets() {
        let st = parse_server_timing(
            r#"cfCacheStatus;desc="DYNAMIC", cfEdge;dur=11, cfOrigin;dur=19.5, cfWorker;dur=2"#,
        );
        assert_eq!(st.cache_desc.as_deref(), Some("DYNAMIC"));
        assert_eq!(st.edge_ms, Some(11.0));
        assert_eq!(st.origin_ms, Some(19.5));
        assert_eq!(st.worker_ms, Some(2.0));

        let html = r#"<head>
            <link rel="stylesheet" href="/api/v1/account/ui/abc.css">
            <script type="module" src="/api/v1/account/ui/abc.js"></script>
            <script src="https://static.cloudflareinsights.com/beacon.min.js"></script>
        </head>"#;
        let assets = extract_html_assets("https://lilyco42.top/api/v1/account/authorize", html);
        assert_eq!(assets.len(), 3);
        assert_eq!(
            assets[0],
            (
                AssetKind::Stylesheet,
                "https://lilyco42.top/api/v1/account/ui/abc.css".into()
            )
        );
        assert_eq!(
            assets[1],
            (
                AssetKind::Script,
                "https://lilyco42.top/api/v1/account/ui/abc.js".into()
            )
        );
    }

    #[test]
    fn flags_double_bridge_uncached_asset_and_third_party_beacon() {
        let hops = vec![
            HopProbe {
                target: ProbeTarget {
                    url: "https://moji.lilyco42.top/api/account/lilyco/start".into(),
                    status: 303,
                    location: Some("https://moji.lilyco42.top/api/lilyco/authorize".into()),
                },
                timing: ProbeTiming {
                    ttfb_ms: 185,
                    total_ms: 185,
                    bytes: 0,
                    server_timing: ServerTiming::default(),
                },
                headers: ProbeHeaders::default(),
            },
            HopProbe {
                target: ProbeTarget {
                    url: "https://moji.lilyco42.top/api/lilyco/authorize".into(),
                    status: 303,
                    location: Some("https://lilyco42.top/api/v1/account/authorize".into()),
                },
                timing: ProbeTiming {
                    ttfb_ms: 310,
                    total_ms: 310,
                    bytes: 0,
                    server_timing: ServerTiming {
                        origin_ms: Some(120.0),
                        ..Default::default()
                    },
                },
                headers: ProbeHeaders::default(),
            },
            HopProbe {
                target: ProbeTarget {
                    url: "https://lilyco42.top/api/v1/account/authorize".into(),
                    status: 200,
                    location: None,
                },
                timing: ProbeTiming {
                    ttfb_ms: 160,
                    total_ms: 160,
                    bytes: 871,
                    server_timing: ServerTiming::default(),
                },
                headers: ProbeHeaders::default(),
            },
        ];
        let assets = vec![
            AssetProbe {
                kind: AssetKind::Script,
                target: ProbeTarget {
                    url: "https://lilyco42.top/api/v1/account/ui/a.js".into(),
                    status: 200,
                    location: None,
                },
                timing: ProbeTiming {
                    ttfb_ms: 270,
                    total_ms: 430,
                    bytes: 100_629,
                    server_timing: ServerTiming::default(),
                },
                headers: ProbeHeaders {
                    cache_control: Some("public, max-age=31536000, immutable".into()),
                    cf_cache_status: None,
                    content_encoding: Some("zstd".into()),
                    content_type: Some("text/javascript".into()),
                },
            },
            AssetProbe {
                kind: AssetKind::Script,
                target: ProbeTarget {
                    url: "https://static.cloudflareinsights.com/beacon.min.js".into(),
                    status: 200,
                    location: None,
                },
                timing: ProbeTiming {
                    ttfb_ms: 90,
                    total_ms: 100,
                    bytes: 8000,
                    server_timing: ServerTiming::default(),
                },
                headers: ProbeHeaders {
                    content_encoding: Some("gzip".into()),
                    ..Default::default()
                },
            },
        ];

        let report = evaluate_report(hops, assets, &PerfBudget::default());
        assert!(!report.summary.passed);
        let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
        assert!(codes.contains(&"E_TOO_MANY_HOPS"));
        assert!(codes.contains(&"W_DOUBLE_BRIDGE"));
        assert!(codes.contains(&"E_TTFB_BUDGET"));
        assert!(codes.contains(&"W_SLOW_ORIGIN"));
        assert!(codes.contains(&"W_EDGE_CACHE_MISS"));
        assert!(codes.contains(&"W_THIRD_PARTY_SCRIPT"));
        assert!(codes.contains(&"E_TOTAL_BUDGET"));
    }

    #[test]
    fn starter_toml_roundtrips_cleanly() {
        let parsed = PerfBudget::from_toml_str(PerfBudget::starter_toml())
            .expect("starter budget TOML must parse");
        assert_eq!(parsed, PerfBudget::default());
    }
}
