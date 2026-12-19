//! 校验：主机白名单、sha256、清单签名，以及把校验结果落到检查状态上。

use crate::manifest::{Asset, Manifest};
use crate::UpdateError;

/// 信任配置：哪些主机可以下载，以及用于验签的公钥。
#[derive(Debug, Clone, Default)]
pub struct Trust {
    /// 允许的 https 主机（不含 scheme），例如 `github.com`、`objects.githubusercontent.com`。
    /// 空表示只校验 https、不限主机（仅适用本机回环或测试，不要用于生产）。
    pub hosts: Vec<String>,
    /// 内嵌的 ed25519 公钥（32 字节）。`Some` 时 [`Trust::verify_manifest`] 要求清单带有效签名。
    /// 公钥只来自应用自身，绝不从网络或清单里取。
    pub signing_key: Option<[u8; 32]>,
}

impl Trust {
    pub fn new(hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            hosts: hosts.into_iter().map(Into::into).collect(),
            signing_key: None,
        }
    }

    /// 要求清单签名由这个公钥验证。
    pub fn with_signing_key(mut self, key: [u8; 32]) -> Self {
        self.signing_key = Some(key);
        self
    }

    /// 校验清单签名（若配置了公钥）。
    ///
    /// 签名覆盖 [`Manifest::canonical_json`] 的字节，签名为 64 字节 ed25519。
    /// 没配置公钥时只返回 Ok：调用方必须显式选择这种「不验签」模式。
    pub fn verify_manifest(
        &self,
        manifest: &Manifest,
        signature: &[u8],
    ) -> Result<(), UpdateError> {
        let Some(key) = self.signing_key else {
            return Ok(());
        };
        use ed25519_dalek::{Signature, VerifyingKey};
        let vk = VerifyingKey::from_bytes(&key).map_err(|_| UpdateError::SignatureInvalid)?;
        let sig: &[u8; 64] = signature
            .try_into()
            .map_err(|_| UpdateError::SignatureInvalid)?;
        let sig = Signature::from_bytes(sig);
        vk.verify_strict(manifest.canonical_json().as_bytes(), &sig)
            .map_err(|_| UpdateError::SignatureInvalid)
    }

    /// 检查一个下载地址：必须 https，且主机（或 `*.主机` 子域）在白名单里。
    pub fn check_url(&self, url: &str) -> Result<(), UpdateError> {
        let rest = url
            .strip_prefix("https://")
            .ok_or_else(|| UpdateError::UntrustedHost { url: url.into() })?;
        // 去掉 userinfo、端口、路径，留下主机
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        let host = if authority.starts_with('[') {
            // IPv6 字面量 [::1]:8787
            authority
                .split(']')
                .next()
                .unwrap_or("")
                .trim_start_matches('[')
        } else {
            authority.split(':').next().unwrap_or("")
        };
        if host.is_empty() {
            return Err(UpdateError::UntrustedHost { url: url.into() });
        }
        if self.hosts.is_empty() {
            return Ok(());
        }
        let ok = self.hosts.iter().any(|allowed| {
            let allowed = allowed.trim_start_matches("*.");
            host.eq_ignore_ascii_case(allowed)
                || host
                    .to_ascii_lowercase()
                    .ends_with(&format!(".{}", allowed.to_ascii_lowercase()))
        });
        if ok {
            Ok(())
        } else {
            Err(UpdateError::UntrustedHost { url: url.into() })
        }
    }
}

/// 对一段字节算 sha256 十六进制（小写）。
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// 对文件流式计算 sha256：大安装包不读进内存。
pub fn sha256_file(path: &std::path::Path) -> Result<String, UpdateError> {
    use sha2::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// 校验下载好的文件与资产声明一致。
pub fn verify_file(path: &std::path::Path, asset: &Asset) -> Result<(), UpdateError> {
    let actual = sha256_file(path)?;
    if actual.eq_ignore_ascii_case(&asset.sha256) {
        Ok(())
    } else {
        Err(UpdateError::ChecksumMismatch {
            expected: asset.sha256.to_ascii_lowercase(),
            actual,
        })
    }
}

/// 当前版本与最新清单的比较结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    UpToDate {
        current: String,
    },
    Available {
        current: String,
        latest: String,
        manifest: Manifest,
    },
}

impl UpdateStatus {
    pub fn is_available(&self) -> bool {
        matches!(self, UpdateStatus::Available { .. })
    }
}

/// 比较当前版本与清单版本。`latest` 带 `v` 前缀也能接受。
pub fn check(current: &str, manifest: Manifest) -> Result<UpdateStatus, UpdateError> {
    let cur = semver::Version::parse(current.trim_start_matches('v'))
        .map_err(|e| UpdateError::BadManifest(format!("当前版本 {current:?} 不是语义版本: {e}")))?;
    let latest = semver::Version::parse(manifest.version.trim_start_matches('v'))
        .map_err(|e| UpdateError::BadManifest(format!("清单版本不是语义版本: {e}")))?;
    if latest > cur {
        Ok(UpdateStatus::Available {
            current: cur.to_string(),
            latest: latest.to_string(),
            manifest,
        })
    } else {
        Ok(UpdateStatus::UpToDate {
            current: cur.to_string(),
        })
    }
}
