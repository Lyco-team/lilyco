use std::{collections::BTreeMap, fmt::Write};

use axum::{body::Bytes, http::header::CONTENT_TYPE, routing::get, Router};
use serde_json::json;

use super::Binding;

pub(super) fn attach(
    router: Router,
    project: &str,
    bindings: &BTreeMap<String, Binding>,
) -> Router {
    if bindings.is_empty() {
        return router;
    }
    let mut guide = format!(
        "# {project}\n\n> Discover operations in /.well-known/agent.json and HTTP contracts in /openapi.json.\n\n## Operations\n"
    );
    let mut skills = Vec::new();
    for binding in bindings.values() {
        let operation = &binding.operation;
        let method = binding.transport.method();
        let _ = writeln!(
            guide,
            "- `{}` (`{method} {}`, {}): {}",
            operation.name,
            binding.path,
            binding.safety().tag(),
            operation.about
        );
        let mut skill = json!({
            "id": operation.name,
            "name": operation.name,
            "description": operation.about,
            "safety": binding.safety(),
            "http": { "method": method.as_str(), "path": binding.path },
        });
        if let Some(input) = &binding.input {
            skill["toolInputSchema"] = input.tool_schema().clone();
        }
        skills.push(skill);
    }

    let guide = Bytes::from(guide);
    let card = Bytes::from(
        json!({
            "name": project,
            "endpoints": { "llms_txt": "/llms.txt", "openapi": "/openapi.json" },
            "skills": skills,
        })
        .to_string(),
    );
    router
        .route(
            "/llms.txt",
            get(move || async move { ([(CONTENT_TYPE, "text/plain; charset=utf-8")], guide) }),
        )
        .route(
            "/.well-known/agent.json",
            get(move || async move { ([(CONTENT_TYPE, "application/json")], card) }),
        )
}
