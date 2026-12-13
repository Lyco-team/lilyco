# Studio 商业层：模块拆分 / 邮箱系统 / Stripe Webhook

> 落地日期：2026-12-09 · 仓库 `apps/lain42-portal` · 分支 `feat/native-ui-slice`

## 1. 模块拆分（原 `src/studio_api.rs` 1675 行 → `src/studio/` 14 文件 2012 行）

对外契约零变化：`crate::studio::studio_router()` 与
`hash_password` / `extract_username` / `catalog_json` / `check_admin_secret` /
`admin_session_username` 仍以 `pub(crate)` 暴露，`main.rs`、`routes/mod.rs`、
`admin_routes.rs`、`routes/downloads.rs` 只是把 `studio_api::` 改写为 `studio::`。

| 文件 | 行数 | 职责 |
| --- | --- | --- |
| `src/studio/mod.rs` | 139 | 共享底座：`err` / `sign_token` / `verify_token` / `hash_password` / `extract_username` / 商品目录读取，子模块 glob 再导出 |
| `src/studio/router.rs` | 68 | 全部 `/studio/api/*` 与 `/api/*` 路由汇聚点 |
| `src/studio/auth.rs` | 265 | 注册/登录/me + 邮箱验证码、改绑、找回密码 |
| `src/studio/catalog.rs` | 11 | `GET /products` |
| `src/studio/account.rs` | 149 | 订单、积分、积分购买、USDT 充值、卡密兑换、订单详情 |
| `src/studio/email.rs` | 280 | Resend 发信、验证码签发/校验、HTML 邮件模板 |
| `src/studio/payments/` | 539 | `afdian` / `alipay` / `stripe` / `creem` / `google_play` 一渠道一文件 |
| `src/studio/subscription.rs` | 555 | Clash / 面板短链 / 音乐会员源与分流常量 |
| `src/studio/entitlements.rs` | 89 | 下载门控与客户端 HMAC 回执验签 |
| `src/studio/marketing.rs` | 62 | 营销埋点、客服工单 |

数据层同步新增 `src/db/email.rs`，由 `PortalDb::init_email_schema()` 建表。

## 2. 邮箱系统

### 配置

`{pay_config_dir}/resend.json`，或环境变量（优先级更高）：

```json
{ "api_key": "re_xxx", "from": "lain42 <no-reply@lain42.top>", "reply_to": "support@lain42.top" }
```

| 环境变量 | 含义 |
| --- | --- |
| `RESEND_API_KEY` | Resend API Key |
| `MAIL_FROM` | 发件人，缺省 `lain42 <no-reply@lain42.top>` |
| `MAIL_REPLY_TO` | 回复地址，可空 |

未配置发信通道时接口仍返回 `ok` 但 `delivered=false`，验证码打到服务端日志
（`[email] 未配置 Resend，purpose=... code=...`），便于自建联调。

### 接口

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| POST | `/studio/api/email/code` | `{email, purpose}`；`purpose` ∈ `register` / `verify` / `reset`。`verify` 必须带 `Authorization: Bearer`，body 带 `email` 表示改绑到该邮箱，留空表示验证当前邮箱 |
| POST | `/studio/api/register/email-code` | 仅重发注册码（等价 `purpose=register`） |
| POST | `/studio/api/register` | 兼容旧体 `{username,password,email}`；新增可选 `code`，带码则注册即完成验证 |
| POST | `/studio/api/account/email/verify` | `{code, email?}`，改绑并标记已验证 |
| POST | `/studio/api/account/password/reset` | `{email, code, new_password}` |

### 安全策略

- 验证码 6 位数字，`ring::SystemRandom` 生成，库内只存 `HMAC(license_secret, "code|email|purpose|code")`。
- 有效期 10 分钟、一次性消费；同邮箱同用途 60 秒频控；累计 5 次错误即锁死要求重新获取。
- 常量时间比较（逐字节异或累积），不泄漏码位。
- 找回密码 / 发码对"邮箱未注册"返回同一成功口径，避免邮箱枚举；改绑前检查邮箱是否已被他人绑定。
- `GET /studio/api/me` 新增 `email` 与 `email_verified` 字段。

