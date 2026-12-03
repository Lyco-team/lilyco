import { useEffect, useState } from "react";
import {
  Activity,
  Copy,
  Download,
  ExternalLink,
  Globe,
  Terminal,
} from "lucide-react";
import { apiFetch, type MeResponse, type OfficialProxyAudit, type ProxyQualityReport } from "../lib/api";
import { Badge, Button, Card } from "../components/ui/primitives";
import { type CardTier, MembershipCard } from "../components/MembershipCard";
import { CardCheckoutDrawer } from "../components/CardCheckoutDrawer";

interface VpnPageProps {
  me: MeResponse | null;
  onRefreshMe: () => void;
  onNavigate: (tab: string) => void;
}

export function VpnPage({ me, onRefreshMe, onNavigate }: VpnPageProps) {
  const [quality, setQuality] = useState<ProxyQualityReport>();
  const [qualityError, setQualityError] = useState(false);
  const [audit, setAudit] = useState<OfficialProxyAudit | null>();
  const [copiedCmd, setCopiedCmd] = useState<string>("");
  const [cycle, setCycle] = useState<"month" | "quarter" | "year" | "3year">("month");
  const [guideScene, setGuideScene] = useState<"study" | "dev" | "game" | "pro">("dev");
  const [checkout, setCheckout] = useState<{ open: boolean; tier: CardTier; code?: string }>({
    open: false,
    tier: "gold",
  });

  const GUIDE_SCENES = {
    study: {
      label: "💬 日常查资料 / 轻度 AI",
      title: "推荐：¥6 基础月卡（40GB · 2 设备）",
      desc: "不到一杯奶茶钱，适合查文档、写论文、日常 ChatGPT/Claude 文字对话。",
      tier: "white" as CardTier,
      code: "proxy_6m",
      cta: "一键开通 ¥6 基础月卡",
    },
    dev: {
      label: "🚀 写代码 / AI / 1080P（80%首选）",
      title: "推荐：¥15 轻量极速月卡（100GB · 3 设备）",
      desc: "全量自建极速专线、纯净零打扰，Claude Code / GitHub / 油管 1080P 最具性价比主力档。",
      tier: "silver" as CardTier,
      code: "proxy_1m",
      cta: "一键开通 ¥15 主力月卡",
    },
    game: {
      label: "🎮 外服游戏加速 / 4K 影音",
      title: "推荐：¥30 标准极速月卡（220GB · 5 设备 · 12.7MB/s）",
      desc: "一份钱 = 网易 UU 游戏加速（¥30/月）+ 全套 AI/4K 专线二合一！Steam / Valorant / CS2 / VRChat 低延迟畅玩。",
      tier: "gold" as CardTier,
      code: "proxy_1m_220g",
      cta: "一键开通 ¥30 旗舰月卡",
    },
    pro: {
      label: "👑 Claude Pro / 商业防封独享 IP",
      title: "推荐：¥120 商业独享家宽 Pro（1000GB · 10 设备）",
      desc: "单人独享海外真实原生住宅静态 IP，绝不共享，高价值 Claude Pro/Max 与商业账号防封首选。",
      tier: "black" as CardTier,
      code: "proxy_pro_1m",
      cta: "一键定制 ¥120 独享家宽",
    },
  };
  const activeGuide = GUIDE_SCENES[guideScene];

  function openCheckout(tier: CardTier, code?: string) {
    setCheckout({ open: true, tier, code });
  }

  useEffect(() => {
    apiFetch<OfficialProxyAudit>("/api/proxy/official-audit").then(setAudit).catch(() => setAudit(null));
    apiFetch<ProxyQualityReport>("/api/proxy/quality")
      .then(setQuality)
      .catch(() => setQualityError(true));
  }, []);

  const copyText = (txt: string, key: string) => {
    navigator.clipboard.writeText(txt).catch(() => {});
    setCopiedCmd(key);
    setTimeout(() => setCopiedCmd(""), 1800);
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <Badge variant="emerald">LYCO Connect · 代理 + 游戏加速二合一</Badge>
          <h1 className="mt-2 text-2xl font-bold tracking-tight">高速代理专线与游戏加速指南</h1>
          <p className="mt-1 text-sm text-muted-foreground">
            精简为 4 档清晰套餐（¥6 / ¥15 / ¥30 / ¥120），内置 AnyTLS + VLESS Reality + Hy2 端口跳跃，自动测速容错。
          </p>
        </div>
        <Button variant="emerald" onClick={() => openCheckout(activeGuide.tier, activeGuide.code)}>
          {activeGuide.cta}
        </Button>
      </div>

      {/* 3 秒智能选档引导（解决用户“看不懂该买哪个档位”的痛点） */}
      <Card className="border-emerald-500/40 bg-emerald-500/[0.04] p-4 sm:p-5">
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-sm font-semibold">🧭 不知道买哪档？选一下你的主要用途，3 秒帮你配好：</span>
            <Badge variant="emerald">一份钱 = 代理 + 游戏加速</Badge>
          </div>
          <div className="flex flex-wrap gap-2">
            {(Object.keys(GUIDE_SCENES) as Array<keyof typeof GUIDE_SCENES>).map((k) => (
              <Button
                key={k}
                size="sm"
                variant={guideScene === k ? "emerald" : "outline"}
                onClick={() => setGuideScene(k)}
              >
                {GUIDE_SCENES[k].label}
              </Button>
            ))}
          </div>
          <div className="flex flex-col gap-3 rounded-lg border bg-background/80 p-3.5 sm:flex-row sm:items-center sm:justify-between">
            <div>
              <div className="text-sm font-bold text-foreground">{activeGuide.title}</div>
              <div className="mt-0.5 text-xs text-muted-foreground">{activeGuide.desc}</div>
            </div>
            <Button
              size="sm"
              variant="emerald"
              className="shrink-0"
              onClick={() => openCheckout(activeGuide.tier, activeGuide.code)}
            >
              {activeGuide.cta}
            </Button>
          </div>
        </div>
      </Card>

      {/* 4-Tier Interactive 3D Metallic Pass Showcase (点击任意卡片直接弹出收银台购买!) */}
      <div className="grid gap-3.5 sm:grid-cols-2 lg:grid-cols-4">
        <MembershipCard
          tier="black"
          title="黑金卡 · 独享家宽 Pro"
          holder="CLAUDE PRO DEDICATED"
          cardNo="BPRO-8888-CLDE-2026"
          expiresText="¥120 / 月起"
          quotaText="1000 GB"
          compact
          actionLabel="点击定制支付"
          onClick={() => openCheckout("black", "proxy_pro_1m")}
        />
        <MembershipCard
          tier="gold"
          title="尊享金卡 · 游戏+4K旗舰"
          holder="12.7MB/S ANYTLS + GAME"
          cardNo="PRXY-220G-GOLD-2026"
          expiresText="¥30 / 月起"
          quotaText="220 GB"
          compact
          actionLabel="点击立即开通"
          onClick={() => openCheckout("gold", "proxy_1m_220g")}
        />
        <MembershipCard
          tier="silver"
          title="极光银卡 · 轻量极速"
          holder="80% USER CHOICE"
          cardNo="PRXY-100G-SLVR-2026"
          expiresText="¥15 / 月起"
          quotaText="100 GB"
          compact
          actionLabel="点击立即开通"
          onClick={() => openCheckout("silver", "proxy_1m")}
        />
        <MembershipCard
          tier="white"
          title="云雾白卡 · 基础入门"
          holder="LAIN42 STARTER"
          cardNo="PRXY-BASE-PASS-2026"
          expiresText="¥6 / 月起"
          quotaText="40 GB"
          compact
          actionLabel="¥6 起立即开通"
          onClick={() => openCheckout("white", "proxy_6m")}
        />
      </div>

      <CardCheckoutDrawer
        open={checkout.open}
        tier={checkout.tier}
        initialCode={checkout.code}
        me={me}
        onClose={() => setCheckout((prev) => ({ ...prev, open: false }))}
        onRefreshMe={onRefreshMe}
        onNeedAuth={() => onNavigate("account")}
        onGoAccount={() => onNavigate("account")}
      />

      {/* Billing Cycle Switcher (按月 / 按季 / 按年 / 按三年) */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap gap-2">
          {(
            [
              ["month", "按月付费"],
              ["quarter", "按季续费 (9折省¥9)"],
              ["year", "按年续费 (8折省¥72)"],
              ["3year", "按三年尊享 (67折省¥360)"],
            ] as const
          ).map(([id, label]) => (
            <Button
              key={id}
              size="sm"
              variant={cycle === id ? "emerald" : "outline"}
              onClick={() => setCycle(id)}
            >
              {label}
            </Button>
          ))}
        </div>
        <span className="text-xs text-muted-foreground">
          类 GPT 阶梯规则：低价体验档限普通节点池并推送云枢自研新品；极速专线档独享 12.7MB/s 最高优先且纯净零打扰
        </span>
      </div>

      {/* Pricing Cards by Billing Cycle */}
      {cycle === "month" && (
        <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-4">
          <Card className="flex flex-col justify-between p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥6 基础入门月卡</span>
                <Badge variant="secondary">学生/轻度 AI</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥6</span>
                <span className="text-xs text-muted-foreground">/ 月（60 积分）</span>
              </div>
              <ul className="mt-3 space-y-1.5 text-xs text-muted-foreground">
                <li>• 40GB 流量 · 限 2 台设备</li>
                <li>• 常规稳定线路，查资料 / 写作业够用</li>
                <li>• 支持 ChatGPT / Claude 文字对话</li>
                <li>• 随时可补差价升级至极速专线</li>
              </ul>
            </div>
            <Button className="mt-4 w-full" variant="outline" onClick={() => openCheckout("white", "proxy_6m")}>
              选购 ¥6 基础档 (40GB)
            </Button>
          </Card>

          <Card className="flex flex-col justify-between border-sky-500/40 p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥15 轻量极速月卡</span>
                <Badge variant="emerald">80% 首选 · 纯净</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥15</span>
                <span className="text-xs text-muted-foreground">/ 月（150 积分）</span>
              </div>
              <ul className="mt-3 space-y-1.5 text-xs text-muted-foreground">
                <li>• 100GB 极速流量 · 3 台设备</li>
                <li>• 全量韩/美/澳/德/菲自建专线</li>
                <li>• 支持 AnyTLS + Hy2 端口跳跃</li>
                <li>• 写代码 / 油管 1080P · 纯净零打扰</li>
              </ul>
            </div>
            <Button className="mt-4 w-full" variant="outline" onClick={() => openCheckout("silver", "proxy_1m")}>
              选购 ¥15 主力档 (100GB)
            </Button>
          </Card>

          <Card className="flex flex-col justify-between border-emerald-500/60 bg-emerald-500/[0.04] p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥30 游戏+4K 旗舰月卡</span>
                <Badge variant="emerald">比 UU 更划算</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥30</span>
                <span className="text-xs text-muted-foreground">/ 月（300 积分）</span>
              </div>
              <ul className="mt-3 space-y-1.5 text-xs text-muted-foreground">
                <li>• 220GB 大流量 · 5 台设备 · 12.7MB/s</li>
                <li>• Steam/Valorant/CS2/VRChat 游戏加速</li>
                <li>• 4K 流媒体 / Claude Code 满速优先</li>
                <li>• 一份钱替代 ¥30 游戏加速器 + 专线</li>
              </ul>
            </div>
            <Button className="mt-4 w-full" variant="emerald" onClick={() => openCheckout("gold", "proxy_1m_220g")}>
              推荐：选购 ¥30 旗舰档 (220GB)
            </Button>
          </Card>

          <Card className="flex flex-col justify-between border-amber-500/60 bg-amber-500/[0.04] p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">👑 独享家宽 Pro 月卡</span>
                <Badge variant="amber">单人独享 IP</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥120</span>
                <span className="text-xs text-muted-foreground">/ 月（1200 积分）</span>
              </div>
              <ul className="mt-3 space-y-1.5 text-xs text-muted-foreground">
                <li>• 1000GB 独享流量 · 10 台设备</li>
                <li>• 海外真实原生住宅静态 IP（绝不共享）</li>
                <li>• Claude Pro/Max & 商业账号防封专用</li>
                <li>• 1 对 1 专属交付与工单直通</li>
              </ul>
            </div>
            <Button className="mt-4 w-full" variant="outline" onClick={() => openCheckout("black", "proxy_pro_1m")}>
              定制 ¥120 独享家宽
            </Button>
          </Card>
        </div>
      )}

      {cycle === "quarter" && (
        <div className="grid gap-4 md:grid-cols-3">
          <Card className="flex flex-col justify-between p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥15 轻量极速 · 季卡（9 折）</span>
                <Badge variant="secondary">300GB / 90 天</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥40.5</span>
                <span className="text-xs text-muted-foreground">/ 季（折合 ¥13.5/月）</span>
              </div>
              <p className="mt-2 text-xs text-muted-foreground">
                每月 100GB 全量自建极速专线（共 300GB），3 台设备，纯净零打扰。
              </p>
            </div>
            <Button className="mt-4 w-full" variant="outline" onClick={() => openCheckout("silver", "proxy_15_3m")}>
              选购轻量季卡 (¥40.5)
            </Button>
          </Card>

          <Card className="flex flex-col justify-between border-emerald-500/50 bg-emerald-500/[0.03] p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥30 游戏+4K 旗舰 · 季卡（9 折）</span>
                <Badge variant="emerald">660GB / 90 天</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥81</span>
                <span className="text-xs text-muted-foreground">/ 季（折合 ¥27/月 · 省 ¥9）</span>
              </div>
              <p className="mt-2 text-xs text-muted-foreground">
                每月 220GB 标准极速专线（共 660GB），5 台设备，韩国 12.7MB/s AnyTLS 最高优先供应，纯净零打扰。
              </p>
            </div>
            <Button className="mt-4 w-full" variant="emerald" onClick={() => openCheckout("gold", "proxy_3m")}>
              选购旗舰季卡 (¥81)
            </Button>
          </Card>

          <Card className="flex flex-col justify-between border-amber-500/60 bg-amber-500/[0.04] p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">👑 商业独享家宽 Pro · 季卡</span>
                <Badge variant="amber">独享 IP · 省 ¥36</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥324</span>
                <span className="text-xs text-muted-foreground">/ 季（折合 ¥108/月）</span>
              </div>
              <p className="mt-2 text-xs text-muted-foreground">
                单人独享原生住宅家宽静态 IP，Claude Pro/Max 零风控专用，3000GB / 90 天，1 对 1 定制交付。
              </p>
            </div>
            <Button className="mt-4 w-full" variant="emerald" onClick={() => openCheckout("black", "proxy_pro_3m")}>
              开通独享家宽季卡 (¥324)
            </Button>
          </Card>
        </div>
      )}

      {cycle === "year" && (
        <div className="grid gap-4 md:grid-cols-3">
          <Card className="flex flex-col justify-between p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">基础对话年卡（8 折）</span>
                <Badge variant="secondary">480GB · 省 ¥14</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥58</span>
                <span className="text-xs text-muted-foreground">/ 年（折 ¥4.8/月）</span>
              </div>
              <p className="mt-2 text-xs text-muted-foreground">
                全年 480GB，限 2 台设备，常规稳定基础线路，适合日常查资料与轻度 AI 对话。
              </p>
            </div>
            <Button className="mt-4 w-full" variant="outline" onClick={() => openCheckout("white", "proxy_1y_140g")}>
              选购 ¥58 基础年卡
            </Button>
          </Card>

          <Card className="flex flex-col justify-between p-5 border-emerald-500/40">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥15 轻量极速年卡（8 折）</span>
                <Badge variant="emerald">1200GB · 省 ¥36</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥144</span>
                <span className="text-xs text-muted-foreground">/ 年（折 ¥12/月）</span>
              </div>
              <p className="mt-2 text-xs text-muted-foreground">
                全年 1200GB（100GB/月），3 台设备，全量自建极速专线，高优先供应，纯净零打扰。
              </p>
            </div>
            <Button className="mt-4 w-full" variant="outline" onClick={() => openCheckout("silver", "proxy_15_1y")}>
              选购 ¥144 轻量年卡
            </Button>
          </Card>

          <Card className="flex flex-col justify-between border-emerald-500/60 bg-emerald-500/[0.04] p-5">
            <div>
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">¥30 游戏+4K 旗舰年卡（8 折）</span>
                <Badge variant="amber">2640GB · 省 ¥72</Badge>
              </div>
              <div className="mt-3 flex items-baseline gap-1">
                <span className="text-3xl font-bold">¥288</span>
                <span className="text-xs text-muted-foreground">/ 年（折 ¥24/月）</span>
              </div>
              <p className="mt-2 text-xs text-muted-foreground">
                全年 2640GB（220GB/月），5 台设备，韩国 12.7MB/s AnyTLS 最高优先 + 纯净零打扰。
              </p>
            </div>
            <Button className="mt-4 w-full" variant="emerald" onClick={() => openCheckout("gold", "proxy_1y")}>
              选购 ¥288 旗舰年卡
            </Button>
          </Card>
        </div>
      )}

      {cycle === "3year" && (
        <div className="grid gap-4 lg:grid-cols-2">
          <Card className="border-emerald-500/50 bg-emerald-500/[0.04] p-6 flex flex-col justify-between space-y-4">
            <div className="space-y-2">
              <div className="flex flex-wrap items-center gap-2">
                <Badge variant="emerald">极速专线 · 三年 67 折立省 ¥360</Badge>
                <Badge variant="outline">折合仅 ¥20 / 月</Badge>
              </div>
              <h2 className="text-lg font-bold">标准极速专线 · 三年尊享卡（7,920 GB）</h2>
              <p className="text-xs text-muted-foreground">
                每月 220GB 满血极速专线，8 台设备，韩国 12.7MB/s AnyTLS 最高优先级、新节点免费自动扩容、全站纯净零打扰。
              </p>
            </div>
            <div className="flex items-end justify-between border-t pt-4">
              <div>
                <span className="text-3xl font-bold">¥720</span>
                <span className="ml-2 text-xs line-through text-muted-foreground">¥1,080</span>
              </div>
              <Button variant="emerald" onClick={() => onNavigate("shop")}>
                开通三年标准卡 (¥720)
              </Button>
            </div>
          </Card>

          <Card className="border-amber-500/60 bg-gradient-to-br from-amber-500/[0.08] to-orange-500/[0.04] p-6 flex flex-col justify-between space-y-4">
            <div className="space-y-2">
              <div className="flex flex-wrap items-center gap-2">
                <Badge variant="amber">👑 商业独享家宽 Pro · 三年 67 折省 ¥1,440</Badge>
                <Badge variant="outline">折合仅 ¥80 / 月</Badge>
              </div>
              <h2 className="text-lg font-bold">商业独享家宽 IP · 三年旗舰定制（36,000 GB）</h2>
              <p className="text-xs text-muted-foreground">
                单人独享海外真实家庭宽带原生静态 IP（绝不共享），专为 Claude Pro/Max、ChatGPT Pro 与海外商业账号防封定制，支持免费定制地区与专属协议。
              </p>
            </div>
            <div className="flex items-end justify-between border-t pt-4">
              <div>
                <span className="text-3xl font-bold">¥2,880</span>
                <span className="ml-2 text-xs line-through text-muted-foreground">¥4,320</span>
              </div>
              <Button variant="emerald" onClick={() => onNavigate("shop")}>
                开通三年独享家宽 (¥2,880)
              </Button>
            </div>
          </Card>
        </div>
      )}

      {/* Flagship GPT-Pro-Style Dedicated Residential IP Banner (Always Visible!) */}
      <Card className="border-amber-500/60 bg-gradient-to-r from-amber-500/[0.08] via-orange-500/[0.05] to-emerald-500/[0.05] p-6">
        <div className="flex flex-col gap-5 lg:flex-row lg:items-center lg:justify-between">
          <div className="space-y-2 max-w-2xl">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant="amber">👑 PRO 旗舰定制 · 类 GPT Pro 500x 级定位</Badge>
              <Badge variant="emerald">单人独享原生家庭宽带 IP</Badge>
              <Badge variant="outline">Claude 订阅专用防封</Badge>
            </div>
            <h2 className="text-xl font-bold tracking-tight">
              商业专用独享 · 家庭宽带（家宽）独享 IP 定制服务
            </h2>
            <p className="text-sm text-muted-foreground leading-relaxed">
              告别共享机场 IP 导致的 Claude 封号、ChatGPT 降智与人机验证！为您 1 对 1 独立分配海外真实住宅家庭宽带静态 IP，<strong>仅供您个人独享使用</strong>，纯净零污染、超低风控分，专为 <strong>Claude Pro / Max 订阅、ChatGPT Pro、Cursor、海外支付与商业工作流</strong> 打造。
            </p>
            <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground pt-1">
              <span>✓ 1,000 GB / 月 · 10 台设备</span>
              <span>✓ 单人独享原生家宽静态 IP</span>
              <span>✓ 按需定制地区 / 专属 AnyTLS 节点</span>
              <span>✓ 1 对 1 专属技术交付与售后</span>
            </div>
          </div>

          <div className="shrink-0 space-y-2.5 lg:text-right border-t lg:border-t-0 pt-4 lg:pt-0">
            <div>
              <span className="text-3xl font-bold text-amber-600 dark:text-amber-400">¥120</span>
              <span className="text-xs text-muted-foreground"> / 月（季 ¥324 · 年 ¥1,152 · 三年 ¥2,880）</span>
            </div>
            <div className="flex flex-wrap gap-2 lg:justify-end">
              <Button variant="emerald" onClick={() => openCheckout("black", "proxy_pro_1m")}>
                立即定制独享家宽 IP
              </Button>
              <Button variant="outline" onClick={() => onNavigate("account")}>
                提交定制需求工单
              </Button>
            </div>
          </div>
        </div>
      </Card>

      {/* Clash Verge Rev Free Download Alert */}
      <Card className="border-amber-500/30 bg-amber-500/[0.04] p-5">
        <div className="flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
          <div className="space-y-1">
            <div className="flex items-center gap-2 text-sm font-semibold">
              <Download className="h-4 w-4 text-amber-500" />
              强烈建议升级客户端至 Clash Verge Rev v2.5.10+（免费下载）
            </div>
            <p className="text-xs text-muted-foreground">
              新版 Mihomo 内核原生支持韩国 <b>AnyTLS（峰值 12.7 MB/s）</b> 与美国西雅图{" "}
              <b>Hysteria2 端口跳跃</b>。更新后在订阅页点击刷新即可体验全速。
            </p>
          </div>
          <div className="flex flex-wrap gap-2">
            <a
              href="https://pan.quark.cn/s/6d35f67343ba"
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex h-8 items-center gap-1.5 rounded-md bg-emerald-600 px-3 text-xs font-medium text-white hover:bg-emerald-700"
            >
              夸克网盘免费下载 <ExternalLink className="h-3.5 w-3.5" />
            </a>
            <a
              href="https://dl.lilyco42.top/d/clash-verge-rev"
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex h-8 items-center gap-1.5 rounded-md border border-input bg-background px-3 text-xs font-medium hover:bg-accent"
            >
              Wrangler 加速下载 <ExternalLink className="h-3.5 w-3.5" />
            </a>
            <a
              href="https://github.com/clash-verge-rev/clash-verge-rev/releases/latest"
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex h-8 items-center gap-1.5 rounded-md border border-input bg-background px-3 text-xs font-medium hover:bg-accent"
            >
              GitHub 官方 Release <ExternalLink className="h-3.5 w-3.5" />
            </a>
          </div>
        </div>
      </Card>

      <Card className="p-4 md:p-5 space-y-3">
        <h2 className="flex items-center gap-2 text-sm font-semibold">
          <Activity className="h-4 w-4" aria-hidden="true" /> 主站代理节点状态
        </h2>
        <p className="text-sm text-muted-foreground">
          {quality ? `${quality.source} · ${quality.stale ? "上次检测结果" : "网关连通性检测"}${quality.tested_at ? " · " + quality.tested_at : ""}` : qualityError ? "主站节点监测暂时不可用" : "正在读取检测结果…"}
        </p>
        {quality && quality.nodes.length === 0 && <p className="text-sm text-muted-foreground">暂无节点检测结果</p>}
        {quality && quality.nodes.length > 0 && (
          <ul className="grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
            {quality.nodes.map((node, index) => (
              <li key={node.name + index} className="min-w-0 rounded-lg border p-3 space-y-1">
                <div className="font-medium text-sm break-words">{node.name}</div>
                <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                  <span>{node.protocol}</span>
                  <span>{node.latency_ms != null ? node.latency_ms.toFixed(0) + " ms" : "延迟未知"}</span>
                  <Badge variant={node.state === "reachable" ? "emerald" : "outline"}>
                    {node.state === "reachable" ? "可达" : node.state === "unreachable" ? "不可达" : "未核实"}
                  </Badge>
                </div>
              </li>
            ))}
          </ul>
        )}
        <details className="rounded-lg border px-3">
          <summary className="min-h-11 cursor-pointer py-3 text-sm font-medium">主站 HTTPS 审核</summary>
          <p className="pb-3 text-sm text-muted-foreground">{audit ? `lain42.top · ${new Date(audit.checked_unix * 1000).toLocaleString("zh-CN")} · ${audit.rows.filter((row) => row.state === "approved").length} / ${audit.rows.length} 通过` : audit === null ? "暂无有效审核快照" : "正在读取审核结果…"}</p>
          {audit && <ul className="grid gap-2 pb-3 sm:grid-cols-2 xl:grid-cols-3">
            {audit.rows.map((row, index) => <li className="flex flex-wrap items-center gap-2 rounded-md border p-2 text-sm" key={`${row.region}-${row.protocol}-${index}`}>
              <span>{row.region} · {row.protocol.toUpperCase()}</span>
              <Badge variant={row.state === "approved" ? "emerald" : "outline"}>
                {row.state === "approved" ? "通过" : row.state === "slow" ? "超出时限" : "HTTPS 失败"}
              </Badge>
              {row.elapsed_ms != null && <span className="text-muted-foreground">{row.elapsed_ms} ms</span>}
            </li>)}
          </ul>}
        </details>
        <a className="inline-flex min-h-11 items-center gap-1 text-sm underline" href="https://lain42.top/sub/">
          主站已有订阅请在原站管理 <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
        </a>
      </Card>

      {/* Multi-Platform Tutorial + VPS Deploy */}
      <div className="grid gap-4 md:grid-cols-2">
        <Card className="p-5 space-y-3">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <Globe className="h-4 w-4 text-emerald-500" />
            全平台客户端导入教程（三步连通）
          </div>
          <ol className="list-decimal space-y-2 pl-4 text-xs leading-relaxed text-muted-foreground">
            <li>
              <b className="text-foreground">桌面端（Clash Verge Rev）</b>：登录「我的账户」复制
              Clash 订阅链接 → 打开客户端「订阅」粘贴导入 → 「代理」保持{" "}
              <code>🆕 自建专线 · 自动测速</code> → 开启「系统代理」（终端/游戏可开 TUN）。
            </li>
            <li>
              <b className="text-foreground">iOS（Karing / Shadowrocket）</b>：复制通用订阅链接 →
              配置 → 添加远程配置 → 更新并连接。
            </li>
            <li>
              <b className="text-foreground">Android（FlClash）</b>：导入 Clash 订阅链接即可；校园网屏蔽
              UDP 时可切换至 <code>🏫 校园网友好 · 443/TCP</code>。
            </li>
          </ol>
        </Card>

        <Card className="p-5 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2 text-sm font-semibold">
              <Terminal className="h-4 w-4 text-blue-500" />
              运维：一键部署新 VPS（sh.lain42.top 大陆加速）
            </div>
            <a
              href="https://github.com/lilyco-42/lain42-node-deploy/blob/main/GUIDELINE.md"
              target="_blank"
              rel="noopener noreferrer"
              className="text-xs text-emerald-600 hover:underline dark:text-emerald-400"
            >
              GitHub Guideline ↗
            </a>
          </div>
          <div className="space-y-2">
            {[
              { key: "install", label: "一键五协议部署 + BBR/64MB 调优 + Hy2 端口跳跃", cmd: "curl -fsSL https://sh.lain42.top | bash" },
              { key: "yg", label: "拉起 sing-box-yg 交互菜单（大陆加速）", cmd: "curl -fsSL https://sh.lain42.top/sb.sh | bash" },
            ].map((item) => (
              <div key={item.key} className="rounded-md border bg-muted/40 p-2.5">
                <div className="mb-1 text-[11px] text-muted-foreground">{item.label}</div>
                <div className="flex items-center justify-between gap-2">
                  <code className="truncate font-mono text-xs">{item.cmd}</code>
                  <Button
                    size="sm"
                    variant="ghost"
                    className="h-7 px-2"
                    onClick={() => copyText(item.cmd, item.key)}
                  >
                    <Copy className="h-3.5 w-3.5" />
                    {copiedCmd === item.key ? "已复制" : "复制"}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        </Card>
      </div>
    </div>
  );
}
