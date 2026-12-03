# dev.lain42.top 生图后端部署报告（2026-11-29）

目标：把 lchatgpt 生图后端部署到 dev 服务器，**lchatgpt 不运行在本机**；网站新增独立端点反代；chatgpt 登录态用 import-cookies 导入。

## 最终状态：全链路打通 ✅

`https://dev.lain42.top/api/image/generations`（POST，Bearer = serve key）→ pingap(80) → portal(8081) → lchatgpt serve(8790) → 韩国代理(7890) → ChatGPT 网页 chat 额度 → 返回 b64_json PNG。

端到端验证：无 key → 401；带 key → 200，有效 PNG 1536×1024 / 1.8MB。三服务 `lchatgpt-browser` / `lchatgpt-serve` / `lain42-portal-dev` 全 active，前两个已 enable 开机自启。

## 服务器布局（lain42-dev = 123.60.38.191，Ubuntu 24.04 x86_64）

| 路径/服务 | 说明 |
|---|---|
| `/opt/lchatgpt-server/lchatgpt` | lchatgpt 二进制（glibc 2.39 兼容，只需 libgcc/libm/libc，TLS 静态链接） |
| `/opt/lchatgpt-server/auth/auth.json` | ChatGPT 凭据（600，含 access_token/refresh_token） |
| `/opt/lchatgpt-server/auth/cookie_header.txt` | 32 条 chatgpt cookies（600，供 import-cookies 重注入） |
| `/opt/lchatgpt-server/serve.env` | `LCHATGPT_SERVE_API_KEY`（600，43 字符随机串） |
| `/opt/chrome-cft/chrome` | Chrome for Testing 131.0.6778.204（165MB zip，本机下载后 scp，因服务器直连/代理下载均慢且 -C 续传错乱） |
| `/var/lib/lchatgpt-browser` | Chrome profile（cookies 已注入，持久化） |
| `lchatgpt-browser.service` | headless Chrome，`--remote-debugging-port=9229 --proxy-server=http://127.0.0.1:7890`，Restart=always |
| `lchatgpt-serve.service` | `lchatgpt serve --host 127.0.0.1 --port 8790 --cdp http://127.0.0.1:9229 --api-key ...`，带 `HTTPS_PROXY/HTTP_PROXY=http://127.0.0.1:7890` 与 `LCHATGPT_AUTH_FILE`，Restart=always |

## 关键决策与坑

1. **韩国出口代理是核心**：服务器直连出口 123.60.38.191（CN Shanghai）会触发 ChatGPT 异地风控；服务器自带 mihomo 代理 `127.0.0.1:7890` 出口 43.108.96.128（KR Seoul），与账号地区（whoami=KR/Seoul）一致。浏览器加 `--proxy-server`，lchatgpt 加 `HTTPS_PROXY/HTTP_PROXY`（否则 whoami 报 Network is unreachable）。
2. **cookies 注入**：从本机 CDP `Network.getAllCookies` 导出 32 条 → `lchatgpt import-cookies < cookie_header.txt` → 浏览器显示 "Good to see you, lilyco" + 历史会话，登录态生效。本机临时 cookie 文件已删除；服务器文件权限 600。
3. **Chrome 安装**：apt 的 snap chromium 会拉 cups 等一堆依赖极慢（20+ 分钟）而放弃；改用 Chrome for Testing，但服务器直连 Google ~150KB/s、走代理 ~550KB/s 且 `-C -` 断点续传会把文件从 92MB 截回 37MB；最终在本机（1.9MB/s）下载完整 zip 后 scp 到服务器解压。
4. **网站端代码**（`apps/lain42-portal/src/routes/{proxy.rs,mod.rs}`）：
   - `proxy.rs` 新增 `proxy_lchatgpt_generations`，把客户端 Authorization 替换为 serve key 后反代 `127.0.0.1:8790/v1/images/generations`。
   - `mod.rs` 新增 `POST /api/image/generations`，Bearer token 必须等于 `LCHATGPT_SERVE_API_KEY`（与后端同一把钥匙），否则 401。原计划的 admin 鉴权不可用——该 dev 实例未配 `LAIN_ADMIN_SECRET`，故改为此方案。
   - pingap 无需改：`portal_default`（path="/"）已把该路径转发到 portal_backend(8081)。
5. **部署 portal**：本机有 `x86_64-unknown-linux-musl` target，用 `cargo build --profile dev-deploy --target x86_64-unknown-linux-musl` 编出 static-pie（与原二进制一致，避开 glibc 2.44→2.39 不兼容）。`lain42-portal` 不在 workspace members，cargo 必须 `--manifest-path`。旧二进制备份 `/usr/local/bin/lain42-portal.bak-20261129-images`。key 通过 drop-in `/etc/systemd/system/lain42-portal-dev.service.d/images.conf` 注入（600）。

## 调用方式

```bash
curl -X POST https://dev.lain42.top/api/image/generations \
  -H 'Content-Type: application/json' \
  -H 'Authorization: Bearer <LCHATGPT_SERVE_API_KEY>' \
  -d '{"prompt":"画一只猫，扁平插画","response_format":"b64_json"}'
```

返回 `{"created":..., "data":[{"b64_json":"...","revised_prompt":...}]}`。仅支持 b64_json（签名 URL 客户端打不开）。生图走 ChatGPT 网页 chat 额度，`rate-limit-per-hour=30`，`max-queue=8`。

