use std::{error::Error, fs, path::PathBuf};

use clap::Subcommand;
use rapid_server::perf::{
    PerfBudget, PerfReport, Severity,
    probe::{ScanOptions, scan_url},
};

#[derive(Subcommand)]
pub enum Action {
    /// Scan an endpoint's redirect chain, Server-Timing, edge cache, and critical assets.
    Scan {
        /// Target URL to inspect (e.g. https://moji.lilyco42.top/api/account/lilyco/start)
        url: String,
        /// Optional TOML budget file overriding default thresholds
        #[arg(long)]
        budget: Option<PathBuf>,
        /// Maximum redirects to follow
        #[arg(long, default_value_t = 8)]
        max_hops: usize,
        /// Skip probing HTML-linked JS/CSS subresources
        #[arg(long)]
        no_assets: bool,
        /// Use system HTTP_PROXY/HTTPS_PROXY instead of direct connection
        #[arg(long)]
        use_proxy: bool,
        /// Per-request timeout in milliseconds
        #[arg(long, default_value_t = 10_000)]
        timeout_ms: u64,
        /// Output machine-readable JSON report
        #[arg(long)]
        json: bool,
        /// Exit non-zero when any Error-severity budget check fails (CI gate mode)
        #[arg(long)]
        fail_on_error: bool,
    },
    /// Write a starter `perf.toml` performance budget template.
    InitBudget {
        #[arg(default_value = "perf.toml")]
        path: PathBuf,
    },
}

pub fn run(action: Action) -> Result<(), Box<dyn Error>> {
    match action {
        Action::InitBudget { path } => {
            if path.exists() {
                return Err(format!("refusing to overwrite existing {}", path.display()).into());
            }
            fs::write(&path, PerfBudget::starter_toml())?;
            println!("Created {}", path.display());
            Ok(())
        }
        Action::Scan {
            url,
            budget,
            max_hops,
            no_assets,
            use_proxy,
            timeout_ms,
            json,
            fail_on_error,
        } => {
            let parsed_budget = load_budget(budget)?;
            let options = ScanOptions {
                max_hops,
                scan_assets: !no_assets,
                timeout_ms,
                direct: !use_proxy,
            };
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            let report = rt.block_on(scan_url(&url, &options, &parsed_budget))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_human_report(&report);
            }
            if fail_on_error && !report.summary.passed {
                return Err("performance budget check failed".into());
            }
            Ok(())
        }
    }
}

fn load_budget(path: Option<PathBuf>) -> Result<PerfBudget, Box<dyn Error>> {
    let Some(file) = path else {
        return Ok(PerfBudget::default());
    };
    let raw = fs::read_to_string(&file)?;
    Ok(PerfBudget::from_toml_str(&raw)?)
}

fn print_human_report(report: &PerfReport) {
    let status = if report.summary.passed {
        "PASS"
    } else {
        "FAIL"
    };
    println!(
        "=== Lilyco Perf Scan [{status}] | hops={} | critical={}ms | assets={:.1} KB ===",
        report.summary.hop_count,
        report.summary.total_ms,
        report.summary.asset_bytes as f64 / 1024.0
    );
    for (idx, hop) in report.hops.iter().enumerate() {
        let st = &hop.timing.server_timing;
        let origin = st
            .origin_ms
            .map(|v| format!(" origin={v:.0}ms"))
            .unwrap_or_default();
        let edge = st
            .edge_ms
            .map(|v| format!(" edge={v:.0}ms"))
            .unwrap_or_default();
        let cf = hop.headers.cf_cache_status.as_deref().unwrap_or("-");
        println!(
            "  Hop {}: [{}] ttfb={}ms total={}ms cf={}{}{} -> {}",
            idx + 1,
            hop.target.status,
            hop.timing.ttfb_ms,
            hop.timing.total_ms,
            cf,
            edge,
            origin,
            shorten(&hop.target.url, 96)
        );
    }
    if !report.assets.is_empty() {
        println!("--- Critical Assets ({}) ---", report.assets.len());
        for asset in &report.assets {
            let cf = asset.headers.cf_cache_status.as_deref().unwrap_or("NONE");
            let enc = asset.headers.content_encoding.as_deref().unwrap_or("plain");
            println!(
                "  [{:?}] {} | ttfb={}ms total={}ms | {:.1} KB ({enc}) | cf={cf} | {}",
                asset.kind,
                asset.target.status,
                asset.timing.ttfb_ms,
                asset.timing.total_ms,
                asset.timing.bytes as f64 / 1024.0,
                shorten(&asset.target.url, 84)
            );
        }
    }
    if report.findings.is_empty() {
        println!("Findings: none (all budgets healthy)");
    } else {
        println!("--- Findings ({}) ---", report.findings.len());
        for finding in &report.findings {
            let tag = match finding.severity {
                Severity::Info => "INFO",
                Severity::Warn => "WARN",
                Severity::Error => "ERR ",
            };
            println!("  [{tag}] {}: {}", finding.code, finding.message);
        }
    }
}

fn shorten(input: &str, max_len: usize) -> String {
    if input.chars().count() <= max_len {
        return input.to_owned();
    }
    let prefix: String = input.chars().take(max_len.saturating_sub(3)).collect();
    format!("{prefix}...")
}
