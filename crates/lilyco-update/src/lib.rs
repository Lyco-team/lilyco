//! lilyco-update：`no_std + alloc` 优先的带签名与主机白名单自更新基础件。
//!
//! 分层（详见 lilyco 仓 `docs/UPDATE-DESIGN.md`）：
//!
//! - [`manifest::Manifest`] 是事实：版本号与各平台资产（纯 `no_std + alloc`）；
//! - [`provider::Provider`] 由不同来源产出它（本机文件、清单 URL、GitHub Releases）；
//! - [`verify`] 是动作：比较版本、用 `url` crate 校验主机白名单、校验 sha256 与 ed25519 签名。
//!
//! 默认关闭 `std` 时即可在 `no_std + alloc`（WASM / 嵌入式 / 移动内核）下独立使用；
//! 启用 `std` 提供 `LocalFile`、`Cache` 与流式文件校验；启用 `http` 提供网络来源。

#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "std")]
pub mod cache;
pub mod error;
pub mod manifest;
pub mod provider;
pub mod verify;

#[cfg(feature = "http")]
pub mod http;

#[cfg(feature = "std")]
pub use cache::Cache;
pub use error::UpdateError;
pub use manifest::{Asset, Manifest};
#[cfg(feature = "std")]
pub use provider::LocalFile;
pub use provider::Provider;
pub use verify::{check, sha256_hex, verify_bytes, Trust, UpdateStatus};

/// 当前平台的标识，与清单里 `asset.platform` 的命名约定一致（纯 `no_std`，编译期确定）。
///
/// 返回 `linux-x64` / `linux-arm64` / `windows-x64` / `macos-universal` 这类字符串；
/// 其他系统返回 `{os}-{arch}` 的兜底形式。
pub fn platform_id() -> alloc::string::String {
    use alloc::format;
    use alloc::string::ToString;

    if cfg!(target_os = "macos") {
        return "macos-universal".to_string();
    }
    let os = if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_arch = "wasm32") {
        "wasm"
    } else {
        "unknown"
    };
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "wasm32") {
        "wasm32"
    } else {
        "unknown"
    };
    format!("{os}-{arch}")
}
