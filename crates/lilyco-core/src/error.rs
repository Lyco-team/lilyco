use alloc::string::{String, ToString};
use core::fmt;
use serde::de::{self, EnumAccess, VariantAccess};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// App 的统一错误类型
///
/// 覆盖参数错误、输入无效、运行错误、取消信号、IO 和序列化等场景。
/// 在 `no_std + alloc` 模式下同样可用（`Io` 变体仅在 `std` 特性下启用）。
#[derive(Debug)]
pub enum AppError {
    InvalidArg(String),
    InvalidInput(String),
    Runtime(String),
    Cancelled,
    Safety(String),
    #[cfg(feature = "std")]
    Io(std::io::Error),
    Serialize(serde_json::Error),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::InvalidArg(msg) => write!(f, "参数错误: {msg}"),
            AppError::InvalidInput(msg) => write!(f, "输入无效: {msg}"),
            AppError::Runtime(msg) => write!(f, "执行失败: {msg}"),
            AppError::Cancelled => f.write_str("已取消"),
            AppError::Safety(msg) => write!(f, "安全门: {msg}"),
            #[cfg(feature = "std")]
            AppError::Io(e) => write!(f, "IO 错误: {e}"),
            AppError::Serialize(e) => write!(f, "序列化错误: {e}"),
        }
    }
}

impl core::error::Error for AppError {}

#[cfg(feature = "std")]
impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::Io(err)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        AppError::Serialize(err)
    }
}

// ── Serialize ──────────────────────────────────────────────

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            AppError::Cancelled => serializer.serialize_unit_variant("AppError", 3, "Cancelled"),
            _ => {
                let msg = self.message();
                serializer.serialize_newtype_variant(
                    "AppError",
                    self.variant_index(),
                    self.variant_name(),
                    &msg,
                )
            }
        }
    }
}

// ── Deserialize ────────────────────────────────────────────

impl<'de> Deserialize<'de> for AppError {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_enum("AppError", VARIANTS, AppErrorVisitor)
    }
}

const VARIANTS: &[&str] = &[
    "InvalidArg",
    "InvalidInput",
    "Runtime",
    "Cancelled",
    "Io",
    "Serialize",
    "Safety",
];

struct AppErrorVisitor;

impl<'de> de::Visitor<'de> for AppErrorVisitor {
    type Value = AppError;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an AppError variant")
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        let (variant, data): (&str, _) = data.variant()?;
        match variant {
            "InvalidArg" => Ok(AppError::InvalidArg(data.newtype_variant()?)),
            "InvalidInput" => Ok(AppError::InvalidInput(data.newtype_variant()?)),
            "Runtime" => Ok(AppError::Runtime(data.newtype_variant()?)),
            "Cancelled" => {
                data.unit_variant()?;
                Ok(AppError::Cancelled)
            }
            "Safety" => {
                let msg: String = data.newtype_variant()?;
                Ok(AppError::Safety(msg))
            }
            #[cfg(feature = "std")]
            "Io" => {
                let msg: String = data.newtype_variant()?;
                Ok(AppError::Io(std::io::Error::other(msg)))
            }
            #[cfg(not(feature = "std"))]
            "Io" => {
                let msg: String = data.newtype_variant()?;
                Ok(AppError::Runtime(msg))
            }
            #[cfg(feature = "std")]
            "Serialize" => {
                let msg: String = data.newtype_variant()?;
                Ok(AppError::Serialize(serde_json::Error::io(
                    std::io::Error::other(msg),
                )))
            }
            #[cfg(not(feature = "std"))]
            "Serialize" => {
                let msg: String = data.newtype_variant()?;
                Ok(AppError::Runtime(msg))
            }
            _ => Err(de::Error::unknown_variant(variant, VARIANTS)),
        }
    }
}

// ── helpers ────────────────────────────────────────────────

impl AppError {
    fn variant_index(&self) -> u32 {
        match self {
            AppError::InvalidArg(_) => 0,
            AppError::InvalidInput(_) => 1,
            AppError::Runtime(_) => 2,
            AppError::Cancelled => 3,
            AppError::Safety(_) => 4,
            #[cfg(feature = "std")]
            AppError::Io(_) => 5,
            AppError::Serialize(_) => 6,
        }
    }

    fn variant_name(&self) -> &'static str {
        match self {
            AppError::InvalidArg(_) => "InvalidArg",
            AppError::InvalidInput(_) => "InvalidInput",
            AppError::Runtime(_) => "Runtime",
            AppError::Cancelled => "Cancelled",
            AppError::Safety(_) => "Safety",
            #[cfg(feature = "std")]
            AppError::Io(_) => "Io",
            AppError::Serialize(_) => "Serialize",
        }
    }

    fn message(&self) -> String {
        match self {
            AppError::InvalidArg(msg)
            | AppError::InvalidInput(msg)
            | AppError::Runtime(msg)
            | AppError::Safety(msg) => msg.clone(),
            AppError::Cancelled => String::new(),
            #[cfg(feature = "std")]
            AppError::Io(e) => e.to_string(),
            AppError::Serialize(e) => e.to_string(),
        }
    }
}
