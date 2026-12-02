use std::collections::HashMap;

use lilyco_core::registry::Registry;
use serde_json::{json, Map, Value};

/// 从 `Registry` 自动生成标准 OpenAPI 3.1.0 文档（每条可见命令独立 `POST /api/v1/{cmd}`）
pub fn build_openapi(
    service_name: &str,
    version: &str,
    registry: &Registry,
    output_schemas: &HashMap<String, Value>,
) -> Value {
    let mut paths = Map::new();

    paths.insert(
        "/health".into(),
        json!({
            "get": {
                "operationId": "health",
                "summary": "Health check",
                "responses": {
                    "200": { "description": "Service is healthy" }
                }
            }
        }),
    );

    paths.insert(
        "/api/v1/commands".into(),
        json!({
            "get": {
                "operationId": "list_commands",
                "summary": "List visible commands and schemas",
                "responses": {
                    "200": { "description": "Command catalog" }
                }
            }
        }),
    );

    for cmd in registry.visible() {
        let name = &cmd.schema.name;
        let path_key = format!("/api/v1/{name}");
        let ok_schema = match output_schemas.get(name) {
            Some(data_schema) => json!({
                "type": "object",
                "required": ["ok", "command", "data", "telemetry", "elapsed_ms"],
                "properties": {
                    "ok": { "type": "boolean" },
                    "command": { "type": "string" },
                    "data": data_schema,
                    "telemetry": { "type": "array", "items": { "type": "object" } },
                    "elapsed_ms": { "type": "integer" }
                }
            }),
            None => json!({ "$ref": "#/components/schemas/ApiOk" }),
        };
        paths.insert(
            path_key,
            json!({
                "post": {
                    "operationId": name,
                    "summary": cmd.schema.about,
                    "x-lilyco-safety": format!("{:?}", cmd.schema.safety),
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": cmd.schema.to_json_schema()
                            }
                        }
                    },
                    "responses": {
                        "200": {
                            "description": "Command succeeded",
                            "content": {
                                "application/json": {
                                    "schema": ok_schema
                                }
                            }
                        },
                        "400": {
                            "description": "Validation failed",
                            "content": {
                                "application/json": {
                                    "schema": { "$ref": "#/components/schemas/ApiError" }
                                }
                            }
                        }
                    }
                }
            }),
        );
        paths.insert(
            format!("/api/v1/{name}/stream"),
            json!({
                "post": {
                    "operationId": format!("{name}_stream"),
                    "summary": format!("{} (SSE stream)", cmd.schema.about),
                    "x-lilyco-safety": format!("{:?}", cmd.schema.safety),
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": cmd.schema.to_json_schema()
                            }
                        }
                    },
                    "responses": {
                        "200": {
                            "description": "Server-Sent Events stream (started/tick/log/telemetry/done/error)",
                            "content": {
                                "text/event-stream": {
                                    "schema": { "type": "string" }
                                }
                            }
                        }
                    }
                }
            }),
        );
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": format!("{service_name} OpenAPI"),
            "version": version,
            "description": "Auto-generated headless REST + SSE API from Lilyco Registry (zero UI, frontend-framework agnostic)."
        },
        "paths": paths,
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer"
                }
            },
            "schemas": {
                "ApiOk": {
                    "type": "object",
                    "required": ["ok", "command", "data", "telemetry", "elapsed_ms"],
                    "properties": {
                        "ok": { "type": "boolean" },
                        "command": { "type": "string" },
                        "data": {},
                        "telemetry": { "type": "array", "items": { "type": "object" } },
                        "elapsed_ms": { "type": "integer" }
                    }
                },
                "ApiError": {
                    "type": "object",
                    "required": ["ok", "code", "message", "hint"],
                    "properties": {
                        "ok": { "type": "boolean" },
                        "code": { "type": "string" },
                        "message": { "type": "string" },
                        "hint": { "type": "string" }
                    }
                }
            }
        }
    })
}

/// 生成极简 `/llms.txt` 供 AI Agent 发现
pub fn build_llms_txt(service_name: &str, registry: &Registry) -> String {
    let mut lines = vec![
        format!("# {service_name} — Lilyco Headless OpenAPI Server"),
        String::new(),
        "> Discovery: GET /openapi.json | GET /api/v1/commands | GET /.well-known/agent.json"
            .into(),
        "> Execution: POST /api/v1/{command} with JSON body matching its schema".into(),
        String::new(),
        "## Visible Commands".into(),
    ];
    for cmd in registry.visible() {
        lines.push(format!(
            "- `POST /api/v1/{}` ({:?}): {}",
            cmd.schema.name, cmd.schema.safety, cmd.schema.about
        ));
    }
    lines.join("\n")
}

/// 生成 `/.well-known/agent.json` Agent Card
pub fn build_agent_card(service_name: &str, version: &str, registry: &Registry) -> Value {
    let skills: Vec<Value> = registry
        .visible()
        .map(|cmd| {
            json!({
                "id": cmd.schema.name,
                "name": cmd.schema.name,
                "description": cmd.schema.about,
                "endpoint": format!("/api/v1/{}", cmd.schema.name),
                "inputSchema": cmd.schema.to_json_schema(),
            })
        })
        .collect();

    json!({
        "name": service_name,
        "version": version,
        "mode": "headless-openapi",
        "endpoints": {
            "health": "/health",
            "openapi": "/openapi.json",
            "commands": "/api/v1/commands",
            "llms_txt": "/llms.txt"
        },
        "skills": skills
    })
}
