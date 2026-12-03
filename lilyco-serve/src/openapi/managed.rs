use serde_json::{json, Map, Value};

pub(super) fn paths() -> Map<String, Value> {
    let error = json_response("Managed API error", "ApiError");
    let id = path_parameter("id", json!({"type": "string", "format": "uuid"}));
    let argument = path_parameter("argument", json!({"type": "string"}));
    let status = json_response("Current job snapshot", "JobSnapshot");
    let no_content = json!({"description": "Resource deleted"});
    let file_content = json!({
        "application/octet-stream": {"schema": {"type": "string", "format": "binary"}}
    });
    Map::from_iter([
        (
            "/api/v1/managed/files".into(),
            json!({
                "post": {
                    "operationId": "upload_file",
                    "parameters": [{
                        "name": "name", "in": "query", "required": true,
                        "schema": {"type": "string", "minLength": 1, "maxLength": 128}
                    }],
                    "requestBody": {"required": true, "content": file_content},
                    "responses": {"201": json_response("File staged", "FileReceipt"), "default": error}
                }
            }),
        ),
        (
            "/api/v1/managed/files/{id}".into(),
            json!({
                "parameters": [id],
                "delete": {"operationId": "delete_upload", "responses": {"204": no_content, "default": error}}
            }),
        ),
        (
            "/api/v1/managed/jobs".into(),
            json!({
                "post": {
                    "operationId": "submit_job",
                    "requestBody": {"required": true, "content": json_content("JobRequest")},
                    "responses": {"202": {
                        "description": "Job accepted",
                        "content": json_content("JobSnapshot"),
                        "headers": {"Location": {"schema": {"type": "string", "format": "uri-reference"}}}
                    }, "default": error}
                }
            }),
        ),
        (
            "/api/v1/managed/jobs/{id}".into(),
            json!({
                "parameters": [id],
                "get": {"operationId": "get_job", "responses": {"200": status, "default": error}},
                "delete": {"operationId": "delete_job", "responses": {"204": no_content, "default": error}}
            }),
        ),
        (
            "/api/v1/managed/jobs/{id}/cancel".into(),
            json!({
                "parameters": [id],
                "post": {"operationId": "cancel_job", "responses": {"200": status, "default": error}}
            }),
        ),
        (
            "/api/v1/managed/jobs/{id}/events".into(),
            json!({
                "parameters": [id],
                "get": {
                    "operationId": "job_events",
                    "parameters": [{
                        "name": "Last-Event-ID", "in": "header",
                        "schema": {"type": "integer", "minimum": 0}
                    }],
                    "responses": {"200": {
                        "description": "SSE progress and snapshots. A snapshot replaces expired event history.",
                        "content": {"text/event-stream": {
                            "schema": {"type": "string"},
                            "x-event-schemas": {
                                "progress": reference("Progress"),
                                "snapshot": reference("JobSnapshot")
                            }
                        }}
                    }, "default": error}
                }
            }),
        ),
        (
            "/api/v1/managed/jobs/{id}/artifacts/{argument}".into(),
            json!({
                "parameters": [id, argument],
                "get": {
                    "operationId": "download_artifact",
                    "responses": {"200": {
                        "description": "Completed result file",
                        "content": file_content,
                        "headers": {"Content-Disposition": {"schema": {"type": "string"}}}
                    }, "default": error}
                }
            }),
        ),
    ])
}

fn reference(name: &str) -> Value {
    json!({"$ref": format!("#/components/schemas/{name}")})
}

fn json_content(name: &str) -> Value {
    json!({"application/json": {"schema": reference(name)}})
}

fn json_response(description: &str, name: &str) -> Value {
    json!({"description": description, "content": json_content(name)})
}

fn path_parameter(name: &str, schema: Value) -> Value {
    json!({"name": name, "in": "path", "required": true, "schema": schema})
}
