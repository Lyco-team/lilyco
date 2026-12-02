//! 强类型无宏参数构造器：完全依托 `rust-analyzer` 原生类型推导提供代码补全，
//! 无需过程宏属性 `#[arg(...)]`，也无需自研语言服务器（LSP）。

use std::marker::PhantomData;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use lilyco_core::{AppError, ArgKind, ArgSchema};
use serde::Serialize;
use serde_json::Value;

/// 可从 `CommandSchema` JSON 参数中强类型提取的值类型
pub trait ArgValue: Sized + Send + Sync + 'static {
    fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError>;
}

/// 数值参数标记 trait：仅数值类型的 `Arg<T>` 才会向 IDE 暴露 `.range(...)` 补全
pub trait NumericArg: ArgValue + Copy {
    fn to_f64(self) -> f64;
}

/// 强类型参数描述（Rule of 4: 2 fields）
#[must_use]
pub struct Arg<T> {
    schema: ArgSchema,
    _ty: PhantomData<fn() -> T>,
}

impl<T: ArgValue> Arg<T> {
    pub(crate) fn new(name: impl Into<String>, kind: ArgKind) -> Self {
        Self {
            schema: ArgSchema {
                name: name.into(),
                about: String::new(),
                kind,
                required: true,
                default: None,
            },
            _ty: PhantomData,
        }
    }

    /// 填写参数说明（显示在 CLI `--help`、TUI、Web GUI、OpenAPI 3.1 与 MCP 中）
    pub fn about(mut self, text: impl Into<String>) -> Self {
        self.schema.about = text.into();
        self
    }

    /// 设为可选参数并赋予强类型默认值（编译期检查类型，IDE 原生补全）
    pub fn default_val(mut self, value: T) -> Self
    where
        T: Serialize,
    {
        self.schema.required = false;
        self.schema.default = serde_json::to_value(value).ok();
        self
    }

    /// 转为 `Option<T>` 可选参数：未传时 handler 直接收到 `None`
    pub fn optional(mut self) -> Arg<Option<T>> {
        self.schema.required = false;
        self.schema.default = None;
        Arg {
            schema: self.schema,
            _ty: PhantomData,
        }
    }

    pub fn schema(&self) -> &ArgSchema {
        &self.schema
    }

    pub fn into_schema(self) -> ArgSchema {
        self.schema
    }

    pub(crate) fn extract_from(schema: &ArgSchema, args: &Value) -> Result<T, AppError> {
        let raw = args.get(&schema.name).filter(|v| !v.is_null());
        let effective = raw.or(schema.default.as_ref());
        T::extract(effective, schema)
    }
}

impl<T: NumericArg> Arg<T> {
    /// 限定数值上下界（仅数值类型 `Arg<T>` 出现此方法）
    pub fn range(mut self, bounds: RangeInclusive<T>) -> Self {
        self.schema.kind = ArgKind::Number {
            min: Some((*bounds.start()).to_f64()),
            max: Some((*bounds.end()).to_f64()),
        };
        self
    }
}

impl Arg<PathBuf> {
    /// 要求路径必须存在（仅 `Arg<PathBuf>` 出现此方法）
    pub fn must_exist(mut self) -> Self {
        self.schema.kind = ArgKind::Path { must_exist: true };
        self
    }
}

/// 文本参数（`Arg<String>`）
pub fn text(name: impl Into<String>) -> Arg<String> {
    Arg::new(name, ArgKind::Text)
}

/// 布尔开关参数（`Arg<bool>`，默认 `false`）
pub fn flag(name: impl Into<String>) -> Arg<bool> {
    Arg::new(name, ArgKind::Flag).default_val(false)
}

/// 强类型数值参数（`Arg<T>`，如 `arg::number::<u8>("quality").range(1..=100)`）
pub fn number<T: NumericArg>(name: impl Into<String>) -> Arg<T> {
    Arg::new(
        name,
        ArgKind::Number {
            min: None,
            max: None,
        },
    )
}

/// 文件/目录路径参数（`Arg<PathBuf>`，可链式 `.must_exist()`）
pub fn path(name: impl Into<String>) -> Arg<PathBuf> {
    Arg::new(name, ArgKind::Path { must_exist: false })
}

/// 固定枚举选项参数（`Arg<String>`）
pub fn choices<I, S>(name: impl Into<String>, values: I) -> Arg<String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let items: Vec<String> = values.into_iter().map(Into::into).collect();
    Arg::new(name, ArgKind::Enum { values: items })
}

fn missing_err(schema: &ArgSchema) -> AppError {
    AppError::InvalidInput(format!("missing required argument `{}`", schema.name))
}

fn type_err(schema: &ArgSchema, expected: &str) -> AppError {
    AppError::InvalidInput(format!("argument `{}` expects {expected}", schema.name))
}

impl<T: ArgValue> ArgValue for Option<T> {
    fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
        match raw {
            None => Ok(None),
            Some(v) => T::extract(Some(v), schema).map(Some),
        }
    }
}

impl ArgValue for String {
    fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
        let v = raw.ok_or_else(|| missing_err(schema))?;
        v.as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| type_err(schema, "string"))
    }
}

impl ArgValue for bool {
    fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
        match raw {
            None => Ok(false),
            Some(v) => v.as_bool().ok_or_else(|| type_err(schema, "boolean")),
        }
    }
}

impl ArgValue for PathBuf {
    fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
        let s = String::extract(raw, schema)?;
        Ok(PathBuf::from(s))
    }
}

impl ArgValue for f64 {
    fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
        let v = raw.ok_or_else(|| missing_err(schema))?;
        v.as_f64().ok_or_else(|| type_err(schema, "number"))
    }
}

impl NumericArg for f64 {
    fn to_f64(self) -> f64 {
        self
    }
}

fn extract_i64(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_i64() {
        return Some(n);
    }
    let f = v.as_f64()?;
    if f.is_finite() && f.fract() == 0.0 && f >= (i64::MIN as f64) && f <= (i64::MAX as f64) {
        Some(f as i64)
    } else {
        None
    }
}

fn extract_u64(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    let f = v.as_f64()?;
    if f.is_finite() && f.fract() == 0.0 && f >= 0.0 && f <= (u64::MAX as f64) {
        Some(f as u64)
    } else {
        None
    }
}

macro_rules! impl_signed_arg {
    ($($ty:ty),*) => {$(
        impl ArgValue for $ty {
            fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
                let v = raw.ok_or_else(|| missing_err(schema))?;
                let n = extract_i64(v).ok_or_else(|| type_err(schema, stringify!($ty)))?;
                <$ty>::try_from(n).map_err(|_| type_err(schema, stringify!($ty)))
            }
        }
        impl NumericArg for $ty {
            fn to_f64(self) -> f64 {
                self as f64
            }
        }
    )*};
}

macro_rules! impl_unsigned_arg {
    ($($ty:ty),*) => {$(
        impl ArgValue for $ty {
            fn extract(raw: Option<&Value>, schema: &ArgSchema) -> Result<Self, AppError> {
                let v = raw.ok_or_else(|| missing_err(schema))?;
                let n = extract_u64(v).ok_or_else(|| type_err(schema, stringify!($ty)))?;
                <$ty>::try_from(n).map_err(|_| type_err(schema, stringify!($ty)))
            }
        }
        impl NumericArg for $ty {
            fn to_f64(self) -> f64 {
                self as f64
            }
        }
    )*};
}

impl_signed_arg!(i32, i64);
impl_unsigned_arg!(u8, u16, u32, u64, usize);
