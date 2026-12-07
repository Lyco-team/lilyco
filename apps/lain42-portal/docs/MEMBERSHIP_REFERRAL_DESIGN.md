# Lain42 会员体系、VPN 邀请裂变分销与移动端响应式重构设计

## 目标（Goal）
1. **会员体系与生态福利**：建立 Plus / Pro / Ultra 三级会员体系，明确整合 **Moji 免费漫画（`moji.lilyco42.top`）**、**Lyco Music 无损音乐（`lain42.top/lyco-music/`）**、极速专线、免费下载库与 AI 模型中转。
2. **VPN 邀请裂变分销（64 / 82 / 91 分成）**：
   - Plus 会员订单：**91 分成**（平台 90% / 推广员 10%，`commission_bps = 1000`）
   - Pro 会员订单：**82 分成**（平台 80% / 推广员 20%，`commission_bps = 2000`）
   - Ultra 高级会员订单：**64 分成**（平台 60% / 推广员 40%，`commission_bps = 4000`）
3. **UI 统一与移动端响应式升级**：对标 `moji.lilyco42.top` 的克制中性灰视觉语言，重构侧边栏分组与移动端固定底部 TabBar + 「更多」底部抽屉，确保 `320px / 390px / 768px / 1440px` 四断点零横向溢出。

## 实现原理（Design & Why）
- **配置外部化（TOML）**：`config/membership_referral.toml` 定义全部会员等级、商品映射、分成基点、生态福利与提现阈值，支持通过 `LAIN_MEMBERSHIP_CONFIG` 运行时覆盖，并内置 `include_str!` 优雅回退。
- **精确整数分润与防刷**：
  - 所有佣金与提现金额使用整数分（`*_cents`）与基点（`10000 = 100%`）计算，消除浮点误差。
  - 严格遵守双钱包风控：仅对实付不可复制商品（`proxy_*` / `vpn_*`）结算佣金，赠送积分不产生返佣。
  - 按 `order_no` 唯一约束保证幂等结算；绑定推荐人校验禁止自推、禁止循环推荐、禁止重复改绑。
- **前后端强类型解耦**：
  - 后端新增 `/api/membership/plans`、`/api/referral/me`、`/api/referral/bind`、`/api/referral/payout`、`/api/admin/referrals`、`/api/admin/referrals/payout-status`（全部 `#[serde(deny_unknown_fields)]`）。
  - 注册接口 `/studio/api/register` 支持可选 `invite_code`，前端自动捕获 URL `?ref=CODE` 并持久化至注册表单。
  - 前端新增 `MembershipPage` 与后台 `AdminReferralsTab`，并与 `App.tsx` 底部 TabBar + `index.css` 中性灰双主题打通。
