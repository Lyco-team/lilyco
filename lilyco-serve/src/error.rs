use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

/// 统一结构化错误响应（Rule of 4: 4 fields）
#[derive(Debug, Serialize)]
pub struct ApiError {
    pub ok: bool,
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl ApiError {
    pub(crate) fn json_rejection(error: axum::extract::rejection::JsonRejection) -> Response {
        Self::respond(
            error.status(),
            "E_REQUEST_BODY",
            error.body_text(),
            "Provide valid JSON for this endpoint",
        )
    }
    pub(crate) fn respond(
        status: StatusCode,
        code: &'static str,
        message: impl Into<String>,
        hint: &str,
    ) -> Response {
        (
            status,
            Json(Self {
                ok: false,
                code,
                message: message.into(),
                hint: hint.to_owned(),
            }),
        )
            .into_response()
    }

    pub fn not_found(cmd: &str) -> Response {
        (
            StatusCode::NOT_FOUND,
            Json(Self {
                ok: false,
                code: "E_NOT_FOUND",
                message: format!("command `{cmd}` not found"),
                hint: "GET /api/v1/commands or /openapi.json to list available commands".into(),
            }),
        )
            .into_response()
    }

    pub fn validation(message: String) -> Response {
        (
            StatusCode::BAD_REQUEST,
            Json(Self {
                ok: false,
                code: "E_VALIDATION",
                message,
                hint: "Check request JSON body against /openapi.json schema".into(),
            }),
        )
            .into_response()
    }

    pub fn runtime(message: String) -> Response {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(Self {
                ok: false,
                code: "E_RUNTIME",
                message,
                hint: "Inspect server logs or command handler error details".into(),
            }),
        )
            .into_response()
    }

    pub fn unauthorized(message: impl Into<String>) -> Response {
        (
            StatusCode::UNAUTHORIZED,
            Json(Self {
                ok: false,
                code: "E_UNAUTHORIZED",
                message: message.into(),
                hint: "Provide a valid `Authorization: Bearer <token>` header".into(),
            }),
        )
            .into_response()
    }

    pub fn safety_denied(code: &'static str, message: impl Into<String>, hint: &str) -> Response {
        (
            StatusCode::FORBIDDEN,
            Json(Self {
                ok: false,
                code,
                message: message.into(),
                hint: hint.to_owned(),
            }),
        )
            .into_response()
    }

    pub fn rate_limited(limit_per_sec: u32) -> Response {
        (
            StatusCode::TOO_MANY_REQUESTS,
            [(axum::http::header::RETRY_AFTER, "1")],
            Json(Self {
                ok: false,
                code: "E_RATE_LIMITED",
                message: format!("rate limit exceeded ({limit_per_sec} req/s)"),
                hint: "Wait 1 second and retry with exponential backoff".into(),
            }),
        )
            .into_response()
    }
}
