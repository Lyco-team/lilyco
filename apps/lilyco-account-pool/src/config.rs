use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub db_path: String,
    pub auth_secret: String,
    pub encryption_key: [u8; 32],
    pub admin_secret: String,
    pub jwt_secret: String,
    pub env: String,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let db_path = env::var("LILYCO_POOL_DB")
            .unwrap_or_else(|_| "/var/lib/lilyco-account-pool/pool.db".to_string());
        let env = env::var("LILYCO_POOL_ENV").unwrap_or_else(|_| "dev".to_string());
        let dev_defaults = env != "production";
        let auth_secret = env::var("LILYCO_POOL_AUTH_SECRET").unwrap_or_else(|_| {
            if dev_defaults {
                "dev-auth-secret".to_string()
            } else {
                format!("prod-auth-{}", std::process::id())
            }
        });
        let admin_secret = env::var("LILYCO_POOL_ADMIN_SECRET").unwrap_or_else(|_| {
            if dev_defaults {
                "dev-admin-secret".to_string()
            } else {
                String::new()
            }
        });
        let key_raw = env::var("LILYCO_POOL_ENCRYPTION_KEY").unwrap_or_else(|_| {
            if dev_defaults {
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_string()
            } else {
                String::new()
            }
        });
        let jwt_secret = env::var("LILYCO_POOL_JWT_SECRET").unwrap_or_default();
    if !dev_defaults {
        if auth_secret.is_empty()
            || admin_secret.is_empty()
            || key_raw.is_empty()
            || jwt_secret.is_empty()
            || auth_secret == "dev-auth-secret"
            || admin_secret == "dev-admin-secret"
            || key_raw == "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
            || jwt_secret == "change-me"
        {
            return Err(ConfigError::MissingProductionSecret);
        }
    }
        let encryption_key = decode_key(&key_raw)?;
        Ok(Self {
            bind: env::var("LILYCO_POOL_BIND").unwrap_or_else(|_| "127.0.0.1:8793".to_string()),
            db_path,
            auth_secret,
            encryption_key,
            admin_secret,
            jwt_secret,
            env,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("LILYCO_POOL_ENCRYPTION_KEY 长度非法：{0}")]
    InvalidEncryptionKey(String),
    #[error("production 环境必须显式配置所有 LILYCO_POOL_* 密钥")]
    MissingProductionSecret,
}

fn decode_key(raw: &str) -> Result<[u8; 32], ConfigError> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|e| ConfigError::InvalidEncryptionKey(e.to_string()))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| ConfigError::InvalidEncryptionKey("必须是 32 字节 base64".into()))?;
    Ok(arr)
}
