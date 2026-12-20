//! 来源：从哪里取得最新发布清单。
//!
//! trait 本身在 `no_std + alloc` 核心里（无网络/文件系统依赖），具体实现按 feature 引入。

use crate::manifest::Manifest;
use crate::UpdateError;

/// 一个发布清单来源。
pub trait Provider: Send + Sync {
    /// 稳定标识，用于日志与缓存目录名。
    fn id(&self) -> &str;

    /// 取得最新发布清单。实现者负责把各自格式归一成 [`Manifest`]。
    fn latest(&self) -> Result<Manifest, UpdateError>;
}

/// 本机文件来源：测试、离线演示，或宿主 App 自己把清单写到磁盘时使用。
#[cfg(feature = "std")]
pub struct LocalFile {
    path: std::path::PathBuf,
}

#[cfg(feature = "std")]
impl LocalFile {
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

#[cfg(feature = "std")]
impl Provider for LocalFile {
    fn id(&self) -> &str {
        "local-file"
    }

    fn latest(&self) -> Result<Manifest, UpdateError> {
        let text = std::fs::read_to_string(&self.path)?;
        Manifest::parse(&text)
    }
}
