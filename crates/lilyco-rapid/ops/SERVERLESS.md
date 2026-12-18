# Lilyco Rapid · Cloudflare Workers

该项目可以独立运行，不需要 Axum 进程、容器或持久本地磁盘。Worker 提供 HTTP 路由，Rust/Wasm 执行模型校验，D1 保存每个用户的记录，静态资源绑定提供前端。使用现有原生应用时，需单独迁移自定义处理器、数据与登录策略。

## 本地运行

需要 Node 22.13+、npm、pnpm 12、Rust 1.94+、wasm32-unknown-unknown 目标和 wasm-bindgen CLI 0.2.130。可以使用官方预编译 CLI，或执行以下命令。

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
lilyco-rapid generate resource books --field name:string --field rating:i32
lilyco-rapid dev
```

本地命令构建前端和 Wasm，应用本地迁移并启动 Wrangler。默认只监听 127.0.0.1，使用独立开发身份。修改模型、Rust、前端或 Rapid.toml 后重新运行。首次构建后将 Cargo.lock 纳入版本控制。不要发布 local.mjs 或 wrangler.local.json。

## 路由与数据

- core/resources 中实现 Resource 的模型同时生成 OpenAPI 3.1 与运行时校验。字段支持 string、bool 和 i32。所有读写按 Access 签发者、用户 sub 与集合隔离。此方案没有自动迁移原有 SQLite 数据。
- GET /api/tasks 支持 after 游标，POST 创建记录。GET、PUT、DELETE /api/tasks/{id} 操作单条记录。Rapid.toml 设置请求体、文本字节和分页上限。
- /healthz 检查 Worker，/readyz 检查表。/openapi.json、/auth/me 和资源接口需要登录。web/site.toml 可选生成双语公开介绍，默认禁止抓取。
- [D1 参数化查询](https://developers.cloudflare.com/d1/worker-api/prepared-statements/)使用绑定 DB。SQL 迁移另存于 worker/migrations。发布不会自动修改远端数据库。

## 发布和回滚

1. 在项目根目录运行 `lilyco-rapid deploy --target cloudflare`。默认执行本地构建和 Wrangler dry-run。运行 `node --test worker/access.test.mjs` 验证 JWT 拒绝路径。
2. 在 Cloudflare 上准备 D1、已代理的域名和 Access 自托管应用。Access 策略保护整个工作台域名，按需仅豁免公开介绍页及发现文件。填写 worker/wrangler.json 的 database_name、database_id、routes、ACCESS_TEAM（团队子域名前缀）和 ACCESS_AUD（应用受众）。例如 routes 使用 `[{"pattern":"app.example.org/*","zone_name":"example.org"}]`。保留 workers_dev 和 preview_urls 为 false。
3. 生产入口使用 [Access 签名校验](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/authorization-cookie/validating-json/)。每个请求检查 JWT 的签名、签发者、受众、过期时间及主体，公钥缓存可丢弃。缺少配置或校验失败时拒绝访问业务数据。登录和退出由 Access 托管。不要把凭据写入仓库。
4. 核对账号与目标库，备份已有数据。在 worker 目录执行 `npm exec -- wrangler d1 migrations apply DB --remote`。回到项目根目录执行 `lilyco-rapid deploy --target cloudflare --publish`。发布后使用两个真实用户复测登录、退出和记录隔离。若版本异常，回滚 Worker 版本，数据库单独按备份和迁移记录恢复。
