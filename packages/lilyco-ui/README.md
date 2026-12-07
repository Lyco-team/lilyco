# `@lilyco/ui` — Lilyco Web 商业级 React + shadcn/ui 组件库

面向 `lain42.top`、`dev.lain42.top`、`moji.lilyco42.top` 与 `lilyco new --web` 脚手架的共享前端组件库：
- 基于 **React 19 + Tailwind CSS v4 + shadcn/ui Design Tokens**（零业务耦合、可直接组合 `vaul` Drawer / Radix Dialog / shadcn `Card` & `Button`）。
- 内置移动端四断点（`320 / 390 / 768 / 1440px`）零横向溢出与 `prefers-reduced-motion` 无障碍支持。

## 已抽离组件
- `MetallicPassCard`：X-Money 风格 3D 金属质感会员卡（`black` / `gold` / `silver` / `white` 四档，支持点击弹出收银台）。
- `EntitlementMatrix`：桌面端对比表 + 移动端堆叠卡片自适应权益矩阵。

## 使用示例
```tsx
import { MetallicPassCard, EntitlementMatrix } from "@lilyco/ui";

<MetallicPassCard
  tier="black"
  title="Ultra 高级会员"
  holder="DEDICATED RESIDENTIAL IP"
  cardNo="BPRO-8888-ULTR-2026"
  expiresText="¥120 / 月起"
  quotaText="1000 GB"
  actionLabel="立即开通"
  onClick={() => openCheckout("black")}
/>
```
