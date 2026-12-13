# OpenUI Lang 流式渲染端到端指南（`rapid-server` / `lilyco-gui` → `@openuidev/react-lang`）

Lilyco 框架通过统一的 **OpenUI Lang** 视图契约打通 Rust 后端与前端生成式 UI：

- **Rust 核心层**：`lilyco_core::Component::OpenUi { source, streaming }` 与 `ctx.open_ui(id, source, streaming)`
- **Web 服务端（`rapid-server`）**：`rapid_server::openui::{channel, sse_response}` 输出 `text/event-stream`（`event: open_ui`）
- **GUI 服务端（`lilyco-gui`）**：`GET /progress/{sid}` 自动把 `ctx.open_ui(...)` 封装为 SSE `{"type":"view","id":...,"component":{"kind":"open_ui","source":...,"streaming":...}}`
- **React 前端**：`@openuidev/react-lang` + `@lyco-team/lilyco-ui`（在线演示：[https://lyco-team.github.io/lilyco-ui/](https://lyco-team.github.io/lilyco-ui/) →「OpenUI 生成式 UI」）

---

## 1. Rust 后端：`rapid-server` SSE 推送

```rust
use axum::{Router, routing::get};
use rapid_server::openui::{channel, sse_response};

pub fn openui_routes() -> Router {
    Router::new().route(
        "/api/openui/stream",
        get(|| async {
            let (tx, stream) = channel("membership-panel", 16);
            tokio::spawn(async move {
                let _ = tx.send_snapshot("root = Stack([card])").await;
                let _ = tx
                    .finish(
                        r#"root = Stack([card, btn])
card = PassCard("black", "Ultra 独享会员", "LILYCO PASS", "L42-2026-0001", "¥120 / 月起", "1000 GB", "立即开通")
btn = ActionButton("确认开通", "#4aa9a4")"#,
                    )
                    .await;
            });
            sse_response(stream)
        }),
    )
}
```

## 2. React 前端：`EventSource` + `@openuidev/react-lang` + `@lyco-team/lilyco-ui`

```tsx
import { useEffect, useState } from "react";
import { Renderer } from "@openuidev/react-lang";
import { lilycoOpenUILibrary } from "./lilycoOpenUILibrary";
import "@lyco-team/lilyco-ui/styles.css";

export function OpenUiStreamPanel({ url = "/api/openui/stream" }: { url?: string }) {
  const [source, setSource] = useState("");
  const [streaming, setStreaming] = useState(true);

  useEffect(() => {
    const es = new EventSource(url);
    es.addEventListener("open_ui", (ev) => {
      const chunk = JSON.parse((ev as MessageEvent).data) as {
        id: string;
        source: string;
        streaming: boolean;
      };
      setSource(chunk.source);
      setStreaming(chunk.streaming);
      if (!chunk.streaming) es.close();
    });
    return () => es.close();
  }, [url]);

  return <Renderer library={lilycoOpenUILibrary} response={source} isStreaming={streaming} />;
}
```
