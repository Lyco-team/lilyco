//! 清单响应的磁盘缓存：按 URL 存响应体与 ETag。
//!
//! 用途是给 `http` feature 的来源做条件请求（`If-None-Match`）：没变就 304，
//! 复用上次的响应体，省流量也避开 GitHub API 的匿名限流。
//!
//! 目录由调用方给出（一般是 `$XDG_CACHE_HOME/<app>/update` 或 `%LOCALAPPDATA%\<app>\update`），
//! 本模块不猜路径。读写失败一律视为「没有缓存」，绝不打断更新流程。

use std::path::PathBuf;
use std::prelude::v1::*;

/// 命中缓存的一条响应。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cached {
    /// 服务端给的 `ETag`（原样保存，含引号与 `W/` 弱标记）。
    pub etag: String,
    /// 响应体。
    pub body: String,
}

/// 以目录为根的简单缓存；每个 URL 对应两个文件（`{key}.etag`、`{key}.body`）。
#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// 目录位置。
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// URL 对应的文件前缀：sha256(url)，避免 URL 里的 `/`、`?` 变成路径。
    fn key(&self, url: &str) -> PathBuf {
        self.dir.join(crate::verify::sha256_hex(url.as_bytes()))
    }

    /// 读取缓存；缺失或损坏返回 None。
    pub fn load(&self, url: &str) -> Option<Cached> {
        let key = self.key(url);
        let etag = std::fs::read_to_string(key.with_extension("etag")).ok()?;
        let body = std::fs::read_to_string(key.with_extension("body")).ok()?;
        if etag.trim().is_empty() {
            return None;
        }
        Some(Cached {
            etag: etag.trim().to_string(),
            body,
        })
    }

    /// 写入缓存；失败静默忽略（缓存只是优化）。
    pub fn store(&self, url: &str, cached: &Cached) {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let key = self.key(url);
        let _ = std::fs::write(key.with_extension("etag"), &cached.etag);
        let _ = std::fs::write(key.with_extension("body"), &cached.body);
    }

    /// 清掉一个 URL 的缓存。
    pub fn remove(&self, url: &str) {
        let key = self.key(url);
        let _ = std::fs::remove_file(key.with_extension("etag"));
        let _ = std::fs::remove_file(key.with_extension("body"));
    }
}
