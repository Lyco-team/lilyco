# Lilyco API design RFC — 15 种候选与原始路线

状态：Draft / 未选型 / 非已发布 API。目标不是同时支持 15 套 DSL，而是挑选一个自然、低认知负担、类型安全的主入口，其他机制只在真实需求下作为底层或可选扩展。

## 0. 原始路线（保留）

现有主线 `#[derive(App)]` → `CommandSchema` → `Registry` → 四端 + `core::executor`。以下是当前 App derive 的真实调用形态（依赖 lilyco 与 serde_json），不是新增接口：

```rust
use lilyco::prelude::*;

#[derive(App)]
#[app(run = "run_hello")]
struct Hello {
    name: String,
}

fn run_hello(app: &Hello, _: &Context) -> Result<serde_json::Value, AppError> {
    Ok(serde_json::Value::String(format!("Hello, {}", app.name)))
}

fn main() {
    lilyco::run::<Hello>();
}
```

现有多命令入口：`Registry::new()`、`RegisteredCommand::from_app::<Hello>()`、`register`、`lilyco::run_registry("demo", registry)`。更底层可用 `RegisteredCommand::new(name, schema).with_handler(Arc::new(handler))`，handler 当前为 `(&Context, &serde_json::Value) -> Result<serde_json::Value, AppError>`。本机 0.3.4 开发分支另有 `command("hello").required(...).handle(...)` 无宏 Builder，尚未进入本次远端主线，不当成已发布 API。

## 统一比较条件

以下 01–15 **全部是 API 草案**（Rust 风格伪代码，未编译，故 fenced rust 标记 ignore）。同一业务函数：

```rust
fn hello(name: String) -> String {
    format!("Hello, {name}")
}
```

每种候选均必须生成同一稳定命令 ID `hello`、同一必填字符串参数 `name`，并走同一验证、安全和执行路径。CLI `hello --name world`、GUI/TUI、MCP 的结果语义相同。省略的 imports、错误传播及 helper 均属于待实现内容。Rust 普通函数不能反射参数名；零宏模式必须显式提供名称或 Schema Trait。不能靠隐式参数名推导。

## 01. Axum Router（首选原型）

```rust,ignore
Router::new()
    .command("hello", arg::<String>("name"), hello)
    .run()?;
```

优：纯函数、扁平注册、组合自然。缺：元数据显式声明；异构 handler 需类型擦除。定位：默认入口候选。

## 02. 函数注册 / imperative registration

```rust,ignore
let mut app = Lilyco::new();
app.register("hello", arg::<String>("name"), hello)?;
app.run()?;
```

优：直观、无长链、错误位置明确。缺：大型模块组合需约定。定位：兼容现有 Registry 的演进。

## 03. Adapter 函数包装

```rust,ignore
let cmd = command(hello)
    .name("hello")
    .input(arg::<String>("name"));
run(cmd)?;
```

优：直接包装已有函数。缺：额外包装对象，配置顺序易引入 typestate 复杂性。定位：Bridge。

## 04. Extractor 类型提取

```rust,ignore
struct Name(String); // 手动实现 Extract + Schema，固定字段名 name
fn greet(Name(name): Name) -> String {
    hello(name)
}
Router::new().command("hello", greet).run()?;
```

优：状态、Context、授权、参数提取在签名体现。缺：每个字段定义新类型可能很繁琐；需要清晰诊断。定位：复杂 Handler 的辅助原型。

## 05. Pipeline 管道

```rust,ignore
input::<String>("name")
    .map(hello)
    .command("hello")
    .run()?;
```

优：转换任务、工作流自然。缺：业务分支和执行副作用难表达。定位：可选工作流层。

## 06. Builder 建造者

```rust,ignore
Command::new("hello")
    .input::<String>("name")
    .about("Greet a user")
    .handle(hello)
    .run()?;
```

优：复杂约束、默认值、文档、安全元数据可发现。缺：链过长；要保证输入类型与 handler 匹配。定位：高级配置辅助原型。

## 07. Factory 工厂

```rust,ignore
let app = AppFactory::new()
    .with_command("hello", arg::<String>("name"), hello)
    .create()?;
app.run()?;
```

优：运行时配置和后端创建。缺：简单程序多一层抽象。定位：内部初始化，不强制公开 API。

## 08. Trait 协议

```rust,ignore
struct Hello;
impl CommandHandler for Hello {
    type Input = String;
    type Output = String;
    fn execute(&self, name: String) -> String {
        hello(name)
    }
}
Router::new().command("hello", arg::<String>("name"), Hello).run()?;
```

优：明确扩展契约。缺：简单函数样板多。定位：底层扩展协议。

## 09. Object composition 对象组合

```rust,ignore
struct Greeter;
impl Greeter {
    fn greet(&self, name: String) -> String {
        hello(name)
    }
}
let greeter = Greeter;
Router::new()
    .command("hello", arg::<String>("name"), move |name| greeter.greet(name))
    .run()?;
```

优：有状态服务容易封装。缺：所有权、并发与生命周期需要明确。定位：业务组织方式而非独立运行时。

