# Lain42 / Lilyco42 全站与 `lilyco` 框架生态统一规划

## 1. 域名与产品矩阵定位（消除割裂，单一事实源）

| 域名 | 定位 | 技术栈 / 部署 | 与会员体系关系 |
| :--- | :--- | :--- | :--- |
| **`lain42.top`**（目标正式主站） | 统一商业门户 + 会员与分销中心 + AI/VPN 控制台 | Rust `lain42-portal` + React 19 + Tailwind v4（由 `dev.lain42.top` 灰度切流） | 核心账户、双钱包、Plus/Pro/Ultra 会员与 91/82/64 分销账本 SSOT |
| **`dev.lain42.top`** | 预发 / 灰度验证环境 | 同主站代码，独立 `dev.db` 与 Pingap 边缘路由 | 新功能上线前真实环境端到端验收 |
| **`moji.lilyco42.top`** | 免费漫画与社区内容站 | Cloudflare Pages + Hono + D1/R2 + Resend | 作为 **Lain42 会员生态福利**，共享 Resend 邮件与中性灰设计系统 |
| **`lain42.top/lyco-music/`** | Lyco Music 无损音乐站（PWA） | 静态前端 + 音频代理 | 作为 **Lain42 会员生态福利**，桌面/手机端一键直达 |
| **`*.lilyco42.top`（扩展子站）** | 开发者工具 / 文档 / 开源展示 | 复用统一 Design Token + i18n + a11y 基底 | 统一接入 `lain42-portal` OAuth/Bearer 账户体系 |

## 2. 与 `lilyco` 框架生态的双向反哺设计

遵循 `/lyco_dev` 六大铁律（稳定性、可维护性、模块化、ROI、安全性、生态复用）：
1. **后端能力沉淀进 Workspace Crates**：
   - `lilyco-pay`：收拢支付宝、爱发电、Stripe、Creem、USDT 与未来企业支付宝单笔转账（自动分销打款）。
   - `lilyco-license`：统一 HMAC Token 签发/校验、离线授权验签与管理员 12h 会话签发。
   - **下一步建议抽离 `lilyco-notify`**（无重依赖 `ureq + rustls`）：把本次落地的 Resend 邮件验证码、密码重置、付款回执与优惠广播能力抽成共享 crate，供 `lain42-portal`、`lilyco-biz-core` 与 `lilyco` CLI 模板直接复用。
2. **前端能力沉淀进共享 Design System**：
   - 统一 `moji` 风格中性灰双主题 CSS Token（`--background` / `--rail` / `--card` / `--border`）。
   - 统一移动端 7 条硬线（底部 5 格 TabBar、`min-h-11` 触控热区、`16px` 防 iOS 缩放、`safe-area-inset-bottom`、四断点 `320/390/768/1440px` 零横向溢出）。
   - 统一 i18n（自动跟随浏览器语言 + 显式切换 `zh / en`）与无障碍基线（Skip Link、`aria-current`、Dialog `aria-modal` + `Esc` 关闭、`:focus-visible`）。
   - 统一 Vite `manualChunks` 拆分（`charts-vendor` / `icons-vendor` 按需加载，避免首屏大包）。

## 3. 邮件通知体系激活清单（对标 `moji.lilyco42.top`）
后端已内置 `email_notify.rs`（Resend HTTPS API，零 SMTP 依赖，75 秒防刷冷却，15 分钟有效期，最多 5 次尝试，防邮箱枚举）：
- 在 `lain42-dev` 的 `/etc/systemd/system/lain42-portal-dev.service.d/40-admin-users.conf` 补充两行环境变量并重启即可立即激活全套邮件能力：
  ```ini
  Environment=LAIN_RESEND_API_KEY=re_xxxxxxxxx
  Environment=LAIN_EMAIL_FROM="Lain42 Cloud <noreply@lilyco42.top>"
  ```
- 激活后自动解锁：
  1. 账户页自助绑定邮箱验证码（`/studio/api/account/email/send-code` + `/verify`）
  2. 登录页忘记密码邮箱重置（`/studio/api/password/send-reset` + `/reset`）
  3. 购买 VPN/会员后自动异步发送付款与开通回执
  4. 管理员群发优惠/活动通知（`POST /api/admin/notifications/broadcast`）
