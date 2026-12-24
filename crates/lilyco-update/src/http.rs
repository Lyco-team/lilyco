//! 网络来源（feature `http`）：静态清单 URL 与 GitHub Releases。
//!
//! 用 ureq 的阻塞客户端：调用方决定放不放进后台线程。这里只做「取回并归一成
//! Manifest」，不做下载与安装。带 [`Cache`] 时用 `If-None-Match` 做条件请求。

use std::format;
use std::prelude::v1::*;

use crate::cache::{Cache, Cached};
use crate::manifest::Manifest;
use crate::provider::Provider;
use crate::UpdateError;

const UA: &str = concat!("lilyco-update/", env!("CARGO_PKG_VERSION"));
const TIMEOUT_SECS: u64 = 8;

fn env_proxy_for(url: &str) -> Option<String> {
    if url.starts_with("http://127.0.0.1")
        || url.starts_with("http://localhost")
        || url.starts_with("http://[::1]")
    {
        return None;
    }
    let keys: &[&str] = if url.starts_with("https://") {
        &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
    } else {
        &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    keys.iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()))
}

fn build_agent(url: &str) -> ureq::Agent {
    let mut builder =
        ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(TIMEOUT_SECS));
    if let Some(proxy_url) = env_proxy_for(url) {
        if let Ok(proxy) = ureq::Proxy::new(&proxy_url) {
            builder = builder.proxy(proxy);
        }
    }
    builder.build()
}

fn get(url: &str, accept: Option<&str>, cache: Option<&Cache>) -> Result<String, UpdateError> {
    if !url.starts_with("https://") && !url.starts_with("http://127.0.0.1") {
        return Err(UpdateError::UntrustedHost { url: url.into() });
    }
    let agent = build_agent(url);
    let cached = cache.and_then(|c| c.load(url));
    let mut req = agent.get(url).set("User-Agent", UA);
    if let Some(a) = accept {
        req = req.set("Accept", a);
    }
    if let Some(c) = &cached {
        req = req.set("If-None-Match", &c.etag);
    }
    match req.call() {
        Ok(resp) if resp.status() == 304 => cached
            .map(|c| c.body)
            .ok_or_else(|| UpdateError::Network("服务端返回 304 但没有缓存".into())),
        Ok(resp) => {
            let etag = resp.header("ETag").map(str::to_string);
            let body = resp
                .into_string()
                .map_err(|e| UpdateError::Network(format!("读取响应失败: {e}")))?;
            if let (Some(cache), Some(etag)) = (cache, etag) {
                cache.store(
                    url,
                    &Cached {
                        etag,
                        body: body.clone(),
                    },
                );
            }
            Ok(body)
        }
        Err(e) => Err(UpdateError::Network(e.to_string())),
    }
}

/// 直接从一个 `latest.json` 地址取清单（Cloudflare Worker、Gitea、私有镜像都走这条）。
pub struct ManifestUrl {
    url: String,
    cache: Option<Cache>,
}

impl ManifestUrl {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            cache: None,
        }
    }

    /// 用磁盘缓存做条件请求（ETag），适合定时检查的场景。
    pub fn with_cache(mut self, cache: Cache) -> Self {
        self.cache = Some(cache);
        self
    }
}

impl Provider for ManifestUrl {
    fn id(&self) -> &str {
        "manifest-url"
    }

    fn latest(&self) -> Result<Manifest, UpdateError> {
        Manifest::parse(&get(&self.url, None, self.cache.as_ref())?)
    }
}

/// GitHub Releases：优先读 Release 里的 `latest.json` 资产，没有就按文件名约定推断。
///
/// 文件名约定：`{任意前缀}-{platform}.{ext}`，例如 `myapp-1.2.0-linux-x64.tar.gz`。
/// 推断出的资产没有 sha256，因此校验会跳过（只做主机与 https 检查）：
/// 想真正校验请随 Release 附带 `latest.json`。
pub struct GitHubReleases {
    owner: String,
    repo: String,
    asset_name: String,
    cache: Option<Cache>,
}

impl GitHubReleases {
    pub fn new(owner: impl Into<String>, repo: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            repo: repo.into(),
            asset_name: "latest.json".into(),
            cache: None,
        }
    }

    /// 用磁盘缓存做条件请求（ETag）：GitHub API 对匿名请求限流，定时检查时务必开启。
    pub fn with_cache(mut self, cache: Cache) -> Self {
        self.cache = Some(cache);
        self
    }

    /// 改清单资产的名字（默认 `latest.json`）。
    pub fn with_manifest_asset(mut self, name: impl Into<String>) -> Self {
        self.asset_name = name.into();
        self
    }

    fn api(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/{}/releases/latest",
            self.owner, self.repo
        )
    }

    /// 从 Release JSON 里归一成 Manifest。
    pub fn manifest_from_release(&self, v: &serde_json::Value) -> Result<Manifest, UpdateError> {
        let tag = v["tag_name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| UpdateError::BadManifest("Release 缺少 tag_name".into()))?;
        let version = tag.trim_start_matches('v').to_string();
        let notes_url = v["html_url"].as_str().map(str::to_string);
        let assets = v["assets"].as_array().cloned().unwrap_or_default();
        let url_of = |name: &str| -> Option<String> {
            assets
                .iter()
                .find(|a| a["name"].as_str() == Some(name))
                .and_then(|a| a["browser_download_url"].as_str())
                .map(str::to_string)
        };
        if let Some(url) = url_of(&self.asset_name) {
            let m = Manifest::parse(&get(&url, None, self.cache.as_ref())?)?;
            // Release tag 是最新事实；清单里写错版本时以 tag 为准更安全
            if m.version != version {
                return Err(UpdateError::BadManifest(format!(
                    "{} 里的版本 {} 与 Release tag {tag} 不一致",
                    self.asset_name, m.version
                )));
            }
            return Ok(m);
        }
        let mut out = Vec::new();
        for a in &assets {
            let Some(name) = a["name"].as_str() else {
                continue;
            };
            let Some(url) = a["browser_download_url"].as_str() else {
                continue;
            };
            let Some(platform) = platform_from_filename(name) else {
                continue;
            };
            out.push(crate::manifest::Asset {
                platform,
                url: url.to_string(),
                sha256: String::new(),
                size: a["size"].as_u64(),
            });
        }
        if out.is_empty() {
            return Err(UpdateError::BadManifest(
                "Release 里既没有 latest.json，也没有按平台命名的资产".into(),
            ));
        }
        Ok(Manifest {
            version,
            notes_url,
            assets: out,
        })
    }
}

impl Provider for GitHubReleases {
    fn id(&self) -> &str {
        "github-releases"
    }

    fn latest(&self) -> Result<Manifest, UpdateError> {
        let text = get(
            &self.api(),
            Some("application/vnd.github+json"),
            self.cache.as_ref(),
        )?;
        let v: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| UpdateError::BadManifest(format!("GitHub 响应不是 JSON: {e}")))?;
        self.manifest_from_release(&v)
    }
}

/// `myapp-1.2.0-linux-x64.tar.gz` → `linux-x64`；识别不出返回 None。
fn platform_from_filename(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    for (os, arches) in [
        ("linux", &["x64", "arm64"][..]),
        ("windows", &["x64", "arm64"][..]),
        ("macos", &["universal", "arm64", "x64"][..]),
    ] {
        for arch in arches {
            if lower.contains(&format!("{os}-{arch}")) {
                return Some(format!("{os}-{arch}"));
            }
        }
    }
    None
}