## 3. Stripe Webhook

- 路由：`POST /studio/api/payments/stripe/webhook`（+ `/api/...` 别名）。
- 签名：`Stripe-Signature: t=<unix>,v1=<hex>`，被签对象 `"{t}.{payload}"`，`HMAC-SHA256(webhook_secret)`；时钟容忍 ±300 秒，支持多 `v1`（密钥轮换）。
- `webhook_secret` 从同目录 `stripe.json` 读取（`StripeConfig` 结构体不含该字段，单独解析，不破坏既有配置）。
- 未配置 `webhook_secret` 时直接 503，**不做无签名入账**，防止伪造回调刷积分。
- 事件：`checkout.session.completed`、`checkout.session.async_payment_succeeded`、`payment_intent.succeeded`；取 `client_reference_id`（或 `metadata.intent_id`）走 `studio_settle_intent_webhook`，按 `status != 'paid'` 幂等入账并落 `studio_orders`。
- `GET /studio/api/payments/stripe` 新增 `webhook_configured` 布尔位，前端/运维可直接判断签名是否就绪。

## 4. 实测记录（本机 `--bind 127.0.0.1:18099 --db tmp/e2e2.db`）

| 场景 | 结果 |
| --- | --- |
| 注册验证码下发 | `ok/delivered=false`（未配置 Resend）+ 日志出码 |
| 60 秒频控 | 第二次请求 429「发送过于频繁，请 60 秒后再试」 |
| 注册带码 | `email_verified=true`，`/me` 回显 `email_verified` |
| 非法邮箱 `bad@@x` | 400「邮箱格式不正确」 |
| 未登录申请 `verify` 码 | 401「请先登录网站账户」 |
| 改绑新邮箱 | 申请 → 提交 → `email_verified=true` 且邮箱变更 |
| 邮箱找回密码 | 重置成功，新密码登录 200，旧密码 401 |
| 验证码复用 | 400「验证码不存在或已过期」 |
| 连错 5 次后正确码 | 429「验证码尝试次数过多，请重新获取」 |
| Stripe 无签名 / 错签名 / 过期时间戳 | 均 401 |
| Stripe 正确签名 | `settled{username,points:100}`，余额 0 → 100 |
| 同事件重放 | 幂等，余额仍 100 |
| 老客户端（无邮箱无码）注册/登录 | 200，`email` 空、`email_verified=false` |
| `GET /studio/api/products` | 38 件商品不变 |

## 5. 后续可选项

1. 前端 `web/src/pages/AccountPage.tsx` 接入验证码输入框与"发送验证码"按钮（当前仅后端就绪，旧表单仍可用）。
2. `studio_email_codes` 定期清理（>7 天）可挂到已有的后台清理任务。
3. 邮件模板可抽到 `templates/` 走 Askama，与站内其它模板统一。

---

## 6. 多站点共享发信（2026-12-09 追加）

### 事实核查：lilyco42.top 的发信能力来自哪里

本机 DNS 实测（DoH 查询，权威解析）：

| 记录 | 值 | 说明 |
| --- | --- | --- |
| `lilyco42.top MX` | `18 route3.mx.cloudflare.net` / `42 route1` / `68 route2` | Cloudflare Email Routing，**收信** |
| `lilyco42.top TXT` | `v=spf1 include:_spf.mx.cloudflare.net ~all` | Cloudflare 邮件 SPF |
| `cf2024-1._domainkey.lilyco42.top` | `v=DKIM1; k=rsa; p=MIIBIjANBg…` | Cloudflare Email Routing/Sending 的 DKIM |
| `send.mail.lilyco42.top MX` | `10 feedback-smtp.ap-northeast-1.amazonses.com` | **Resend** 的退信通道 |
| `send.mail.lilyco42.top TXT` | `v=spf1 include:amazonses.com ~all` | Resend 发信 SPF |
| `resend._domainkey.mail.lilyco42.top` | `p=MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQCxZDgR…` | **Resend DKIM 已验证** |
| `lain42.top MX / TXT` | 空 | lain42.top 自身还不能收信、也没在 Resend 验证 |

