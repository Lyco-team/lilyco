//! Pure-Rust (`rustls-tls`) async HTTP performance prober for `rapid_server::perf`.

#![forbid(unsafe_code)]

use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use reqwest::{
    Client,
    header::{ACCEPT, ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_ENCODING, CONTENT_TYPE, LOCATION},
};
use url::Url;

use super::{
    AssetKind, AssetProbe, HopProbe, PerfBudget, PerfError, PerfReport, ProbeHeaders, ProbeTarget,
    ProbeTiming, evaluate_report, extract_html_assets, parse_server_timing,
};

/// Options controlling a live HTTP scan run.
#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub max_hops: usize,
    pub scan_assets: bool,
    pub timeout_ms: u64,
    pub direct: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            max_hops: 8,
            scan_assets: true,
            timeout_ms: 10_000,
            direct: true,
        }
    }
}

/// Run a full redirect-chain + optional critical-asset scan against `entry_url`.
pub async fn scan_url(
    entry_url: &str,
    options: &ScanOptions,
    budget: &PerfBudget,
) -> Result<PerfReport, PerfError> {
    let client = build_client(options)?;
    let (hops, final_html) = trace_hops(&client, entry_url, options.max_hops).await?;
    let assets = if options.scan_assets {
        if let Some((final_url, html)) = final_html {
            probe_assets(&client, &final_url, &html).await
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    Ok(evaluate_report(hops, assets, budget))
}

fn build_client(options: &ScanOptions) -> Result<Client, PerfError> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|err| PerfError::Transport {
        url: "tls".into(),
        reason: err.to_string(),
    })?
    .with_root_certificates(roots)
    .with_no_client_auth();

    let mut builder = Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_millis(options.timeout_ms.max(500)));
    if options.direct {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|err| PerfError::Transport {
        url: "client".into(),
        reason: err.to_string(),
    })
}

async fn trace_hops(
    client: &Client,
    entry_url: &str,
    max_hops: usize,
) -> Result<(Vec<HopProbe>, Option<(String, String)>), PerfError> {
    let mut current = Url::parse(entry_url).map_err(|err| PerfError::InvalidUrl {
        url: entry_url.to_owned(),
        reason: err.to_string(),
    })?;
    let mut seen = HashSet::new();
    let mut hops = Vec::new();
    let mut final_html = None;

    for _ in 0..max_hops.max(1) {
        if !seen.insert(current.as_str().to_owned()) {
            return Err(PerfError::RedirectLoop {
                url: current.to_string(),
            });
        }
        let (hop, html_body) = fetch_hop(client, &current).await?;
        let next_location = hop.target.location.clone();
        let status = hop.target.status;
        let current_str = current.to_string();
        hops.push(hop);

        if matches!(status, 301 | 302 | 303 | 307 | 308)
            && let Some(loc) = next_location
        {
            current = current.join(&loc).map_err(|err| PerfError::InvalidUrl {
                url: loc,
                reason: err.to_string(),
            })?;
            continue;
        }
        if let Some(html) = html_body {
            final_html = Some((current_str, html));
        }
        break;
    }

    Ok((hops, final_html))
}

async fn fetch_hop(client: &Client, url: &Url) -> Result<(HopProbe, Option<String>), PerfError> {
    let start = Instant::now();
    let resp = client
        .get(url.clone())
        .header(ACCEPT, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8")
        .header(ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|err| PerfError::Transport {
            url: url.to_string(),
            reason: err.to_string(),
        })?;
    let ttfb_ms = start.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let location = header_str(resp.headers(), LOCATION.as_str());
    let server_timing = join_server_timing(resp.headers());
    let headers = extract_headers(resp.headers());
    let body = resp.bytes().await.map_err(|err| PerfError::Transport {
        url: url.to_string(),
        reason: err.to_string(),
    })?;
    let total_ms = start.elapsed().as_millis() as u64;
    let is_html = headers
        .content_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase()
        .contains("text/html");
    let html = is_html.then(|| String::from_utf8_lossy(&body).into_owned());

    let hop = HopProbe {
        target: ProbeTarget {
            url: url.to_string(),
            status,
            location,
        },
        timing: ProbeTiming {
            ttfb_ms,
            total_ms,
            bytes: body.len() as u64,
            server_timing,
        },
        headers,
    };
    Ok((hop, html))
}

async fn probe_assets(client: &Client, base_url: &str, html: &str) -> Vec<AssetProbe> {
    let extracted = extract_html_assets(base_url, html);
    let mut results = Vec::new();
    for (kind, asset_url) in extracted.into_iter().take(12) {
        if let Ok(parsed) = Url::parse(&asset_url)
            && let Ok(probe) = fetch_asset(client, kind, &parsed).await
        {
            results.push(probe);
        }
    }
    results
}

async fn fetch_asset(client: &Client, kind: AssetKind, url: &Url) -> Result<AssetProbe, PerfError> {
    let start = Instant::now();
    let resp = client
        .get(url.clone())
        .header(ACCEPT_ENCODING, "zstd, br, gzip")
        .send()
        .await
        .map_err(|err| PerfError::Transport {
            url: url.to_string(),
            reason: err.to_string(),
        })?;
    let ttfb_ms = start.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let server_timing = join_server_timing(resp.headers());
    let headers = extract_headers(resp.headers());
    let body = resp.bytes().await.map_err(|err| PerfError::Transport {
        url: url.to_string(),
        reason: err.to_string(),
    })?;
    let total_ms = start.elapsed().as_millis() as u64;

    Ok(AssetProbe {
        kind,
        target: ProbeTarget {
            url: url.to_string(),
            status,
            location: None,
        },
        timing: ProbeTiming {
            ttfb_ms,
            total_ms,
            bytes: body.len() as u64,
            server_timing,
        },
        headers,
    })
}

fn header_str(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn join_server_timing(headers: &reqwest::header::HeaderMap) -> super::ServerTiming {
    let combined = headers
        .get_all("server-timing")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect::<Vec<_>>()
        .join(", ");
    parse_server_timing(&combined)
}

fn extract_headers(headers: &reqwest::header::HeaderMap) -> ProbeHeaders {
    let cf_cache_status = header_str(headers, "cf-cache-status")
        .or_else(|| header_str(headers, "x-lilyco-cache"))
        .or_else(|| header_str(headers, "x-edge-cache"));
    ProbeHeaders {
        cache_control: header_str(headers, CACHE_CONTROL.as_str()),
        cf_cache_status,
        content_encoding: header_str(headers, CONTENT_ENCODING.as_str()),
        content_type: header_str(headers, CONTENT_TYPE.as_str()),
    }
}
