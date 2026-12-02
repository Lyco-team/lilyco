//! Optional, macro-free command declaration using the same core registry.
//!
//! 既保留动态 `handle(|ctx, &Value| ...)` 兼容入口，也提供零宏强类型
//! `.input(arg::text("name")).call(|ctx, name| ...)`（支持 0–4 参数，
//! 与 `lyco_dev` 四原则对齐，全程享受 `rust-analyzer` 原生类型推导与补全）。

use std::marker::PhantomData;
use std::sync::Arc;

use lilyco_core::registry::RegisteredCommand;
use lilyco_core::{AppError, ArgKind, ArgSchema, CommandSchema, Context, SafetyTier};
use serde::Serialize;

use crate::arg::{Arg, ArgValue};

type Marker<T> = PhantomData<fn() -> T>;

/// Start a command declaration without a derive macro.
///
/// ```
/// use lilyco::prelude::*;
/// let mut registry = Registry::new();
/// registry.register(
///     command("hello")
///         .about("Say hello")
///         .input(arg::text("name").about("Name").default_val("world".into()))
///         .call(|_, name| Ok(format!("Hello, {name}")))
/// ).unwrap();
/// assert!(registry.contains("hello"));
/// ```
pub fn command(name: impl Into<String>) -> CommandBuilder {
    let name = name.into();
    CommandBuilder {
        schema: CommandSchema {
            name,
            about: String::new(),
            args: Vec::new(),
            subcommands: Vec::new(),
            safety: SafetyTier::default(),
        },
        ui_messages: None,
    }
}

/// Builds a core command schema and attaches an ordinary Rust function or closure.
/// (Rule of 4: 2 fields)
#[must_use]
pub struct CommandBuilder {
    schema: CommandSchema,
    ui_messages: Option<&'static str>,
}

impl CommandBuilder {
    pub fn about(mut self, about: impl Into<String>) -> Self {
        self.schema.about = about.into();
        self
    }

    /// 绑定外置双语 TOML 词条（如 `.i18n(include_str!("../i18n/greet.toml"))`），
    /// 彻底避免在 Rust 代码中硬编码单一语言文案，Web GUI 自动随系统/切换中英。
    pub fn i18n(mut self, toml: &'static str) -> Self {
        self.ui_messages = Some(toml);
        self
    }

    /// Add an argument with explicit default and validation metadata.
    pub fn arg(mut self, arg: ArgSchema) -> Self {
        self.schema.args.push(arg);
        self
    }

    /// Add a required argument without a default.
    pub fn required(
        self,
        name: impl Into<String>,
        kind: ArgKind,
        about: impl Into<String>,
    ) -> Self {
        self.arg(ArgSchema {
            name: name.into(),
            about: about.into(),
            kind,
            required: true,
            default: None,
        })
    }

    /// Set the core safety tier; registration still applies the existing policy.
    pub fn safety(mut self, tier: SafetyTier) -> Self {
        self.schema.safety = tier;
        self
    }

    /// 添加第 1 个强类型参数，进入零宏强类型 Builder（IDE 全程自动补全参数类型）
    pub fn input<A: ArgValue>(mut self, arg: Arg<A>) -> TypedCommand1<A> {
        self.schema.args.push(arg.into_schema());
        TypedCommand1 {
            schema: self.schema,
            ui_messages: self.ui_messages,
            _ty: PhantomData,
        }
    }

    /// 0 参数强类型 handler（返回值自动序列化为 JSON）
    pub fn call<F, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(&Context) -> Result<R, AppError> + Send + Sync + 'static,
        R: Serialize,
    {
        finish_command(self.schema, self.ui_messages, move |ctx, _| {
            serialize_output(handler(ctx)?)
        })
    }

    /// 0 参数异步强类型 handler（原生 `async fn` / `async move`，告别手写 `block_on`）
    #[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
    pub fn call_async<F, Fut, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<R, AppError>>,
        R: Serialize,
    {
        finish_command(self.schema, self.ui_messages, move |_, _| {
            let out = run_async_future(handler())?;
            serialize_output(out)
        })
    }

