//! 清单：发布方声明的「最新版本 + 各平台资产」（纯 `no_std + alloc`）。
//!
//! 解析一律 `deny_unknown_fields`：清单来自网络，多余字段说明对格式的理解已经
//! 不一致，宁可报错也不静默忽略。

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use url::Url;

/// 一份发布清单（`latest.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// 语义版本，不带 `v` 前缀，例如 `0.5.21`。
    pub version: String,
    /// 发布说明页（可选）。
    #[serde(default)]
    pub notes_url: Option<String>,
    /// 各平台的可下载资产。
    pub assets: Vec<Asset>,
}

/// 一个平台对应的可下载文件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// 平台标识，与 [`crate::platform_id`] 的返回值比较，例如 `linux-x64`。
    pub platform: String,
    /// 下载地址，必须是 https。
    pub url: String,
    /// 小写十六进制 sha256（64 位）。
    pub sha256: String,
    /// 文件大小（字节，可选，用于下载前提示）。
    #[serde(default)]
    pub size: Option<u64>,
}

impl Manifest {
    /// 解析清单 JSON，并做结构校验（版本可解析、至少一个资产、每个资产字段合法）。
    pub fn parse(json: &str) -> Result<Self, crate::UpdateError> {
        let m: Manifest = serde_json::from_str(json)
            .map_err(|e| crate::UpdateError::BadManifest(format!("JSON 解析失败: {e}")))?;
        m.validate()?;
        Ok(m)
    }

    /// 结构校验，不涉及网络。
    pub fn validate(&self) -> Result<(), crate::UpdateError> {
        semver::Version::parse(&self.version).map_err(|e| {
            crate::UpdateError::BadManifest(format!("version 不是语义版本 {:?}: {e}", self.version))
        })?;
        if self.assets.is_empty() {
            return Err(crate::UpdateError::BadManifest("assets 为空".into()));
        }
        for a in &self.assets {
            validate_asset(a)?;
        }
        Ok(())
    }

    /// 取某个平台的资产。
    pub fn asset_for(&self, platform: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.platform == platform)
    }

    /// 规范化 JSON（对象键按字典序排序、无多余空白）用于签名校验：同一份清单
    /// 经不同工具重新序列化后仍得到同一串字节。
    pub fn canonical_json(&self) -> String {
        let value = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        canonicalize(&value)
    }
}

fn validate_asset(asset: &Asset) -> Result<(), crate::UpdateError> {
    if asset.platform.trim().is_empty() {
        return Err(crate::UpdateError::BadManifest(
            "asset.platform 为空".into(),
        ));
    }
    let parsed = Url::parse(&asset.url).map_err(|_| crate::UpdateError::UntrustedHost {
        url: asset.url.clone(),
    })?;
    if parsed.scheme() != "https" || parsed.host().is_none() {
        return Err(crate::UpdateError::UntrustedHost {
            url: asset.url.clone(),
        });
    }
    let mut raw = [0u8; 32];
    if asset.sha256.len() != 64 || const_hex::decode_to_slice(&asset.sha256, &mut raw).is_err() {
        return Err(crate::UpdateError::BadManifest(format!(
            "{} 的 sha256 不是 64 位十六进制",
            asset.platform
        )));
    }
    Ok(())
}

/// 递归按键排序地重新序列化一个 JSON 值（利用 `BTreeMap` 保证确定性键序，无 panic）。
fn canonicalize(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::Object(map) => {
            let sorted: BTreeMap<&str, &Value> =
                map.iter().map(|(k, val)| (k.as_str(), val)).collect();
            let inner: Vec<String> = sorted
                .into_iter()
                .map(|(k, val)| {
                    let key = serde_json::to_string(k).unwrap_or_default();
                    format!("{key}:{}", canonicalize(val))
                })
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(canonicalize).collect();
            format!("[{}]", inner.join(","))
        }
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}
