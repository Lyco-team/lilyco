//! 错误：全部具名，不带裸字符串（与 lilyco 的「错误要有类型」一致）。
//!
//! 实现手写，不引 thiserror：crate 刻意保持依赖最少。

use std::fmt;

/// 更新流程可能出现的错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// 网络 / HTTP 失败（含超时、非 2xx）。
    Network(String),
    /// 清单内容不合法（JSON 错、版本号错、缺字段、校验和格式错）。
    BadManifest(String),
    /// 下载地址不在可信主机内，或不是 https。
    UntrustedHost { url: String },
    /// 下载文件与清单里的 sha256 不一致。
    ChecksumMismatch { expected: String, actual: String },
    /// 清单签名无效（里程碑 2 使用）。
    SignatureInvalid,
    /// 清单里没有当前平台的资产。
    NoAssetForPlatform { platform: String },
    /// 本机读写失败。
    Io(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::Network(e) => write!(f, "网络错误: {e}"),
            UpdateError::BadManifest(e) => write!(f, "清单不合法: {e}"),
            UpdateError::UntrustedHost { url } => write!(f, "不可信的下载地址: {url}"),
            UpdateError::ChecksumMismatch { expected, actual } => {
                write!(f, "校验和不匹配（期望 {expected}，实际 {actual}）")
            }
            UpdateError::SignatureInvalid => write!(f, "清单签名无效"),
            UpdateError::NoAssetForPlatform { platform } => {
                write!(f, "清单里没有 {platform} 的资产")
            }
            UpdateError::Io(e) => write!(f, "读写失败: {e}"),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<std::io::Error> for UpdateError {
    fn from(e: std::io::Error) -> Self {
        UpdateError::Io(e.to_string())
    }
}