    /// Finish the declaration with raw JSON args. Register the result using the normal Registry.
    pub fn handle<F>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(&Context, &serde_json::Value) -> Result<serde_json::Value, AppError>
            + Send
            + Sync
            + 'static,
    {
        finish_command(self.schema, self.ui_messages, handler)
    }
}

/// 1 个强类型参数的无宏命令构造器（Rule of 4: 3 fields）
#[must_use]
pub struct TypedCommand1<A> {
    schema: CommandSchema,
    ui_messages: Option<&'static str>,
    _ty: PhantomData<fn() -> A>,
}

impl<A: ArgValue> TypedCommand1<A> {
    pub fn about(mut self, about: impl Into<String>) -> Self {
        self.schema.about = about.into();
        self
    }

    pub fn i18n(mut self, toml: &'static str) -> Self {
        self.ui_messages = Some(toml);
        self
    }

    pub fn safety(mut self, tier: SafetyTier) -> Self {
        self.schema.safety = tier;
        self
    }

    pub fn input<B: ArgValue>(mut self, arg: Arg<B>) -> TypedCommand2<A, B> {
        self.schema.args.push(arg.into_schema());
        TypedCommand2 {
            schema: self.schema,
            ui_messages: self.ui_messages,
            _ty: PhantomData,
        }
    }

    pub fn call<F, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(&Context, A) -> Result<R, AppError> + Send + Sync + 'static,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        finish_command(self.schema, self.ui_messages, move |ctx, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            serialize_output(handler(ctx, a)?)
        })
    }

    #[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
    pub fn call_async<F, Fut, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(A) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<R, AppError>>,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        finish_command(self.schema, self.ui_messages, move |_, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let out = run_async_future(handler(a))?;
            serialize_output(out)
        })
    }
}

/// 2 个强类型参数的无宏命令构造器（Rule of 4: 3 fields）
#[must_use]
pub struct TypedCommand2<A, B> {
    schema: CommandSchema,
    ui_messages: Option<&'static str>,
    _ty: PhantomData<fn() -> (A, B)>,
}

impl<A: ArgValue, B: ArgValue> TypedCommand2<A, B> {
    pub fn about(mut self, about: impl Into<String>) -> Self {
        self.schema.about = about.into();
        self
    }

    pub fn i18n(mut self, toml: &'static str) -> Self {
        self.ui_messages = Some(toml);
        self
    }

    pub fn safety(mut self, tier: SafetyTier) -> Self {
        self.schema.safety = tier;
        self
    }

    pub fn input<C: ArgValue>(mut self, arg: Arg<C>) -> TypedCommand3<A, B, C> {
        self.schema.args.push(arg.into_schema());
        TypedCommand3 {
            schema: self.schema,
            ui_messages: self.ui_messages,
            _ty: PhantomData,
        }
    }

    pub fn call<F, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(&Context, A, B) -> Result<R, AppError> + Send + Sync + 'static,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        let b_schema = self.schema.args[1].clone();
        finish_command(self.schema, self.ui_messages, move |ctx, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let b = Arg::<B>::extract_from(&b_schema, raw)?;
            serialize_output(handler(ctx, a, b)?)
        })
    }

    #[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
    pub fn call_async<F, Fut, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(A, B) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<R, AppError>>,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        let b_schema = self.schema.args[1].clone();
        finish_command(self.schema, self.ui_messages, move |_, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let b = Arg::<B>::extract_from(&b_schema, raw)?;
            let out = run_async_future(handler(a, b))?;
            serialize_output(out)
        })
    }
}

/// 3 个强类型参数的无宏命令构造器（Rule of 4: 3 fields）
#[must_use]
pub struct TypedCommand3<A, B, C> {
    schema: CommandSchema,
    ui_messages: Option<&'static str>,
    _ty: Marker<(A, B, C)>,
}

impl<A: ArgValue, B: ArgValue, C: ArgValue> TypedCommand3<A, B, C> {
    pub fn about(mut self, about: impl Into<String>) -> Self {
        self.schema.about = about.into();
        self
    }

    pub fn i18n(mut self, toml: &'static str) -> Self {
        self.ui_messages = Some(toml);
        self
    }

