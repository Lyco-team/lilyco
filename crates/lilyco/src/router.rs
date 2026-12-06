//! 无自研宏、100% 编译器推导、支持大型项目模块化的命令路由（`Router`）。
//!
//! 设计目标：
//! 1. **零 `#[app]` / 零 `#[arg]` 过程宏**：业务代码只写普通 Rust 函数与标准
//!    `#[derive(serde::Deserialize, schemars::JsonSchema)]` 结构体，IDE 补全、跳转、重构 100% 可用。
//! 2. **固定具体 `Fn` 签名（不做多维 Trait 重载）**：`action` / `command` / `command_ctx`
//!    各自固定签名，编译器直接精确报错到行，彻底消除 Axum 式 `Handler<_, _>` 天书报错。
//! 3. **大型项目友好**：通过 [`Router::merge`] 与 [`Router::nest`] 按业务域拆分子模块，
//!    入参结构体天然支持嵌套子结构（如 `VideoOpts` / `AudioOpts`），不再受位置参数上限限制。

use std::sync::Arc;

use lilyco_core::registry::{Handler, RegisteredCommand, Registry, RegistryError};
use lilyco_core::{AppError, ArgKind, ArgSchema, CommandSchema, Context, SafetyPolicy, SafetyTier};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

/// 命令入参契约：任意实现 `DeserializeOwned + JsonSchema + 'static` 的类型自动满足。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不能作为 Lilyco 命令入参",
    label = "缺少 Deserialize 或 JsonSchema 实现",
    note = "请为 `{Self}` 添加 `#[derive(serde::Deserialize, schemars::JsonSchema)]`"
)]
pub trait CommandInput: DeserializeOwned + JsonSchema + 'static {}

impl<T: DeserializeOwned + JsonSchema + 'static> CommandInput for T {}

/// 命令返回值契约：任意实现 `Serialize + 'static` 的类型自动满足。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不能作为 Lilyco 命令返回值",
    label = "缺少 Serialize 实现",
    note = "请为 `{Self}` 添加 `#[derive(serde::Serialize)]`，或返回 String / serde_json::Value / ()"
)]
pub trait CommandOutput: Serialize + 'static {}

impl<T: Serialize + 'static> CommandOutput for T {}

struct PendingCommand {
    name: String,
    schema: CommandSchema,
    handler: Handler,
}

/// 面向大型项目的无宏命令路由器。
///
/// ```no_run
/// use lilyco::prelude::*;
/// use schemars::JsonSchema;
/// use serde::Deserialize;
///
/// #[derive(Deserialize, JsonSchema)]
/// struct Greet {
///     /// 问候对象
///     name: String,
///     /// 重复次数
///     repeat: Option<u8>,
/// }
///
/// fn greet(req: Greet) -> Result<String, AppError> {
///     Ok(format!("Hello, {}!", req.name).repeat(req.repeat.unwrap_or(1) as usize))
/// }
///
/// Router::named("demo")
///     .action("ping", "健康检查", || Ok("pong"))
///     .command("greet", "打个招呼", greet)
///     .run();
/// ```
#[must_use]
pub struct Router {
    app_name: String,
    commands: Vec<PendingCommand>,
    default_command: Option<String>,
    policy: Option<Arc<dyn SafetyPolicy>>,
}

impl Default for Router {
    fn default() -> Self {
        Self::new()
    }
}

impl Router {
    /// 创建一个匿名子路由（适合在业务子模块中构造，再用 [`Router::merge`] / [`Router::nest`] 挂载）。
    pub fn new() -> Self {
        Self {
            app_name: String::from("lilyco-app"),
            commands: Vec::new(),
            default_command: None,
            policy: None,
        }
    }

