//! lilyco-update：带签名与主机白名单的自更新基础件。
//!
//! 分层（详见 lilyco 仓 `docs/UPDATE-DESIGN.md`）：
//!
//! - [`manifest::Manifest`] 是事实：版本号与各平台资产；
//! - [`provider::Provider`] 由不同来源产出它（本机文件、清单 URL、GitHub Releases）；
//! - [`verify`] 是动作：比较版本、检查地址、校验 sha256 与签名。
//!
//! 模块不替应用决定界面，也不做后台静默热更新：它给出状态与校验过的文件，
//! 安装步骤交给应用自己的脚本。

pub mod cache;
pub mod error;
pub mod manifest;
pub mod provider;
pub mod verify;

#[cfg(feature = "http")]
pub mod http;

pub use cache::Cache;
pub use error::UpdateError;
pub use manifest::{Asset, Manifest};
pub use provider::{LocalFile, Provider};
pub use verify::{check, sha256_hex, Trust, UpdateStatus};

/// 当前平台的标识，与清单里 `asset.platform` 的命名约定一致。
///
/// 返回 `linux-x64` / `linux-arm64` / `windows-x64` / `macos-universal` 这类字符串；
/// 其他系统返回 `{os}-{arch}` 的兜底形式。
pub fn platform_id() -> String {
    let os = match std::env::consts::OS {
        "macos" => return "macos-universal".to_string(),
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}