## 10. Struct declarative 数据声明

```rust,ignore
run(CommandSpec {
    name: "hello",
    input: arg::<String>("name"),
    handler: hello,
})?;
```

优：显式、易调试。缺：复杂初始化、异构集合需要擦除类型。定位：静态配置。

## 11. Derive 宏（原路线的演进）

```rust,ignore
#[derive(App)]
#[app(run = "greet")]
struct Hello { name: String }
fn greet(input: Hello) -> String {
    hello(input.name)
}
Router::new().mount::<Hello>().run()?;
```

优：字段名、类型、注释自动生成契约。缺：依赖过程宏；此处类型化签名并非旧 App 签名。定位：可选兼容演进。

## 12. Attribute 宏

```rust,ignore
#[lilyco::command]
fn greet(name: String) -> String {
    hello(name)
}
Router::new().mount_as("hello", greet).run()?;
```

优：最少声明重复。缺：过程宏生成注册对象；需诊断与兼容测试。定位：可选语法糖，非零宏。

## 13. Schema First 契约优先

```rust,ignore
let schema = Schema::new("hello").field::<String>("name");
Router::new().bind(schema, hello).run()?;
```

优：跨语言、协议生成、外部软件适配自然。缺：契约与 handler 必须在编译期或注册期对齐。定位：Bridge 重点候选。

## 14. Service（Tower 思想）

```rust,ignore
let service = service_fn(hello);
Router::new()
    .service("hello", arg::<String>("name"), service)
    .layer(Tracing::new())
    .run()?;
```

优：可组合中间件、监控、限流。缺：异步、取消和泛型复杂；不能绕过 core 安全。定位：运行时协议候选，非简单应用必需。

## 15. Plugin 插件

```rust,ignore
struct HelloPlugin;
impl Plugin for HelloPlugin {
    fn configure(&self, app: &mut App) -> Result<()> {
        app.register("hello", arg::<String>("name"), hello)?;
        Ok(())
    }
}
Lilyco::new().plugin(HelloPlugin).run()?;
```

优：第三方扩展和软件接入。缺：依赖版本和生命周期需要治理。定位：生态扩展，先静态插件，暂不承诺动态 Rust ABI。

## 比较矩阵（定性预判，不是实测）

| 编号 | 零宏调用 | 主要价值 | 主要风险 |
|---|---|---|---|
| 01 | 是 | 主入口 | 泛型推导 |
| 02 | 是 | 简单注册 | 组合约定 |
| 03 | 是 | 旧函数适配 | 包装层 |
| 04 | 是 | 类型注入 | 新类型样板 |
| 05 | 是 | 工作流 | 副作用 |
| 06 | 是 | 参数约束 | 长链 |
| 07 | 是 | 初始化 | 过度抽象 |
| 08 | 是 | 扩展协议 | Trait 样板 |
| 09 | 是 | 状态封装 | 生命周期 |
| 10 | 是 | 显式配置 | 异构结构 |
| 11 | 否 | 自动 Schema | 宏诊断 |
| 12 | 否 | 简洁入口 | 宏行为 |
| 13 | 是 | 跨语言契约 | 一致性 |
| 14 | 是 | 中间件 | 运行时复杂度 |
| 15 | 是 | 生态接入 | 插件治理 |

零宏指使用者不写宏；是否能完全移除宏依赖需要另行设计 feature 及兼容性测试。

## 压力测试：真实软件而不是 Hello World

优先比较 01/04/06，另对 13/14/15 验证接入与扩展。Axum 风格优先原型，但最终由维护者选型，不强制所有方案平级公开。

```rust,ignore
fn compress(image: PathBuf, quality: u8) -> Result<PathBuf, AppError> {
    // existing business function
    todo!()
}

Router::new()
    .command("image.compress", (
        file("image").must_exist(),
        integer::<u8>("quality").range(1..=100).default(80),
    ), compress)
    .merge(files::router())
    .with_locales(Locales::load("locales")?)
    .run()?;
```

国际化自动 UI：`locales/en.toml` 与 `locales/zh-CN.toml` 可用相同键 `image.compress.title`、`image.compress.args.quality`。语言资源与 handler 分离。默认界面自动生成，不强制 `column([...])` 或 Compose 风格组件树；自定义界面保留单独入口。

Bridge 压力测试：通过已有授权接口接入软件，读取可公开状态、执行动作、返回结构化结果；测试长任务取消、授权拒绝、网络错误、日志、会话隔离。游戏状态与动作同样经权限策略；禁止读取非授权信息或违反游戏规则。

验收顺序：01/04/06 各自最小编译原型 → 同一输入输出与负面类型测试 → 四端契约快照 → 中英文与回退测试 → 框架/旧工具/单机游戏接入对比 → 维护者选择唯一主 API → 迁移文档与兼容性测试。候选阶段不发布 API，不增加不必要 crate，不重写 Executor，不改变现有宏行为。

相关：[项目愿景与路线](VISION.md) · [现有架构](ARCHITECTURE.md)。