结论：**`mail.lilyco42.top` 子域已在 Resend 完成验证**，所以任意站点都能用
`xxx@mail.lilyco42.top` 当发件人，不需要再给每个站点加 DNS 记录。
收信侧由 Cloudflare Email Routing 把 `inbox@lilyco42.top` 投给 Worker `moji-mail`
（R2 存原文 + 转发 163 邮箱）。

`moji`（Pages 项目）里持有 `MOJI_RESEND_API_KEY` / `MOJI_EMAIL_FROM` /
`MOJI_EMAIL_PEPPER`，三者都是 **Cloudflare secret**，本地无法读取——
这也是"墨页能发信、lain42 只能打日志"的根因。

### 配置解析顺序（`src/studio/email.rs`）

1. 环境变量 `RESEND_API_KEY` + `MAIL_FROM` / `MAIL_REPLY_TO` / `MAIL_SITE`；
2. 多站点共享配置 `$LILYCO_MAIL_CONFIG` → `/etc/lilyco/mail.json` →
   `~/.config/lilyco-mail/mail.json`（谁存在读谁）；
3. 老的 `{pay_config_dir}/resend.json`。

共享配置文件形如：

```json
{
  "provider": "resend",
  "api_key": "re_xxx",
  "base_url": "https://api.resend.com/emails",
  "default_from": "no-reply@mail.lilyco42.top",
  "default_reply_to": "support@lilyco42.top",
  "sites": {
    "lain42.top":   { "from_name": "lain42",   "from": "no-reply@mail.lilyco42.top", "reply_to": "support@lilyco42.top" },
    "lilyco42.top": { "from_name": "lilyco42", "from": "no-reply@mail.lilyco42.top" },
    "lycobrain.top":{ "from_name": "lycobrain","from": "no-reply@mail.lilyco42.top" },
    "moji":         { "from_name": "墨页",     "from": "no-reply@mail.lilyco42.top" },
    "*":            { "from_name": "lilyco42", "from": "no-reply@mail.lilyco42.top" }
  }
}
```

站点键由 `MAIL_SITE` 选择（缺省 `lain42.top`），命中不到回落到 `*`。
一把密钥、一个已验证发件域，多站点只改 `MAIL_SITE`。

### 新增/变更

- `GET /studio/api/email/status`：返回 `configured` / `key_ok` / `from` / `reply_to` /
  `site` / `source` / `shared_config`，**不回显密钥**，用于多站点接入自查。
- 占位符密钥（`re_PLACEHOLDER`、长度 <16）视为不可用：`issue_code` 直接降级为
  「写日志 + `delivered=false`」，不会向外谎报已发送，也不会真的打 Resend。
- `scripts/setup-mail-config.sh`：生成/校验共享配置。
  `RESEND_API_KEY=re_xxx scripts/setup-mail-config.sh --force` 一条命令写入 600 权限文件；
  `--check` 打印当前解析到的站点与发件人。

### 实测

| 场景 | 结果 |
| --- | --- |
| `~/.config/lilyco-mail/mail.json` 存在 + `MAIL_SITE` 缺省 | `site=lain42.top`，`from="lain42 <no-reply@mail.lilyco42.top>"`，`source=shared:…` |
| `MAIL_SITE=moji` | `site=moji`，`from="墨页 <no-reply@mail.lilyco42.top>"` |
| api_key 为占位符 | `configured=false`、`key_ok=false`；发码返回 `delivered=false`，日志 `[email] 未配置可用的 Resend 密钥 … code=214571` |
| 环境变量优先 | `RESEND_API_KEY` 存在时 `source=env`，忽略共享文件 |

---

## 7. 实际采用通道：自建 mail-gw 网关（2026-12-09）

Resend 那条路走不通——`MOJI_RESEND_API_KEY` 是 Cloudflare secret，本地和生产机都读不到。
于是用 Cloudflare **Email Sending**（`send_email` binding）自建了一个发信网关
`~/code/lilyco/mail-gw`，`provider = "cloudflare"`。

### 链路

