use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_MAX_BODY_BYTES: usize = 2 * 1024 * 1024; // 2 MiB

/// 生产安全与限流配置（Rule of 4: 4 fields）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecurityConfig {
    /// 可选全局 Bearer Token（也支持 `LILYCO_SERVE_TOKEN` 环境变量覆盖）
    #[serde(default)]
    pub auth_token: Option<String>,
    /// CORS 允许源白名单；为空时开发模式放行任意源
    #[serde(default)]
    pub cors_origins: Vec<String>,
    /// 每秒最大请求数（None 表示不限流）
    #[serde(default)]
    pub rate_limit_per_sec: Option<u32>,
    /// 单请求 JSON 体最大字节数（默认 2 MiB）
    #[serde(default = "default_max_body_bytes")]
    pub max_body_bytes: usize,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            auth_token: None,
            cors_origins: Vec::new(),
            rate_limit_per_sec: None,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
        }
    }
}

fn default_max_body_bytes() -> usize {
    DEFAULT_MAX_BODY_BYTES
}

/// 服务网络与静态目录配置（Rule of 4: 3 fields）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkConfig {
    #[serde(default = "default_bind_addr")]
    pub bind_addr: SocketAddr,
    /// 可选静态前端目录（如 `./web/dist`）；设置后单二进制自动托管 SPA + API
    #[serde(default)]
    pub static_dir: Option<PathBuf>,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            bind_addr: default_bind_addr(),
            static_dir: None,
        }
    }
}

/// 服务启动配置（Rule of 4: 4 fields）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServeConfig {
    #[serde(default = "default_service_name")]
    pub service_name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub security: SecurityConfig,
}

fn default_service_name() -> String {
    "lilyco-serve".into()
}

fn default_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

fn default_bind_addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 4810))
}

impl ServeConfig {
    pub fn localhost(service_name: impl Into<String>, port: u16) -> Self {
        let mut cfg = Self {
            service_name: service_name.into(),
            version: default_version(),
            network: NetworkConfig {
                bind_addr: SocketAddr::from(([127, 0, 0, 1], port)),
                static_dir: None,
            },
            security: SecurityConfig::default(),
        };
        cfg.apply_env_overrides();
        cfg
    }

    pub fn bind_addr(&self) -> SocketAddr {
        self.network.bind_addr
    }

    pub fn with_static_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.network.static_dir = Some(dir.into());
        self
    }

    /// 从外置 TOML 文件加载（开启 `deny_unknown_fields` 零信任校验，并叠加环境变量覆盖）
    pub fn load_from_toml(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("read serve config `{}` failed: {e}", path.display()))?;
        let mut cfg: Self =
            toml::from_str(&raw).map_err(|e| format!("parse serve config TOML failed: {e}"))?;
        if cfg.security.max_body_bytes == 0 {
            cfg.security.max_body_bytes = DEFAULT_MAX_BODY_BYTES;
        }
        cfg.apply_env_overrides();
        Ok(cfg)
    }

    pub fn with_auth_token(mut self, token: impl Into<String>) -> Self {
        let t = token.into().trim().to_owned();
        self.security.auth_token = if t.is_empty() { None } else { Some(t) };
        self
    }

    pub fn with_rate_limit(mut self, per_sec: u32) -> Self {
        self.security.rate_limit_per_sec = (per_sec > 0).then_some(per_sec);
        self
    }

    pub fn with_cors_origins<I, S>(mut self, origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.security.cors_origins = origins.into_iter().map(Into::into).collect();
        self
    }

    fn apply_env_overrides(&mut self) {
        if let Ok(tok) = std::env::var("LILYCO_SERVE_TOKEN") {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                self.security.auth_token = Some(trimmed.to_owned());
            }
        }
        if let Ok(dir) = std::env::var("LILYCO_STATIC_DIR") {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                self.network.static_dir = Some(PathBuf::from(trimmed));
            }
        }
    }
}
