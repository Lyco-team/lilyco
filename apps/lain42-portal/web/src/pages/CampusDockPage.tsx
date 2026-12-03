import { useMemo, useState } from "react";
import {
  Check,
  CheckCircle2,
  Copy,
  Database,
  ExternalLink,
  Plug,
  Sparkles,
  Zap,
} from "lucide-react";
import { apiFetch, type MeResponse } from "../lib/api";
import {
  CARD_PRESETS,
  type CardPreset,
  type PresetCategory,
} from "../lib/cardPresets";
import { Badge, Button, Card } from "../components/ui/primitives";
import { inferCardTier, MembershipCard, productDisplayTitle } from "../components/MembershipCard";
import { FlippablePassCard } from "../components/FlippablePassCard";

interface CampusDockPageProps {
  me: MeResponse | null;
  onRefreshMe: () => void;
  onNeedAuth: () => void;
}

const CATEGORIES: { id: PresetCategory; label: string }[] = [
  { id: "all", label: "全部预制卡" },
  { id: "run", label: "校园跑" },
  { id: "qbank", label: "智能题库" },
  { id: "plugin", label: "作业帮 / 插件对接" },
  { id: "proxy", label: "校园学术代理" },
];

export function CampusDockPage({ me, onRefreshMe, onNeedAuth }: CampusDockPageProps) {
  const [cat, setCat] = useState<PresetCategory>("all");
  const [activePreset, setActivePreset] = useState<CardPreset>(CARD_PRESETS[2]); // default highlight plugin dock
  const [selectedOptIdx, setSelectedOptIdx] = useState<Record<string, number>>({});
  const [busyCode, setBusyCode] = useState("");
  const [feedback, setFeedback] = useState<{ ok: boolean; msg: string } | null>(null);
  const [copied, setCopied] = useState(false);

  const origin = typeof window !== "undefined" ? window.location.origin : "https://dev.lain42.top";

  const filtered = useMemo(
    () => (cat === "all" ? CARD_PRESETS : CARD_PRESETS.filter((p) => p.category === cat)),
    [cat],
  );

  // Find active campus/plugin entitlements owned by user
  const ownedCards = useMemo(() => {
    const list = me?.entitlements || [];
    return list.filter(
      (e) =>
        e.product.startsWith("paodou_") ||
        e.product.startsWith("campus_qbank") ||
        e.product.startsWith("zuoyebang_") ||
        e.product.startsWith("proxy_"),
    );
  }, [me]);

  const matchedKeyForActive = useMemo(() => {
    const codes = new Set(activePreset.options.map((o) => o.code));
    const found = ownedCards.find((e) => codes.has(e.product));
    return found?.license_key || "";
  }, [activePreset, ownedCards]);

  const handleBuy = async (preset: CardPreset) => {
    if (!me) {
      onNeedAuth();
      return;
    }
    const idx = selectedOptIdx[preset.id] || 0;
    const opt = preset.options[idx] || preset.options[0];
    setBusyCode(opt.code);
    setFeedback(null);
    try {
      const ref = `campus_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
      await apiFetch("/studio/api/points/purchase", {
        method: "POST",
        body: JSON.stringify({ product: opt.code, reference: ref }),
      });
      setActivePreset(preset);
      setFeedback({ ok: true, msg: `开通成功：「${preset.title} · ${opt.label}」已发放至我的卡片，授权码已自动填入下方对接配置！` });
      onRefreshMe();
    } catch (e) {
      setFeedback({ ok: false, msg: (e as Error).message });
    } finally {
      setBusyCode("");
    }
  };

  const dockConfig = activePreset.buildConfig(origin, matchedKeyForActive);

  return (
    <div className="space-y-6">
      {/* Header & Data Sync Transparency Banner */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-2">
            <h2 className="text-xl font-bold tracking-tight">校园卡片预制库 & 插件对接工作台</h2>
            <Badge variant="default">3D 金属卡预制类</Badge>
          </div>
          <p className="mt-1 text-sm text-muted-foreground">
            统一整合校园跑、智能题库、作业帮浏览器插件与校园学术代理，支持一键开通、翻卡取码与页面直连对接。
          </p>
        </div>
        <a
          href="/relay"
          className="inline-flex items-center gap-1.5 rounded-lg border border-border bg-card px-3.5 py-2 text-xs font-semibold hover:bg-accent"
        >
          <Sparkles className="h-3.5 w-3.5 text-primary" /> 打开 Lilyco AI Studio（22 模型）
          <ExternalLink className="h-3.5 w-3.5" />
        </a>
      </div>

      {/* Data / Order Sync Status Notice */}
      <Card className="border-amber-500/30 bg-amber-500/5 p-4">
        <div className="flex items-start gap-3">
          <Database className="mt-0.5 h-4 w-4 shrink-0 text-amber-500" />
          <div className="text-xs leading-relaxed text-muted-foreground">
            <span className="font-semibold text-foreground">数据与订单同步说明：</span>
            AI 中转站（<code className="rounded bg-muted px-1">/relay</code>）已实时对接主站{" "}
            <code className="rounded bg-muted px-1">lain42.top</code> 账号与积分；当前{" "}
            <code className="rounded bg-muted px-1">dev.lain42.top</code> 门户商城使用独立测试库（
            <code className="rounded bg-muted px-1">dev.db</code>），与主站生产订单库默认隔离，避免测试订单污染正式账本。正式上线合并时只需切换数据库连接即可无损同步。
          </div>
        </div>
      </Card>

      {feedback && (
        <div
          className={`rounded-xl border px-4 py-3 text-sm font-medium ${
            feedback.ok
              ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400"
              : "border-red-500/40 bg-red-500/10 text-red-600 dark:text-red-400"
          }`}
        >
          {feedback.msg}
        </div>
      )}

      {/* Owned Flippable Cards (if any) */}
      {ownedCards.length > 0 && (
        <div className="space-y-3">
          <div className="flex items-center justify-between">
            <h3 className="text-sm font-bold">我的已开通校园 / 插件卡片（点击卡片翻面复制授权码）</h3>
            <span className="text-xs text-muted-foreground">共 {ownedCards.length} 张生效中</span>
          </div>
          <div className="grid grid-cols-1 gap-5 md:grid-cols-2 xl:grid-cols-3">
            {ownedCards.slice(0, 6).map((ent) => (
              <FlippablePassCard
                key={ent.license_key}
                tier={inferCardTier(ent.product)}
                title={productDisplayTitle(ent.product)}
                holder={me?.username || "MEMBER"}
                licenseKey={ent.license_key}
                expiresText={ent.expires_at ? ent.expires_at.slice(0, 10) : "有效期内"}
                status={ent.status || "ACTIVE"}
                rawSubUrl={
                  ent.product.startsWith("proxy_")
                    ? `${origin}/studio/api/sub/${ent.license_key}/clash`
                    : `${origin}/studio/api/verify?license_key=${ent.license_key}`
                }
              />
            ))}
          </div>
        </div>
      )}

      {/* Category Filter */}
      <div className="flex flex-wrap gap-2">
        {CATEGORIES.map((c) => (
          <Button
            key={c.id}
            size="sm"
            variant={cat === c.id ? "default" : "outline"}
            onClick={() => setCat(c.id)}
          >
            {c.label}
          </Button>
        ))}
      </div>

      {/* 3D Metallic Preset Cards Grid */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        {filtered.map((preset) => {
          const optIdx = selectedOptIdx[preset.id] || 0;
          const opt = preset.options[optIdx] || preset.options[0];
          const isSelectedDock = activePreset.id === preset.id;
          return (
            <Card
              key={preset.id}
              className={`flex flex-col gap-4 p-5 transition-all ${
                isSelectedDock ? "ring-2 ring-primary/60" : ""
              }`}
            >
              <MembershipCard
                tier={preset.tier}
                title={preset.title}
                subtitle={preset.subtitle}
                cardNo={preset.cardNo}
                holder={me?.username || "LAIN42 MEMBER"}
                quotaText={preset.quotaBadge}
                expiresText={opt.durationText}
                priceText={`¥${opt.priceCny}`}
              />

              {/* Plan cycle switcher if multiple options */}
              {preset.options.length > 1 && (
                <div className="flex flex-wrap gap-2">
                  {preset.options.map((o, idx) => (
                    <button
                      key={o.code}
                      onClick={() => setSelectedOptIdx((prev) => ({ ...prev, [preset.id]: idx }))}
                      className={`rounded-lg border px-3 py-1.5 text-xs font-semibold transition-colors cursor-pointer ${
                        idx === optIdx
                          ? "border-primary bg-primary/10 text-primary"
                          : "border-border bg-muted/40 text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      {o.label} · ¥{o.priceCny}
                      {o.badge ? ` (${o.badge})` : ""}
                    </button>
                  ))}
                </div>
              )}

              <ul className="space-y-1.5 text-xs text-muted-foreground">
                {preset.highlights.map((h) => (
                  <li key={h} className="flex items-start gap-2">
                    <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-500" />
                    <span>{h}</span>
                  </li>
                ))}
              </ul>

              <div className="mt-auto flex flex-wrap items-center gap-2 pt-2">
                <Button
                  className="flex-1"
                  disabled={busyCode === opt.code}
                  onClick={() => handleBuy(preset)}
                >
                  <Zap className="mr-1.5 h-3.5 w-3.5" />
                  {busyCode === opt.code
                    ? "开通中..."
                    : `立即开通（${opt.pointsPrice} 积分 / ¥${opt.priceCny}）`}
                </Button>
                <Button
                  variant={isSelectedDock ? "secondary" : "outline"}
                  onClick={() => setActivePreset(preset)}
                >
                  <Plug className="mr-1.5 h-3.5 w-3.5" /> 页面对接配置
                </Button>
              </div>
            </Card>
          );
        })}
      </div>

      {/* Dedicated Integration / Plugin Dock Panel */}
      <Card className="p-6">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border pb-4">
          <div>
            <div className="flex items-center gap-2">
              <Plug className="h-4 w-4 text-primary" />
              <h3 className="text-base font-bold">{activePreset.dockTitle}</h3>
              {matchedKeyForActive ? (
                <Badge variant="default">已自动填入您的生效授权码</Badge>
              ) : (
                <Badge variant="outline">预览模式 · 开通后自动填入授权码</Badge>
              )}
            </div>
            <p className="mt-1 text-xs text-muted-foreground">
              支持浏览器扩展（作业帮 / 网课助手）、油猴脚本与第三方 App 直接调用{" "}
              <code>{origin}/studio/api/verify</code> 与 <code>{origin}/relay/v1</code> 完成鉴权与 AI 解析。
            </p>
          </div>
          <Button
            size="sm"
            onClick={() => {
              navigator.clipboard?.writeText(dockConfig);
              setCopied(true);
              setTimeout(() => setCopied(false), 2000);
            }}
          >
            {copied ? <Check className="mr-1.5 h-3.5 w-3.5" /> : <Copy className="mr-1.5 h-3.5 w-3.5" />}
            {copied ? "已复制配置" : "一键复制对接配置"}
          </Button>
        </div>

        <div className="mt-4 grid grid-cols-1 gap-5 lg:grid-cols-2">
          <div className="space-y-2.5">
            <div className="text-xs font-bold uppercase tracking-wider text-muted-foreground">
              3 步完成插件 / 页面对接
            </div>
            <ol className="list-decimal space-y-2 pl-5 text-sm text-muted-foreground">
              {activePreset.dockSteps.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ol>
          </div>
          <div>
            <div className="mb-2 text-xs font-bold uppercase tracking-wider text-muted-foreground">
              对接配置（粘贴至插件 / App 设置）
            </div>
            <pre className="overflow-x-auto rounded-xl border border-border bg-zinc-950 p-4 font-mono text-xs leading-relaxed text-zinc-100">
              {dockConfig}
            </pre>
          </div>
        </div>
      </Card>
    </div>
  );
}