```
lain42-portal (Rust/ureq)
  → POST https://dl.lilyco42.top/mailgw/send   (HMAC-SHA256 + 5 分钟时间窗)
    → Worker mail-gw  (send_email binding, unrestricted)
      → Cloudflare Email Sending, 发件域 send.lilyco42.top
        → 收件箱
```

### 关键事实

| 项 | 值 |
| --- | --- |
| 发件域 | `send.lilyco42.top`（`wrangler email sending enable` 建，tag `5907d091…`） |
| DKIM | selector `cf-bounce`，`cf-bounce._domainkey.send.lilyco42.top` |
| 退信域 | `cf-bounce.send.lilyco42.top`（MX 18/42/68 route1-3.mx.cloudflare.net） |
| DMARC | `_dmarc.send.lilyco42.top` = `v=DMARC1; p=reject;` |
| 网关地址 | `https://dl.lilyco42.top/mailgw/send`（`.../mailgw/health` 免鉴权） |
| 凭据 | HMAC 共享密钥 64 hex，存 `~/.config/lilyco-mail/mail.json` 的 `api_key` |
| 生产机 | `/root/.config/lilyco-mail/mail.json`（600，已就位） |

### 两个必须记住的坑

1. **workers.dev 国内不可达**：生产机把 `*.workers.dev` 解析到 `202.160.129.36`，
   v4/v6 都 `Network is unreachable`。所以路由改成路径级
   `dl.lilyco42.top/mailgw/*`——比 `dl.lilyco42.top/*` 更具体，不抢下载网关的路径。
2. **WAF 拦脚本 UA**：无 UA / `Python-urllib/3.13` 会被 `dl.lilyco42.top` 的规则
   403（`error code: 1010`，返回 `text/plain`）。Rust 侧固定发
   `User-Agent: lain42-mailer/1.0`；用 curl/python 手测时也要显式带 UA。

### lain42 侧实现

`src/studio/email.rs`：

- `provider == "cloudflare"` 时走 `send_via_gateway()`：`serde_json::to_string` 先序列化，
  对 `"{ts}.{body}"` 做 `ring::hmac` HMAC-SHA256 出 hex，签名字节与请求体字节严格一致。
- 成功判据是网关返回 `{"ok":true,"id":"<…@send.lilyco42.top>"}`；失败透传
  `{"error": …}`，由 `spawn_send` 打日志，不影响注册响应。
- `delivered` 字段现在真实反映通道状态：`cloudflare` 通道下 `key_ok()` 为真即 `true`。

### 实测（2026-12-09）

| 场景 | 结果 |
| --- | --- |
| `GET /mailgw/health`（本机 / 生产机） | 均 200，`provider=cloudflare-email-sending` |
| `wrangler email sending send --from no-reply@send.lilyco42.top` | 首次 `sending_not_ready (10206)`，等 1 分钟后 `Queued for: …@163.com` |
| 网关签名发送（curl） | `{"ok":true,"id":"<3M0fnXDJYa3c7btpxoC0F3Nad1IbfU6cVFWD@send.lilyco42.top>"}` |
| 无签名 | 401 `missing signature` |
| 伪造 `from: no-reply@gmail.com` | 400 `from must be *@send.lilyco42.top` |
| 生产机 8.153.102.122 经 `dl.lilyco42.top/mailgw` | `{"ok":true,"id":"<05bgyxZSMM1Vngy8X3ppb2LE3asrVShJlQt0@…>"}` |
| lain42 `POST /studio/api/email/code`（真实 163 邮箱） | `delivered:true`，`message=验证码已发送，请查收邮箱` |
| 注册带码 → 登录 → `/me` | `email_verified: true`（跨通道验证：码摘要只与 license_secret 有关） |

### 运维命令

```bash
# 改/轮换网关密钥
printf '%s' "$(openssl rand -hex 32)" | npx wrangler secret put GW_SECRET --cwd ~/code/lilyco/mail-gw
# 部署
npx wrangler deploy --cwd ~/code/lilyco/mail-gw
# 站点侧写配置
MAIL_GW_SECRET=xxx scripts/setup-mail-config.sh --cloudflare --force
# 自查
curl -s localhost:18099/studio/api/email/status
```