## 待办 / 注意

- cookies 与 access_token 会过期；过期后需重新从登录态浏览器导出并 `import-cookies`，或重传 auth.json。
- 本次改了源码但**未 commit / push / 发布**；用户未要求提交。
- 公网端点目前用 serve key 鉴权（内部/管理员调用），若要面向终端用户收费/限流，需接现有积分/API key 体系。

---

## 追加（2026-11-29）：挂到统一入口 /relay/v1/images/generations

现在生图已接入现有 new-api 网关（lilyco-relay，8090），用户用 `sk-l42-` API Key + 积分即可调用，不用再用 serve key / 独立端点。

```bash
curl -X POST https://dev.lain42.top/relay/v1/images/generations \
  -H 'Content-Type: application/json' \
  -H 'Authorization: Bearer sk-l42-你的key' \
  -d '{"model":"img:lchatgpt","prompt":"画一只猫，扁平插画","n":1}'
```

返回 OpenAI 风格 `{"created":...,"data":[{"b64_json":"..."}]}`。计费 `per_call` 3 积分/张，走 relay 双钱包预扣/结算。

服务器配置（已完成，零源码改动）：
- DB channel `lchatgpt-img`：`provider=openai_compat`，`base_url=http://127.0.0.1:8790/v1`，`api_key=serve key`，`models=["img:lchatgpt"]`（**必须精确匹配，不能写 `*`**，否则和 openrouter 通配池冲突），priority=100。
- `/opt/lilyco-relay/config/models.toml` 加 `[[models]] id="img:lchatgpt" channel_id="lchatgpt-img" billing_mode="per_call" unit_credits=3`，重启 `lilyco-relay.service` 生效。
- 备份：`data/lilyco-relay.db.bak-20261129-lchatgpt`、`config/models.toml.bak-20261129-lchatgpt`。

运维坑（重要）：
- Chrome 长时间运行后 CDP 会退化，lchatgpt 报「没抓到浏览器登录态」或卡住；`systemctl restart lchatgpt-browser.service` 后重新 `import-cookies` 即恢复（profile 持久化 cookies 不丢）。
- 生图会累积标签页，可用 CDP `/json/close/{id}` 清理，保留 `#lchatgpt-dedicated`。
- 外层 SLB 约 60s 硬超时，生图慢时公网可能 502（服务器本机 8090 直连不受影响）。

---

## 追加（2026-11-29）：前端「MOSS 绘梦 · 多模态创作工坊」页面

入口：`https://dev.lain42.top/moss`（控制台侧栏「MOSS 绘梦」，徽标「10 积分/张」）。

用户决策：**在 portal 控制台新建独立页**（不复用 relay 老工坊 `/relay/#moss`，那个走 MOSS 自有 broker，与 lchatgpt 后端不是一套）；计费从 3 提到 **10 积分/张**（与 imagen-4.0 / nano-banana 对齐，用户明确「不要太低」）。

### 改动文件（本地源码）
- 新增 `web/src/pages/MossStudioPage.tsx`：登录守卫；自动签发/复用 `sk-l42` key（`localStorage["lilyco-active-api-key"]`，复用 ModelsPage 范式）；prompt 输入 + 3 种尺寸；`POST /relay/v1/images/generations`（model=`img:lchatgpt`）；b64_json → `data:image/png;base64,...` 渲染 + 下载；95s AbortController 超时兜底；响应式（按钮 ≥44px、textarea 16px、网格布局）。
- `web/src/App.tsx`：加 lazy import、`NAV_ITEMS` 项（id=moss, path=/moss, 徽标 10 积分/张）、`WandSparkles` 图标、渲染分支。
- `web/vite.config.ts`：dev server 加 `/relay` → `http://127.0.0.1:8080` 代理（线上由 pingap 反代，无需改后端）。

### 计费调整（服务器）
- `POST /api/v1/admin/models/pricing` 把 `img:lchatgpt` 设为 per_call / unit_credits=10（热生效）；同步改 `/opt/lilyco-relay/config/models.toml` 的 unit_credits 3→10（重启持久）。MCP list_models 确认运行时=10。

### 部署与验收
- `pnpm build:main`（tsc + vite）通过，MossStudioPage chunk 6.31 kB。
- dist 部署到 `/var/www/lain42-portal-web/`（备份 `.bak-20261129-moss`），index 新引用 `index-MsPNAt4m.js`。
- CDP 验收：1440/768/390/320 四档零横向溢出（scrollWidth==innerWidth）；登录后表单齐全（textarea/3 尺寸/开始绘梦/10 积分）；**端到端真实生图 1 张，29.5s，提示扣 10 积分，图片渲染 IMG_COUNT=1** ✅。
- 四服务（browser/serve/relay/portal-dev）全 active。

### 注意
- portal 登录 token 不能直接生图，必须先经 `/relay/api/v1/keys` 签发 sk-l42 key（页面已内置）；relay 的 `portal_verify_url` 在 dev 指向 `http://127.0.0.1/studio/api/me`，dev JWT 可验过。
- 外层 SLB ~60s 超时，生图偶发慢时前端会显示超时提示（自动退费由 relay 负责）。
- relay 老工坊 `/relay/#moss` 仍保留（走 MOSS broker），与本页并存，不冲突。