    /// 创建一个具名应用路由（应用名用于 CLI / TUI / Web / MCP 标识）。
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            app_name: name.into(),
            ..Self::new()
        }
    }

    /// 注册 0 参数命令（纯函数/闭包，返回值自动序列化为 JSON）。
    pub fn action<O, F>(mut self, name: impl Into<String>, about: impl Into<String>, f: F) -> Self
    where
        O: CommandOutput,
        F: Fn() -> Result<O, AppError> + Send + Sync + 'static,
    {
        let name = name.into();
        let schema = CommandSchema {
            name: name.clone(),
            about: about.into(),
            args: Vec::new(),
            subcommands: Vec::new(),
            safety: SafetyTier::default(),
        };
        let handler: Handler = Arc::new(move |_ctx, _args| {
            let out = f()?;
            Ok(serde_json::to_value(out)?)
        });
        self.commands.push(PendingCommand {
            name,
            schema,
            handler,
        });
        self
    }

    /// 注册带 [`Context`] 的 0 参数命令（可上报进度、日志或 `ctx.open_ui(...)`）。
    pub fn action_ctx<O, F>(
        mut self,
        name: impl Into<String>,
        about: impl Into<String>,
        f: F,
    ) -> Self
    where
        O: CommandOutput,
        F: Fn(&Context) -> Result<O, AppError> + Send + Sync + 'static,
    {
        let name = name.into();
        let schema = CommandSchema {
            name: name.clone(),
            about: about.into(),
            args: Vec::new(),
            subcommands: Vec::new(),
            safety: SafetyTier::default(),
        };
        let handler: Handler = Arc::new(move |ctx, _args| {
            let out = f(ctx)?;
            Ok(serde_json::to_value(out)?)
        });
        self.commands.push(PendingCommand {
            name,
            schema,
            handler,
        });
        self
    }

    /// 注册强类型入参命令：编译器直接从 `f` 的签名推导 `I` 与 `O`，零宏属性。
    pub fn command<I, O, F>(
        mut self,
        name: impl Into<String>,
        about: impl Into<String>,
        f: F,
    ) -> Self
    where
        I: CommandInput,
        O: CommandOutput,
        F: Fn(I) -> Result<O, AppError> + Send + Sync + 'static,
    {
        let name = name.into();
        let (args, object_fields) = args_from_schema::<I>();
        let schema = CommandSchema {
            name: name.clone(),
            about: about.into(),
            args,
            subcommands: Vec::new(),
            safety: SafetyTier::default(),
        };
        let handler: Handler = Arc::new(move |_ctx, raw| {
            let input: I = decode_input(raw, &object_fields)?;
            let out = f(input)?;
            Ok(serde_json::to_value(out)?)
        });
        self.commands.push(PendingCommand {
            name,
            schema,
            handler,
        });
        self
    }

    /// 注册强类型入参 + [`Context`] 命令（适合需要进度条、取消检查或 OpenUI 流式视图的长任务）。
    pub fn command_ctx<I, O, F>(
        mut self,
        name: impl Into<String>,
        about: impl Into<String>,
        f: F,
    ) -> Self
    where
        I: CommandInput,
        O: CommandOutput,
        F: Fn(I, &Context) -> Result<O, AppError> + Send + Sync + 'static,
    {
        let name = name.into();
        let (args, object_fields) = args_from_schema::<I>();
        let schema = CommandSchema {
            name: name.clone(),
            about: about.into(),
            args,
            subcommands: Vec::new(),
            safety: SafetyTier::default(),
        };
        let handler: Handler = Arc::new(move |ctx, raw| {
            let input: I = decode_input(raw, &object_fields)?;
            let out = f(input, ctx)?;
            Ok(serde_json::to_value(out)?)
        });
        self.commands.push(PendingCommand {
            name,
            schema,
            handler,
        });
        self
    }

    /// 为已注册命令设置安全分级（T0–T3）。
    pub fn safety(mut self, name: &str, tier: SafetyTier) -> Self {
        if let Some(cmd) = self.commands.iter_mut().find(|c| c.name == name) {
            cmd.schema.safety = tier;
        }
        self
    }

    /// 设置无参数启动时的默认命令。
    pub fn default_command(mut self, name: impl Into<String>) -> Self {
        self.default_command = Some(name.into());
        self
    }

    /// 注入安全策略（在构建 [`Registry`] 注册命令前生效）。
    pub fn with_policy(mut self, policy: Arc<dyn SafetyPolicy>) -> Self {
        self.policy = Some(policy);
        self
    }

    /// 扁平合并一个子路由的所有命令（大型项目按模块拆分）。
    pub fn merge(mut self, other: Router) -> Self {
        self.commands.extend(other.commands);
        self
    }

    /// 带命名空间前缀挂载子路由（例如 `.nest("apk", apk::router())` → `apk.build`、`apk.sign`）。
    pub fn nest(mut self, prefix: &str, other: Router) -> Self {
        let prefix = prefix.trim_end_matches('.');
        for mut cmd in other.commands {
            let full = if prefix.is_empty() {
                cmd.name
            } else {
                format!("{prefix}.{}", cmd.name)
            };
            cmd.name = full.clone();
            cmd.schema.name = full;
            self.commands.push(cmd);
        }
        self
    }

    /// 转为标准 [`Registry`]（可直接接入 CLI / TUI / GUI / MCP / Rapid）。
    pub fn try_into_registry(self) -> Result<Registry, RegistryError> {
        let mut reg = Registry::new();
        if let Some(policy) = self.policy {
            reg = reg.with_policy(policy);
        }
        if let Some(default_cmd) = self.default_command {
            reg = reg.with_default_command(default_cmd);
        }
        for cmd in self.commands {
            reg.register(RegisteredCommand::new(cmd.name, cmd.schema).with_handler(cmd.handler))?;
        }
        Ok(reg)
    }

    /// 启动应用（自动按环境分派 CLI / TUI / Web / MCP）。
    pub fn run(self) {
        let app_name = self.app_name.clone();
        let reg = self
            .try_into_registry()
            .unwrap_or_else(|e| panic!("构建 Lilyco Router `{app_name}` 失败: {e}"));
        crate::run_registry(&app_name, reg);
    }
}

