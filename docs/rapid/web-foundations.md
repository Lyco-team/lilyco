# Rapid Web 的多语言、无障碍、登录与公开页面

新建全栈项目时，React、原生按钮、Ant Design、Vue 和 Svelte 模板默认启用中英文校验。工作台默认禁止抓取。是否启用单点登录、是否发布独立介绍页由项目分别决定。

## 试用当前源码

在 Lilyco 仓库根目录执行以下命令。生成项目独立于仓库，发布前用 Cargo 的本地补丁指向正在开发的运行时。移除补丁后，SSO 模板要求安装源中已提供 `rapid-server 0.1.11` 或兼容版本。

```sh
repo="$PWD"
cargo run -p lilyco-rapid -- new portal --sso --dir "$HOME"
cd "$HOME/portal"
cat >> Cargo.toml <<EOF

[patch.crates-io]
rapid-server = { path = "$repo/crates/rapid-server" }
rapid-core = { path = "$repo/crates/rapid-core" }
EOF
```

无需登录的本地项目可以去掉 `--sso`。启动用 `"$repo/target/debug/lilyco-rapid" dev`。首次启动生成 Cargo.lock，之后使用锁文件。已有项目可用 `generate frontend --ui vue` 在 `web-next/` 预览新模板，按需迁入控件、词典和 Vite 插件。生成命令不会改写原有 Web 目录。

## 让漏译在构建时暴露

- 同时编辑 `web/src/strings.toml` 和 `web/src/strings.zh-CN.toml`，文案使用扁平的字符串键。新增按钮、提示和辅助名称时都使用 `text("key")`。
- `pnpm --dir web build` 先执行 `check.mjs`，拒绝单边缺键、空白值、非字符串、占位符集合不一致及常见的模板硬编码文本。按源词典生成的 TypeScript 联合类型还会拦截两边都缺少的引用键。开发服务器启动时也校验词典，修改键集合后重启。
- 例如增加资源 `notes`，两份词典都可添加 `label_notes` 和对应字段的 `label_<字段名>`。运行时未知的接口标识符保留原名。检查器只覆盖模板字面量和翻译接口，不能自动翻译用户输入、后端返回或识别任意脚本拼接的文案。
- 语言菜单提供跟随系统、中文和英文。选择保存在浏览器本地，禁用本地存储时仍可在当前页切换。切换更新文档语言、标题和可访问名称，保留表单、筛选词和结果。

## 键盘和辅助技术

第一个 Tab 可跳到当前主内容。键盘关闭编辑框后焦点返回触发按钮。导航和资源选择暴露当前状态，加载、计数、空结果和错误使用状态区域或警报。模板响应系统明暗、减少动效及强制颜色设置。自动检查覆盖常见问题，发布前还应使用读屏软件走一次实际业务流程。

## 为 API 开启单点登录与跨应用账号同步

`--sso` 和密码演示模板 `--auth` 互斥。`rapid_server::sso` 支持两种模式与四层账号同步机制：

1. **不可变主键 `(issuer, subject)`**：业务表永远外键关联 `identity.key()` / `identity.account_key()`，不以可变的 `username` 或 `email` 为主键。
2. **只读账号投影与惰性刷新（`AccountStore`）**：支持内存（默认）或 SQLite（`RAPID_ACCOUNT_SYNC_DB`）持久投影，保存 `username / email / name / picture / plan / expire_at / roles / synced_at / revoked_before`；用户可在改名或升级会员后调用同源 `POST /auth/sync` 立即刷新，平时按 `RAPID_SYNC_TTL_SECS`（默认 120 秒）惰性同步。
3. **多实例抗重启会话与即时全局吊销**：配置 32+ 字节 `RAPID_SESSION_SECRET` 即启用 HMAC-SHA256 签名会话（`rs1.*`），支持多实例与重启不掉线；配置 `RAPID_SYNC_WEBHOOK_SECRET` 即启用 `POST /auth/sso/sync`（`X-Rapid-Signature: sha256=<hex>`），支持 `account.updated` / `account.revoked` / `account.deleted` 毫秒级同步与踢出；OIDC 模式同时支持 Back-Channel Logout 1.0（`POST /auth/sso/backchannel-logout`），用户亦可调用 `POST /auth/logout?all=1` 吊销全部设备会话。
4. **双模式接入**：
   - **OIDC 模式（默认，`RAPID_SSO_MODE=oidc`）**：标准发现文档 + 授权码 + PKCE S256 + RS256/ES256 ID Token + 可选 UserInfo 同步。
   - **Lilyco 同域模式（`RAPID_SSO_MODE=lilyco`）**：直接读取 `.lilyco42.top` 共享 `lilyco_session` Cookie（支持多个同名 Cookie 防遮蔽）与 `Authorization: Bearer`（CLI/Agent 免 Cookie CSRF）；配置 `RAPID_LILYCO_SESSION_SECRET` 后本地零延迟校验 `ls2.*` 签名令牌，并在主站短暂不可达时优雅降级到签名声明，主站明确返回 401 时立即拒绝。

