//! OpenUI Lang SSE streaming helpers for `rapid-server`.
//!
//! Aligns wire format with `lilyco_core::Component::OpenUi` (`id`, `source`, `streaming`)
//! and `@openuidev/react-lang`'s `<Renderer response={source} isStreaming={streaming} />`.

use std::convert::Infallible;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::response::{
    IntoResponse,
    sse::{Event, KeepAlive, Sse},
};
use futures_core::Stream;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// A single OpenUI Lang snapshot emitted over Server-Sent Events (`event: open_ui`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenUiChunk {
    pub id: String,
    pub source: String,
    pub streaming: bool,
}

/// Bounded sender handle for pushing incremental or final OpenUI Lang snapshots.
#[derive(Debug, Clone)]
pub struct OpenUiSender {
    id: String,
    tx: mpsc::Sender<OpenUiChunk>,
}

impl OpenUiSender {
    /// Push an in-progress OpenUI Lang snapshot (`streaming: true`).
    pub async fn send_snapshot(
        &self,
        source: impl Into<String>,
    ) -> Result<(), mpsc::error::SendError<OpenUiChunk>> {
        self.tx
            .send(OpenUiChunk {
                id: self.id.clone(),
                source: source.into(),
                streaming: true,
            })
            .await
    }

    /// Push the final OpenUI Lang snapshot (`streaming: false`).
    pub async fn finish(
        self,
        source: impl Into<String>,
    ) -> Result<(), mpsc::error::SendError<OpenUiChunk>> {
        self.tx
            .send(OpenUiChunk {
                id: self.id,
                source: source.into(),
                streaming: false,
            })
            .await
    }
}

/// Stream adapter converting `mpsc::Receiver<OpenUiChunk>` into SSE `Event` frames.
pub struct OpenUiStream {
    rx: mpsc::Receiver<OpenUiChunk>,
}

impl Stream for OpenUiStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(chunk)) => {
                let payload = serde_json::to_string(&chunk)
                    .unwrap_or_else(|_| r#"{"id":"","source":"","streaming":false}"#.to_string());
                Poll::Ready(Some(Ok(Event::default().event("open_ui").data(payload))))
            }
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

/// Create a bounded `(OpenUiSender, OpenUiStream)` pair for a given view `id`.
pub fn channel(id: impl Into<String>, buffer: usize) -> (OpenUiSender, OpenUiStream) {
    let (tx, rx) = mpsc::channel(buffer.max(1));
    (OpenUiSender { id: id.into(), tx }, OpenUiStream { rx })
}

/// Wrap an [`OpenUiStream`] into an Axum `Sse` response with keep-alive enabled.
pub fn sse_response(stream: OpenUiStream) -> impl IntoResponse {
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::to_bytes, routing::get};
    use tower::ServiceExt;

    #[tokio::test]
    async fn sse_streams_incremental_and_final_openui_chunks() {
        let app = Router::new().route(
            "/api/openui/stream",
            get(|| async {
                let (tx, stream) = channel("panel-1", 8);
                tokio::spawn(async move {
                    let _ = tx.send_snapshot("root = Stack([card])").await;
                    let _ = tx
                        .finish(
                            "root = Stack([card])\ncard = PassCard(\"black\", \"Ultra\", \"L42\", \"001\", \"¥120\", \"1000 GB\")",
                        )
                        .await;
                });
                sse_response(stream)
            }),
        );

        let resp = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/openui/stream")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), axum::http::StatusCode::OK);
        let ct = resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(ct.starts_with("text/event-stream"), "content-type: {ct}");

        let bytes = to_bytes(resp.into_body(), 1024 * 64).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(
            text.contains("event: open_ui"),
            "missing event name: {text}"
        );
        assert!(
            text.contains("\"streaming\":true"),
            "missing streaming chunk: {text}"
        );
        assert!(
            text.contains("\"streaming\":false"),
            "missing final chunk: {text}"
        );
        assert!(
            text.contains("PassCard"),
            "missing OpenUI Lang payload: {text}"
        );
    }
}
