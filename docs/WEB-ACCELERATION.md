# Web Acceleration Guide (`rapid-server` · Gzip/Brotli/Zstd · WebP · HTTP/3 QUIC)

`rapid-server` 内置了零配置默认开启的 Web 加速层（`rapid_server::accel`），覆盖压缩、预压缩静态托管、WebP 透明协商、分级缓存与 HTTP/3 (QUIC) 宣告。

## 1. TOML 配置示例

```toml
[project]
name = "my-lilyco-app"

[http]
address = "127.0.0.1:8421"
max_body_bytes = 2097152
max_in_flight = 128
docs_renderer = "scalar"

[http.accel]
compression = true                        # 默认 true：自动协商 zstd / br / gzip，跳过图片与 SSE
static_dir = "web/dist"                   # 可选：单二进制直接托管 SPA，支持 .zst/.br/.gz 预压缩
webp_negotiation = true                   # 默认 true：客户端带 Accept: image/webp 时自动返回同目录 .webp
http3_alt_svc = 'h3=":443"; ma=86400'     # 可选：向浏览器宣告 HTTP/3 (QUIC) 升级

[storage]
path = "data/app.sqlite3"
busy_timeout_ms = 2500

[resources]
max_text_bytes = 2048
page_size = 40
```

## 2. 内置加速机制

| 能力 | 行为 |
|---|---|
| **动态压缩** | 自动协商 `zstd` → `br` → `gzip`，跳过 `<32B` 响应、`text/event-stream`（SSE）与 `image/*`。 |
| **预压缩静态直出** | `ServeDir` 自动优先返回构建期生成的 `.zst` / `.br` / `.gz` 文件，零运行时 CPU 压缩开销。 |
| **WebP 自动协商** | 请求 `.png` / `.jpg` / `.jpeg` 且含 `Accept: image/webp` 时，若同目录存在 `<stem>.webp` 或 `<file>.webp`，透明返回 `image/webp` 并附加 `Vary: Accept`（严格拦截路径穿越）。 |
| **分级缓存** | `/assets/*` → `public, max-age=31536000, immutable`；图片/字体 → `public, max-age=604800, stale-while-revalidate=86400`；HTML → `no-cache`。 |
| **HTTP/3 (QUIC)** | 通过 `http3_alt_svc` 下发 `Alt-Svc` 响应头，配合 Caddy / Cloudflare 边缘自动升级 HTTP/3 QUIC。 |

## 3. 生产 HTTP/3 (QUIC) 部署（Caddy）

可调用 `rapid_server::accel::render_caddyfile("app.lilyco42.top", "127.0.0.1:8421", Some("/srv/app/dist"))` 生成标准 Caddyfile（Caddy 默认开启 TLS 1.3 + HTTP/3 QUIC）：

```caddyfile
app.lilyco42.top {
    encode zstd gzip
    header {
        Alt-Svc "h3=\":443\"; ma=86400"
        X-Content-Type-Options "nosniff"
        Referrer-Policy "strict-origin-when-cross-origin"
    }

    @static_assets path /assets/*
    header @static_assets Cache-Control "public, max-age=31536000, immutable"

    handle /api/* {
        reverse_proxy 127.0.0.1:8421
    }
    handle /openapi.json {
        reverse_proxy 127.0.0.1:8421
    }
    handle /docs* {
        reverse_proxy 127.0.0.1:8421
    }
    handle {
        root * /srv/app/dist
        try_files {path} /index.html
        file_server {
            precompressed zstd br gzip
        }
    }
}
```
