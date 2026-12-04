# HTTP API 与错误

## 基础端点

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/healthz` | 进程存活 |
| GET | `/readyz` | 进程 + 存储就绪 |
| GET | `/openapi.json` | OpenAPI 3.1 文档 |
| GET | `/docs` | 交互式 API 文档，默认 Swagger UI，可通过 [Rapid.toml](rapid-toml.md#http) 选择 Scalar |

`healthz` 不查数据库；`readyz` 会访问存储。编排系统应分别使用这两个探针。

## 资源端点

对集合 `{collection}`：

| 方法 | 路径 | 语义 |
|---|---|---|
| GET | `/api/{collection}` | 列表，游标分页 |
| POST | `/api/{collection}` | 新建 |
| GET | `/api/{collection}/{id}` | 读取单条 |
| PUT | `/api/{collection}/{id}` | 完整替换 |
| DELETE | `/api/{collection}/{id}` | 删除 |

`PUT` 不是部分更新：缺失字段按请求 schema 报错。需要部分更新时，读取后修改再整体 `PUT`。

## 分页

```json
{"items":[{"id":1}],"next":2}
```

下一页：

```text
GET /api/{collection}?after=2
```

- `after` 是上一页返回的 `next`；
- `next` 为 `null` 表示结束；
- 游标是非负 32 位整数，非法值返回 400。

## 请求

- 写请求必须 `Content-Type: application/json`；
- JSON 必须匹配 `openapi.json` 中的 schema；
- 未声明字段会被拒绝（`deny_unknown_fields` 语义），不会静默忽略；
- 请求体大小受 `[http].max_body_bytes` 限制。

## 错误响应

所有错误返回 JSON，字段在顶层：

```json
{"code":"invalid_field","message":"title is required","field":"title"}
```

| 字段 | 说明 |
|---|---|
| `code` | 稳定机器码 |
| `message` | 英文可读原因 |
| `field` | 出错字段；非字段错误为 `null` |

### 错误码

| HTTP | `code` | 场景 |
|---|---|---|
| 400 | `invalid_id` | 记录 ID 非正整数 |
| 400 | `invalid_query` | 游标或查询参数非法 |
| 400 | `invalid_path` | 路径参数与 schema 不符 |
| 405 | `method_not_allowed` | 方法不在该路径允许列表 |
| 404 | `not_found` | 路径或记录不存在 |
| 413 | `body_too_large` | 超过 `max_body_bytes` |
| 415 | `json_required` | 缺少 JSON Content-Type |
| 422 | `invalid_field` | 业务校验失败（带 `field`） |
| 500 | `storage_failure` | 存储操作失败，看服务端日志 |
| 503 | `storage_busy` | 数据库锁/忙，可重试 |

客户端应按 `code` 分支，而不是匹配 `message` 文本；`message` 可能随版本调整。

## 自定义端点

在 `server/src/app.rs` 注册：

| 方法 | 输入 | 输出 |
|---|---|---|
| `get(path, handler)` | 无 | `T` |
| `get_query(path, handler)` | 查询结构体 | `T` |
| `get_path(path, handler)` | 路径结构体 | `T` |
| `post_json(path, handler)` | JSON 结构体 | `T` |

处理函数返回 `Result<T, ApiError>`。带输入的端点要求输入实现 `Deserialize` 和 `JsonSchema`，输出实现 `Serialize` 和 `JsonSchema`。

## 接入 Lilyco 的网页与 MCP

项目启用 `lilyco` 的 `rapid` feature 即可组合 Rapid。使用 `--gui` 时同时启用 `web`。
`RapidApp::get`、`get_query`、`get_path` 和 `post_json` 接受一个 `Operation`，以操作 ID 和描述声明要公开的能力。
这些方法只注册一次处理函数。HTTP、Lilyco CLI、网页和 MCP 都会调用同一个 Rapid 路由。由 `api_mut()` 注册的普通路由和资源仍可通过 HTTP 使用。

在仓库根目录体验同一个 `greet` 操作。

```sh
cargo run -p lilyco --features rapid,web --example rapid_bridge -- --gui
cargo run -p lilyco --features rapid,web --example rapid_bridge -- --mcp
cargo run -p lilyco --features rapid,web --example rapid_bridge -- greet --input '{"name":"Lilyco"}'
cargo run -p lilyco --features rapid,web --example rapid_bridge -- --http
```

MCP 的结构化调用参数形如 `{"input":{"name":"Lilyco"}}`。CLI 和网页表单的 `input` 字段接收同一数据的 JSON 文本。Rapid HTTP 服务在 `/llms.txt` 和 `/.well-known/agent.json` 列出公开操作与对应的 HTTP 路由。

网页和终端使用 JSON 文本输入。MCP 的 `tools/list` 提供从 Rust 输入类型生成的 Schema，调用时传结构化参数，例如 `{"input":{"name":"Lilyco"}}`。`--gui` 和示例的 `--http` 都提供 `/llms.txt` 和 `/.well-known/agent.json`。直接 HTTP 调用的字段和路由可查 Rapid 的 `/openapi.json`。

接入时，先在多线程 Tokio 运行时中调用 `RapidApp::connect`，并在应用运行期间保留该运行时。`ConnectedRapid::router` 提供可独立部署的 HTTP 路由，`register_commands` 将选中的操作接入 Lilyco 注册表。若需权限中间件，先用 `map_router` 装配，再获取 HTTP 路由和注册命令。进程内调用默认不附带凭证，应用可通过 `with_credentials` 显式提供可信凭证。

`post_json` 注册的操作默认为 `Confirm`。在默认 MCP 策略下，工具可以被发现，执行会被拒绝。需要让 AI 写入时，应用应在注册前配置明确的 `SafetyPolicy`，用 `lilyco::serve_mcp(registry)` 启动已配置的注册表，并由 Rapid 路由继续检查业务权限。

[完整示例](../../../crates/lilyco/examples/rapid_bridge.rs)

## 内容协商

当前只输出 JSON。需要文件下载或流式响应时，在 `server/` 增加自定义 route，不要塞进资源 CRUD。

## 版本与兼容

`/openapi.json` 是客户端契约。删除或改字段属于破坏性变更；新增可选字段应保持旧客户端可用。生成项目升级时，用新旧两版 `/openapi.json` 做 diff。
