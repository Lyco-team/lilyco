# `lilyco-serve` — 无头 OpenAPI 3.1 + REST API 后端

> **核心理念**：后端零 UI、前后端契约硬隔离。任何 Lilyco `Registry` 一行开启 `--serve`（或 `LILYCO_UI=serve`），即可向 React / `shadcn/ui` / Vue / Tauri / Android 等任意前端框架提供标准 OpenAPI 3.1 契约与同步 REST JSON 接口。

## 自动暴露的端点

| 端点 | 方法 | 说明 |
| :--- | :---: | :--- |
| `/health` | `GET` | 健康检查 |
| `/openapi.json` | `GET` | 标准 OpenAPI 3.1.0 规范（每条可见命令独立 `POST /api/v1/{cmd}`） |
| `/api/v1/commands` | `GET` | 可见命令与 JSON Schema 列表 |
| `/api/v1/{cmd}` | `POST` | 参数校验（`CommandSchema::validate_args`）+ 执行（`core::executor`），直接返回 `{ ok, command, data, telemetry, elapsed_ms }` |
| `/llms.txt` | `GET` | AI Agent 极简发现文档 |
| `/.well-known/agent.json` | `GET` | Agent Card 能力清单 |

## 前端零手写接口层

```bash
# 1. 启动任意启用 `features = ["serve"]` 的 Lilyco 应用
LILYCO_PORT=4810 my-tool --serve

# 2. 前端一行命令生成强类型 TS 定义
npx openapi-typescript http://127.0.0.1:4810/openapi.json -o src/api.d.ts
```
