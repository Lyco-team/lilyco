//! 错误：全部具名，由 `thiserror` 2.x（`no_std` 原生支持）派生 `Display` 与 `core::error::Error`。

use alloc::string::String;
use thiserror::Error;

/// 更新流程可能出现的错误。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UpdateError {
    /// 网络 / HTTP 失败（含超时、非 2xx）。
    #[error("网络错误: {0}")]
    Network(String),
    /// 清单内容不合法（JSON 错、版本号错、缺字段、校验和格式错）。
    #[error("清单不合法: {0}")]
    BadManifest(String),
    /// 下载地址不在可信主机内，或不是 https。
    #[error("不可信的下载地址: {url}")]
    UntrustedHost { url: String },
    /// 下载文件与清单里的 sha256 不一致。
    #[error("校验和不匹配（期望 {expected}，实际 {actual}）")]
    ChecksumMismatch { expected: String, actual: String },
    /// 清单签名无效。
    #[error("清单签名无效")]
    SignatureInvalid,
    /// 清单里没有当前平台的资产。
    #[error("清单里没有 {platform} 的资产")]
    NoAssetForPlatform { platform: String },
    /// 本机读写失败。
    #[error("读写失败: {0}")]
    Io(String),
}

#[cfg(feature = "std")]
impl From<std::io::Error> for UpdateError {
    fn from(e: std::io::Error) -> Self {
        use alloc::string::ToString;
        UpdateError::Io(e.to_string())
    }
}
