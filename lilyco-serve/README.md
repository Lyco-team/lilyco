# `lilyco-serve` — 无头 OpenAPI 3.1 + REST API 后端

> **核心理念**：后端零 UI、前后端契约硬隔离。任何 Lilyco `Registry` 一行开启 `--serve`（或 `LILYCO_UI=serve`），即可向 React / `shadcn/ui` / Vue / Tauri / Android 等任意前端框架提供标准 OpenAPI 3.1 契约与同步 REST JSON 接口。

## 自动暴露的端点

| 端点 | 方法 | 说明 |
| :--- | :---: | :--- |
| `/health` | `GET` | 健康检查 |
| `/openapi.json` | `GET` | 命令参数、托管任务、文件和进度事件的 OpenAPI 3.1 定义 |
| `/api/v1/commands` | `GET` | 可见命令与 JSON Schema 列表 |
| `/api/v1/{cmd}` | `POST` | 参数校验（`CommandSchema::validate_args`）+ 执行（`core::executor`），直接返回 `{ ok, command, data, telemetry, elapsed_ms }` |
| `/api/v1/{cmd}/stream` | `POST` | 直接执行并推送 SSE，连接断开时请求取消 |
| `/llms.txt` | `GET` | AI Agent 极简发现文档 |
| `/.well-known/agent.json` | `GET` | Agent Card 能力清单 |

## 前端零手写接口层

```bash
# 1. 启动任意启用 `features = ["serve"]` 的 Lilyco 应用
LILYCO_PORT=4810 my-tool --serve

# 2. 前端一行命令生成强类型 TS 定义
npx openapi-typescript http://127.0.0.1:4810/openapi.json -o src/api.d.ts
```

## OpenUI

`--serve` 和 `--gui` 共用 `Component::OpenUi`。SSE 的 `view` 事件包含 `id` 和 `component`，同步 JSON 在可选的 `views` 对象里返回每个槽位的最后一个 OpenUI 视图。OpenUI 组件有 `kind: "open_ui"`、`source` 和 `streaming`。命令校验、授权和执行走原有路径。

```sh
LILYCO_PORT=4810 cargo run -p lilyco --features web,serve --example openui -- --serve
curl -H 'Content-Type: application/json' -d '{"name":"Lilyco"}'   http://127.0.0.1:4810/api/v1/report
```

## 托管文件与后台任务

| 方法 | 路径 | 用法 |
| --- | --- | --- |
| POST | `/api/v1/managed/files?name=input.png` | 上传原始文件字节，返回 `201` 和文件 ID |
| DELETE | `/api/v1/managed/files/{id}` | 删除已上传文件，已提交任务使用自己的副本 |
| POST | `/api/v1/managed/jobs` | 提交命令和文件绑定，返回 `202`、任务快照与 `Location` |
| GET | `/api/v1/managed/jobs/{id}` | 查询状态、最新进度、结果、错误与产物 |
| GET | `/api/v1/managed/jobs/{id}/events` | 订阅 SSE。带 `Last-Event-ID` 可从断点重连 |
| POST | `/api/v1/managed/jobs/{id}/cancel` | 请求协作取消。重复调用返回当前状态 |
| GET | `/api/v1/managed/jobs/{id}/artifacts/{argument}` | 流式下载成功任务的指定产物 |
| DELETE | `/api/v1/managed/jobs/{id}` | 清理已结束任务及产物。运行中返回 `409` |

提交时用 `args` 传普通 JSON 参数、用 `inputs` 将路径参数绑定到上传 ID、用 `outputs` 为输出路径指定文件名。命令的文件参数需声明为 `ArgKind::Path`，其中输出使用 `must_exist: false`。托管任务拒绝直接传入服务器路径、未知参数和未经声明的文件绑定。需要前端下载的输出应在 `outputs` 中声明。

```json
{
  "command": "crop",
  "args": {"region": "8,4,20,14", "scale": 1},
  "inputs": {"image": "<上传返回的 ID>"},
  "outputs": {"out": "crop.png"}
}
```

用实际裁剪命令启动服务，再从上表依次调用上传、提交、查询和下载。

```bash
cargo run -p lilyco-vision --bin lvision -- --serve
```

后台任务在关闭页面后继续运行。同一服务进程内重新打开页面可通过任务 ID 查询，并用 `Last-Event-ID` 续接进度。服务保留最近 128 条事件，较早的游标收到当前快照。SSE 的 `progress` 使用 Core 的 `Progress` 类型，`snapshot` 使用 `JobSnapshot`。命令通过 `ctx.is_cancelled()` 响应取消。任务退出后会清理暂存输入，取消或失败的任务不返回产物。

默认保留 64 个任务和上传记录，各并行执行最多 4 个。单次上传、单任务输入合计和输出合计分别限 64 MiB，已结束任务和上传默认保留一小时。宿主可用 `ServeRenderer::with_job_options` 调整这些值。状态与文件是进程内临时资源，服务重启后旧 ID 失效。

原有命令端点继续兼容旧客户端。托管任务始终拒绝未知参数，直接调用可用 `with_strict_args(true)` 启用同样的限制。只面向文件工作流的服务可用 `with_direct_commands(false)` 仅开放托管命令调用。使用 `with_output_schema` 声明命令结果后，前端可从 OpenAPI 的 `x-lilyco-command-results` 或命令目录读取结果结构。

非回环地址上的托管接口要求 Bearer token。可通过 `LILYCO_SERVE_TOKEN` 或 `ServeConfig::with_auth_token` 配置。任务 ID 和文件 ID 都应视为访问凭证。通过浏览器连带授权头订阅 SSE 时，可使用 `fetch` 读取事件流。
