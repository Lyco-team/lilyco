# Rapid Web 的多语言、无障碍、登录与公开页面

新建全栈项目时，React、原生按钮、Ant Design、Vue 和 Svelte 模板默认启用中英文校验。工作台默认禁止抓取。是否启用单点登录、是否发布独立介绍页由项目分别决定。

## 试用当前源码

在 Lilyco 仓库根目录执行以下命令。生成项目独立于仓库，发布前用 Cargo 的本地补丁指向正在开发的运行时。移除补丁后，SSO 模板要求安装源中已提供 `rapid-server 0.1.10` 或兼容版本。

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

## 为 API 开启 OIDC 单点登录

`--sso` 和密码演示模板 `--auth` 互斥。生产环境使用独立的 OIDC 客户端，在身份提供方登记精确回调地址 `<RAPID_PUBLIC_ORIGIN>/auth/sso/callback`。身份提供方需支持发现文档、授权码、PKCE S256、客户端密钥 Basic 认证和 RS256 签名的 ID Token。仅支持一个签发方。

| 服务端环境变量 | 设置 |
|---|---|
| `RAPID_PUBLIC_ORIGIN` | 用户访问的站点源，如 `https://portal.example.org`。本地 Vite 默认用 `http://127.0.0.1:5173` |
| `RAPID_OIDC_ISSUER` | 提供方公布的精确 issuer，可带租户路径 |
| `RAPID_OIDC_CLIENT_ID` | 注册的客户端 ID |
| `RAPID_OIDC_CLIENT_SECRET` | 用服务端密钥管理器注入，禁止写入仓库、前端环境变量或站点文案 |
| `RAPID_OIDC_SUBJECTS` | 授权登录的非空 JSON 字符串数组，如 `["employee-42"]`，值来自该 issuer 的 `sub` |

只允许回环地址本地联调使用 HTTP。Vite、Caddy 和 Pingap 均转发 `/auth/*`。使用外部 TLS 入口时保留浏览器原始 Origin。Compose 仅向 API 容器透传上述变量。启动失败时先检查环境变量、发现文档和密钥集。生成项目使用本地 Cargo 补丁时，容器构建上下文也要能访问补丁路径，或在发布依赖后移除补丁。

1. 浏览器打开 `GET /auth/sso/login`。一次性登录记录保存五分钟，并用独立的 HttpOnly Cookie 绑定浏览器。
2. 回调校验 state、PKCE、签名、issuer、audience、有效期、nonce 和账号白名单。通过后轮换本地会话并返回根路径。全栈网关显示工作台，直接访问 API 时继续跳转到账号信息。浏览器仅获得随机会话标识。
3. `GET /auth/me` 返回 issuer 和 subject。中间件同时向 Axum 请求添加 `Extension<Identity>`。所有准入用户都能调用受保护接口，更细粒度的角色、租户和记录授权由应用实现。
4. 写请求和 `POST /auth/logout` 必须带匹配的 Origin。退出仅结束本应用会话。登录和回调、健康检查、就绪检查及 robots 文件公开，业务接口、OpenAPI 和文档要求登录。
5. 会话在进程内保存八小时，有容量上限，重启会失效。适合单实例或粘性路由。密钥集在启动时加载，提供方轮换签名密钥后应重启服务。外部网关应限制登录流量，避免记录回调查询串。

已有 Rapid 服务可以在连接后调用 `rapid_server::sso::protect(router, config).await?`。使用 facade 的应用开启 `lilyco/rapid-sso`，调用 `lilyco::rapid::sso`。在根路由组合好后包裹一次。模板通过前端服务器独立托管静态页。直接包裹带静态文件的整个 Router 也会保护其静态回退路由。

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