    pub fn safety(mut self, tier: SafetyTier) -> Self {
        self.schema.safety = tier;
        self
    }

    pub fn input<D: ArgValue>(mut self, arg: Arg<D>) -> TypedCommand4<A, B, C, D> {
        self.schema.args.push(arg.into_schema());
        TypedCommand4 {
            schema: self.schema,
            ui_messages: self.ui_messages,
            _ty: PhantomData,
        }
    }

    pub fn call<F, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(&Context, A, B, C) -> Result<R, AppError> + Send + Sync + 'static,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        let b_schema = self.schema.args[1].clone();
        let c_schema = self.schema.args[2].clone();
        finish_command(self.schema, self.ui_messages, move |ctx, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let b = Arg::<B>::extract_from(&b_schema, raw)?;
            let c = Arg::<C>::extract_from(&c_schema, raw)?;
            serialize_output(handler(ctx, a, b, c)?)
        })
    }

    #[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
    pub fn call_async<F, Fut, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(A, B, C) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<R, AppError>>,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        let b_schema = self.schema.args[1].clone();
        let c_schema = self.schema.args[2].clone();
        finish_command(self.schema, self.ui_messages, move |_, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let b = Arg::<B>::extract_from(&b_schema, raw)?;
            let c = Arg::<C>::extract_from(&c_schema, raw)?;
            let out = run_async_future(handler(a, b, c))?;
            serialize_output(out)
        })
    }
}

/// 4 个强类型参数的无宏命令构造器（与 `lyco_dev` 四原则上限对齐，Rule of 4: 3 fields）
#[must_use]
pub struct TypedCommand4<A, B, C, D> {
    schema: CommandSchema,
    ui_messages: Option<&'static str>,
    _ty: Marker<(A, B, C, D)>,
}

impl<A: ArgValue, B: ArgValue, C: ArgValue, D: ArgValue> TypedCommand4<A, B, C, D> {
    pub fn about(mut self, about: impl Into<String>) -> Self {
        self.schema.about = about.into();
        self
    }

    pub fn i18n(mut self, toml: &'static str) -> Self {
        self.ui_messages = Some(toml);
        self
    }

    pub fn safety(mut self, tier: SafetyTier) -> Self {
        self.schema.safety = tier;
        self
    }

    pub fn call<F, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(&Context, A, B, C, D) -> Result<R, AppError> + Send + Sync + 'static,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        let b_schema = self.schema.args[1].clone();
        let c_schema = self.schema.args[2].clone();
        let d_schema = self.schema.args[3].clone();
        finish_command(self.schema, self.ui_messages, move |ctx, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let b = Arg::<B>::extract_from(&b_schema, raw)?;
            let c = Arg::<C>::extract_from(&c_schema, raw)?;
            let d = Arg::<D>::extract_from(&d_schema, raw)?;
            serialize_output(handler(ctx, a, b, c, d)?)
        })
    }

    #[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
    pub fn call_async<F, Fut, R>(self, handler: F) -> RegisteredCommand
    where
        F: Fn(A, B, C, D) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<R, AppError>>,
        R: Serialize,
    {
        let a_schema = self.schema.args[0].clone();
        let b_schema = self.schema.args[1].clone();
        let c_schema = self.schema.args[2].clone();
        let d_schema = self.schema.args[3].clone();
        finish_command(self.schema, self.ui_messages, move |_, raw| {
            let a = Arg::<A>::extract_from(&a_schema, raw)?;
            let b = Arg::<B>::extract_from(&b_schema, raw)?;
            let c = Arg::<C>::extract_from(&c_schema, raw)?;
            let d = Arg::<D>::extract_from(&d_schema, raw)?;
            let out = run_async_future(handler(a, b, c, d))?;
            serialize_output(out)
        })
    }
}

#[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
fn run_async_future<T>(
    fut: impl std::future::Future<Output = Result<T, AppError>>,
) -> Result<T, AppError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| AppError::Runtime(format!("init tokio runtime failed: {e}")))?;
    rt.block_on(fut)
}

