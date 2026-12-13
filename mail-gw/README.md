# mail-gw —— 全站共享发信网关

Cloudflare Worker，用 **Email Sending**（`send_email` 绑定）把「发信」封成一个带 HMAC
鉴权的内部 HTTP 接口。任何站点（lain42、lycobrain、moji…）只拿一个共享密钥就能发信，
不需要 Resend key，也不需要在每台机器上配 SMTP。

## 为什么不用 Resend / workers.dev

- `mail.lilyco42.top` 在 Resend 验证过，但密钥 `MOJI_RESEND_API_KEY` 是 Cloudflare
  secret，本地和生产机都读不到；再买/再建账号没有意义。
- `*.workers.dev` 在国内被封：生产机（8.153.102.122）把它解析到 `202.160.129.36`，
  IPv4/IPv6 都连不上。所以网关挂在**已经可达**的 Cloudflare 主机名上。

## 路由

```
dl.lilyco42.top/mailgw/*  ->  mail-gw
dl.lilyco42.top/*         ->  lain42-dl-gate（原样保留）
```

路径级路由比 `/*` 更具体，只会截走 `/mailgw/*`，不影响下载网关。
`mailgw.lilyco42.top` 暂时没建——当前 OAuth token 没有 `dns:write` 权限。

## 接口

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/mailgw/health` | `{ok, from, domain, provider}`，不需要鉴权 |
| POST | `/mailgw/send` | 发信，需 HMAC 签名 |

请求体：

```json
{ "to": "a@b.com", "subject": "标题", "text": "纯文本", "html": "<p>富文本</p>",
  "from": "lain42 <no-reply@send.lilyco42.top>", "reply_to": "support@lilyco42.top" }
```

签名：`HMAC-SHA256(GW_SECRET, "<unix_ts>.<原始body字节>")` → hex，放进
`x-lilyco-ts` / `x-lilyco-sig`；时间窗 ±300 秒。`from` 只允许 `*@send.lilyco42.top`。

## 坑

- **WAF 会拦脚本 UA**：`dl.lilyco42.top` 上的规则把 `Python-urllib/*` 直接 403
  （`error code: 1010`）。调用方必须显式带 UA（Rust 侧写死 `lain42-mailer/1.0`）。
- TOML 顺序：`[[send_email]]` 必须放在文件最后一个表之前，否则 `workers_dev` /
  `routes` 会被并进 `send_email` 表里，wrangler 报
  `Unexpected fields found in send_email[0]`，路由不生效、只剩 workers.dev。
- 路径前缀要自己剥：路由是 `/mailgw/*`，所以 worker 里先
  `pathname.replace(/^\/mailgw(?=\/|$)/, "")` 再匹配。

## 部署 / 轮换

```bash
# 首次：写共享密钥（64 hex）
printf '%s' "$(openssl rand -hex 32)" > .gw_secret && chmod 600 .gw_secret
printf '%s' "$(cat .gw_secret)" | npx wrangler secret put GW_SECRET --cwd ~/code/lilyco/mail-gw
npx wrangler deploy --cwd ~/code/lilyco/mail-gw

# 轮换：重新生成 .gw_secret → secret put → deploy 不需要；
# 然后更新各站点 ~/.config/lilyco-mail/mail.json 里的 api_key 并重启服务
```

发件域准备（一次性）：

```bash
npx wrangler email sending enable send.lilyco42.top --zone-id ad2abb6318590435938c1d321f9d7a8a
```

会生成 `cf-bounce.send` 的 MX/SPF、`cf-bounce._domainkey.send` 的 DKIM 和
`_dmarc.send`（p=reject）。启用后立刻 `wrangler email sending send --from no-reply@send.lilyco42.top …`
可能返回 `email.sending_not_ready (10206)`，等 1~2 分钟再发即可。

## 验证

```bash
curl -s https://dl.lilyco42.top/mailgw/health
# 生产机同一条命令也应 200（这是 workers.dev 被封后的可达性判据）
```