/// 将 CLI/HTTP/MCP 传入的 JSON 对象解码为强类型入参 `I`；
/// 对嵌套对象字段（CLI 上常以 JSON 字符串传入）自动尝试二次解析。
fn decode_input<I: DeserializeOwned>(raw: &Value, object_fields: &[String]) -> Result<I, AppError> {
    if object_fields.is_empty() {
        return serde_json::from_value(raw.clone())
            .map_err(|e| AppError::InvalidArg(format!("参数解析失败: {e}")));
    }
    let mut normalized = raw.clone();
    if let Some(map) = normalized.as_object_mut() {
        for field in object_fields {
            if let Some(Value::String(s)) = map.get(field) {
                if let Ok(parsed) = serde_json::from_str::<Value>(s) {
                    map.insert(field.clone(), parsed);
                }
            }
        }
    }
    serde_json::from_value(normalized)
        .map_err(|e| AppError::InvalidArg(format!("参数解析失败: {e}")))
}

/// 从 `schemars::schema_for!(I)` 提取 `CommandSchema.args` 以及需要支持 JSON 字符串透传的嵌套对象字段名。
fn args_from_schema<I: JsonSchema>() -> (Vec<ArgSchema>, Vec<String>) {
    let root = serde_json::to_value(schemars::schema_for!(I)).unwrap_or(Value::Null);
    let defs = root
        .get("$defs")
        .or_else(|| root.get("definitions"))
        .and_then(Value::as_object);
    let required: Vec<&str> = root
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(props) = root.get("properties").and_then(Value::as_object) else {
        return (Vec::new(), Vec::new());
    };

    let mut args = Vec::with_capacity(props.len());
    let mut object_fields = Vec::new();
    for (name, prop) in props {
        let resolved = resolve_schema(prop, defs);
        let (kind, is_object) = schema_to_kind(resolved, defs);
        if is_object {
            object_fields.push(name.clone());
        }
        let about = prop
            .get("description")
            .or_else(|| resolved.get("description"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let default = prop.get("default").cloned();
        args.push(ArgSchema {
            name: name.clone(),
            about,
            kind,
            required: required.contains(&name.as_str()) && default.is_none(),
            default,
        });
    }
    (args, object_fields)
}

fn resolve_schema<'a>(schema: &'a Value, defs: Option<&'a Map<String, Value>>) -> &'a Value {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        if let Some(key) = reference
            .strip_prefix("#/$defs/")
            .or_else(|| reference.strip_prefix("#/definitions/"))
        {
            if let Some(target) = defs.and_then(|d| d.get(key)) {
                return target;
            }
        }
    }
    // Option<T> 在 JSON Schema 中常表示为 anyOf: [T, { "type": "null" }]
    if let Some(any_of) = schema.get("anyOf").and_then(Value::as_array) {
        for branch in any_of {
            if branch.get("type").and_then(Value::as_str) != Some("null") {
                return resolve_schema(branch, defs);
            }
        }
    }
    schema
}

fn schema_to_kind(schema: &Value, defs: Option<&Map<String, Value>>) -> (ArgKind, bool) {
    if let Some(variants) = schema.get("enum").and_then(Value::as_array) {
        let values: Vec<String> = variants
            .iter()
            .filter_map(|v| v.as_str().map(ToString::to_string))
            .collect();
        if !values.is_empty() {
            return (ArgKind::Enum { values }, false);
        }
    }
    let ty = match schema.get("type") {
        Some(Value::String(s)) => Some(s.as_str()),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_str).find(|&t| t != "null"),
        _ => None,
    };
    match ty {
        Some("boolean") => (ArgKind::Flag, false),
        Some("integer") | Some("number") => {
            let min = schema.get("minimum").and_then(Value::as_f64);
            let max = schema.get("maximum").and_then(Value::as_f64);
            (ArgKind::Number { min, max }, false)
        }
        Some("array") => {
            let item = schema
                .get("items")
                .map(|i| schema_to_kind(resolve_schema(i, defs), defs).0)
                .unwrap_or(ArgKind::Text);
            (
                ArgKind::List {
                    item: Box::new(item),
                },
                false,
            )
        }
        Some("object") => (ArgKind::Text, true),
        _ => (ArgKind::Text, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilyco_core::executor;
    use serde::Deserialize;
    use serde_json::json;

    #[derive(Deserialize, JsonSchema)]
    struct VideoOpts {
        /// 编码器
        codec: String,
        crf: Option<u8>,
    }

    #[derive(Deserialize, JsonSchema)]
    struct TranscodeReq {
        /// 输入文件路径
        input: String,
        /// 视频编码参数（嵌套子结构）
        video: Option<VideoOpts>,
    }

    fn transcode(req: TranscodeReq) -> Result<Value, AppError> {
        let crf = req.video.as_ref().and_then(|v| v.crf);
        Ok(json!({
            "input": req.input,
            "codec": req.video.map(|v| v.codec).unwrap_or_else(|| "copy".into()),
            "crf": crf,
        }))
    }

    #[test]
    fn router_infers_schema_supports_nesting_and_executes() {
        let media = Router::new()
            .action("version", "查看版本", || Ok("0.1.0"))
            .command("transcode", "转码视频", transcode)
            .safety("transcode", SafetyTier::Confirm);

        let reg = Router::named("lmedia")
            .nest("media", media)
            .with_policy(Arc::new(lilyco_core::Interactive))
            .try_into_registry()
            .expect("register");

        assert!(reg.contains("media.version"));
        let cmd = reg.get("media.transcode").expect("media.transcode");
        assert_eq!(cmd.schema.safety, SafetyTier::Confirm);
        assert!(cmd
            .schema
            .args
            .iter()
            .any(|a| a.name == "input" && a.required));
        assert!(cmd
            .schema
            .args
            .iter()
            .any(|a| a.name == "video" && !a.required));

        // 嵌套对象既支持 JSON 对象（HTTP/MCP），也支持字符串化 JSON（CLI）
        let handler = cmd.handler.clone().unwrap();
        let out = executor::execute(
            handler,
            json!({"input": "a.mp4", "video": r#"{"codec":"h265","crf":23}"#}),
        );
        assert_eq!(
            out.result.unwrap(),
            json!({"input": "a.mp4", "codec": "h265", "crf": 23})
        );
    }

    #[test]
    fn router_command_ctx_emits_open_ui() {
        #[derive(Deserialize, JsonSchema)]
        struct Echo {
            msg: String,
        }
        let reg = Router::named("demo")
            .command_ctx("echo", "回显并输出 OpenUI", |req: Echo, ctx| {
                ctx.open_ui("card", format!("root = Text({:?})", req.msg), false);
                Ok(req.msg)
            })
            .try_into_registry()
            .unwrap();
        let cmd = reg.get("echo").unwrap();
        let out = executor::execute(cmd.handler.clone().unwrap(), json!({"msg": "hi"}));
        assert_eq!(out.result.unwrap(), json!("hi"));
        assert!(out.events.iter().any(|e| matches!(
            e,
            lilyco_core::Progress::View {
                id,
                component: lilyco_core::Component::OpenUi { .. }
            } if id == "card"
        )));
    }
}