| 服务端环境变量 | 模式 | 设置 |
|---|---|---|
| `RAPID_PUBLIC_ORIGIN` | 通用 | 用户访问的站点源，如 `https://portal.lilyco42.top`。本地 Vite 默认用 `http://127.0.0.1:5173` |
| `RAPID_SSO_MODE` | 通用 | `oidc`（默认）或 `lilyco` |
| `RAPID_AUTH_POLICY` | 通用 | `allowlist`（OIDC 默认）、`authenticated`（Lilyco 默认）或 `roles` |
| `RAPID_OIDC_SUBJECTS` | allowlist | 授权登录的非空 JSON 字符串数组，如 `["employee-42"]` |
| `RAPID_AUTH_ROLES` | roles | 至少需满足一个的角色 JSON 数组，如 `["admin","pro"]` |
| `RAPID_OIDC_ISSUER` / `CLIENT_ID` / `CLIENT_SECRET` | oidc | 提供方精确 issuer 与客户端凭据（密钥仅注入服务端） |
| `RAPID_LILYCO_ACCOUNT_ORIGIN` | lilyco | 主账号服务源，默认 `https://lilyco42.top` |
| `RAPID_LILYCO_SESSION_SECRET` | lilyco | 可选共享密钥，启用 `ls2.*` 令牌本地零延迟校验 |
| `RAPID_SESSION_SECRET` | 通用 | 可选（≥32 字节），启用跨重启与多实例的 `rs1.*` 签名会话 |
| `RAPID_SESSION_TTL_SECS` / `RAPID_SYNC_TTL_SECS` | 通用 | 会话上限（默认 28800 秒）与资料同步周期（默认 120 秒） |
| `RAPID_ACCOUNT_SYNC_DB` | 通用 | 可选 SQLite 路径，持久化 `rapid_accounts` 投影与吊销水位 |
| `RAPID_SYNC_WEBHOOK_SECRET` | 通用 | 可选（≥32 字节），开启 `POST /auth/sso/sync` 实时推送 |

只允许回环地址本地联调使用 HTTP。Vite、Caddy 和 Pingap 均转发 `/auth/*`。使用外部 TLS 入口时保留浏览器原始 Origin。Compose 仅向 API 容器透传上述变量，`lilyco-rapid dev` 自动将所有密钥环境变量从 `cargo build` / `pnpm` / `vite` 子进程中剥离。

已有 Rapid 服务可以在连接后调用 `rapid_server::sso::protect(router, config).await?` 或 `protect_with_store(router, config, store).await?`。处理函数可通过 `Extension<Identity>` 读取当前用户，通过 `Extension<Arc<dyn AccountStore>>` 读取本地同步投影。使用 facade 的应用开启 `lilyco/rapid-sso`，调用 `lilyco::rapid::sso`。

## 公开页、SEO 与生成式搜索

`web/site.toml` 中的 `origin = ""` 表示仅生成禁止抓取的 `robots.txt`。若要发布，填写不含路径、凭据、查询或片段的 HTTPS 源，核对两种语言的标题、摘要和正文，然后重新构建并部署整个 `web/dist` 到域名根目录。

| 路径 | 公开构建的内容 |
|---|---|
| `/about/en.html`、`/about/zh-CN.html` | 直接可读的 HTML、规范网址、双向 hreflang、Open Graph 和 WebPage JSON-LD |
| `/sitemap.xml` | 仅含两条公开页绝对网址 |
| `/llms.txt` | 同源的公开页标题、摘要和链接，供愿意读取它的工具使用 |
| `/robots.txt` | 默认拒绝，仅允许上述公开文件并提供站点地图地址 |

工作台始终带 `noindex,nofollow`。目录不从账户、数据库、命令或 OpenAPI 抽取数据。单独运行的 Rapid API 默认返回拒绝抓取的 robots 文件，静态托管目录内已有 robots 文件时采用该文件。已有命令桥的 `/llms.txt` 服务于工具发现，部署时应与公开站点分开路由。

robots 仅声明抓取偏好，访问控制依赖鉴权。结构化信息和公开摘要不能保证收录、引用或排名。相关说明见 [Google 抓取规则](https://developers.google.com/search/docs/crawling-indexing/robots/intro)、[生成式搜索指南](https://developers.google.com/search/docs/appearance/ai-features)、[OAuth 安全实践](https://www.rfc-editor.org/rfc/rfc9700.html) 和 [OpenID Connect 客户端](https://docs.rs/openidconnect/4.1.0/openidconnect/)。

## 验收

在 Linux 安装 Rust、Node、pnpm 12、Chromium，让 Node 可解析 `playwright-core` 和 `axe-core`，将 `CHROMIUM` 指向浏览器可执行文件。运行 `bash scripts/verify-rapid-templates.sh`。脚本在临时目录生成项目，使用临时签名密钥和本机身份提供方，执行登录、拒绝访问、退出、模板构建、词典破坏测试、公开页检查、四个宽度的明暗主题与键盘和数据库读写测试。CI 环境配置见 `.github/workflows/ci.yml`。