fn finish_command<F>(
    schema: CommandSchema,
    ui_messages: Option<&'static str>,
    handler: F,
) -> RegisteredCommand
where
    F: Fn(&Context, &serde_json::Value) -> Result<serde_json::Value, AppError>
        + Send
        + Sync
        + 'static,
{
    let mut cmd =
        RegisteredCommand::new(schema.name.clone(), schema).with_handler(Arc::new(handler));
    cmd.ui_messages = ui_messages;
    cmd
}

fn serialize_output<R: Serialize>(val: R) -> Result<serde_json::Value, AppError> {
    serde_json::to_value(val)
        .map_err(|e| AppError::Runtime(format!("serialize output failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arg;
    use lilyco_core::registry::Registry;
    use lilyco_core::{execute, Progress};

    #[test]
    fn uses_core_schema_registry_and_executor() {
        let mut registry = Registry::new();
        registry
            .register(
                command("hello")
                    .about("Say hello")
                    .required("name", ArgKind::Text, "Name")
                    .handle(|_, args| Ok(args["name"].clone()))
                    .alias("hi"),
            )
            .unwrap();
        let cmd = registry.get("hi").unwrap();
        assert_eq!(cmd.schema.name, "hello");
        assert!(cmd.schema.validate_args(&serde_json::json!({})).is_err());
        let args = serde_json::json!({"name": "world"});
        cmd.schema.validate_args(&args).unwrap();
        let outcome = execute(cmd.handler.clone().unwrap(), args);
        assert!(matches!(outcome.last_event(), Some(Progress::Done { .. })));
        assert_eq!(outcome.into_result().unwrap(), "world");
    }

    #[test]
    fn elevated_commands_still_obey_registry_policy() {
        let mut registry = Registry::new();
        registry
            .register(
                command("change")
                    .safety(SafetyTier::Confirm)
                    .handle(|_, _| Ok(serde_json::Value::Null)),
            )
            .unwrap();
        let cmd = registry.get("change").unwrap();
        let outcome = execute(cmd.handler.clone().unwrap(), serde_json::json!({}));
        assert!(matches!(outcome.into_result(), Err(AppError::Safety(_))));
    }

    #[test]
    fn macro_free_typed_inputs_infer_types_and_validate_ranges() {
        fn greet(
            _ctx: &Context,
            name: String,
            repeat: u8,
            tag: Option<String>,
        ) -> Result<String, AppError> {
            let suffix = tag.map(|t| format!(" [{t}]")).unwrap_or_default();
            Ok(format!("Hi {name}{suffix}!").repeat(usize::from(repeat)))
        }

        let mut registry = Registry::new();
        let cmd = command("greet")
            .i18n("[zh-CN]\nabout = \"问候\"\n[en]\nabout = \"Greet\"\n")
            .input(arg::text("name").default_val("world".into()))
            .input(arg::number::<u8>("repeat").range(1..=5).default_val(2))
            .input(arg::text("tag").optional())
            .call(greet);
        assert!(cmd.ui_messages.is_some());
        registry.register(cmd).unwrap();

        let cmd = registry.get("greet").unwrap();
        // Out of range rejected by core CommandSchema::validate_args
        assert!(cmd
            .schema
            .validate_args(&serde_json::json!({ "repeat": 99 }))
            .is_err());

        // Defaults applied cleanly
        let out = execute(cmd.handler.clone().unwrap(), serde_json::json!({}))
            .into_result()
            .unwrap();
        assert_eq!(out, "Hi world!Hi world!");

        // Explicit values + optional tag
        let out2 = execute(
            cmd.handler.clone().unwrap(),
            serde_json::json!({ "name": "lyco", "repeat": 1, "tag": "v2" }),
        )
        .into_result()
        .unwrap();
        assert_eq!(out2, "Hi lyco [v2]!");
    }

    #[cfg(any(feature = "web", feature = "serve", feature = "ultra"))]
    #[test]
    fn macro_free_call_async_works() {
        let cmd = command("echo_async")
            .input(arg::text("msg"))
            .call_async(|msg| async move { Ok(format!("async:{msg}")) });
        let out = execute(
            cmd.handler.clone().unwrap(),
            serde_json::json!({ "msg": "ok" }),
        )
        .into_result()
        .unwrap();
        assert_eq!(out, "async:ok");
    }
}
