import { useCallback, useEffect, useState } from "react";
import {
  ArrowRight,
  BookOpen,
  Check,
  Copy,
  Crown,
  ExternalLink,
  Gift,
  Link2,
  Loader2,
  Music,
  Percent,
  Share2,
  Sparkles,
  Users,
  Wallet,
} from "lucide-react";
import {
  apiFetch,
  getSavedInviteCode,
  type MeResponse,
  type MembershipConfig,
  type ReferralDashboard,
  type TierSpec,
} from "../lib/api";
import { Badge, Button, Card, Input } from "../components/ui/primitives";
import { CardCheckoutDrawer } from "../components/CardCheckoutDrawer";
import type { CardTier } from "../components/MembershipCard";

interface MembershipPageProps {
  me: MeResponse | null;
  onRefreshMe: () => void;
  onNavigate: (tab: string) => void;
}

function formatCny(cents: number): string {
  return `¥${(cents / 100).toFixed(2)}`;
}

function formatSplitTag(bps: number): string {
  if (bps >= 4000) return "64 分成 · 40%";
  if (bps >= 2000) return "82 分成 · 20%";
  if (bps >= 1000) return "91 分成 · 10%";
  return `${(bps / 100).toFixed(0)}%`;
}

function tierDisplayName(tier: string): string {
  switch (tier) {
    case "ultra":
      return "Ultra 高级会员";
    case "pro":
      return "Pro 会员";
    case "plus":
      return "Plus 会员";
    default:
      return "普通用户";
  }
}

function membershipTierToCardTier(id: string): CardTier {
  if (id === "ultra") return "black";
  if (id === "pro") return "gold";
  return "silver";
}

function tierAccentClass(id: string): string {
  if (id === "ultra") {
    return "border-amber-500/45 bg-gradient-to-b from-amber-500/[0.07] to-card";
  }
  if (id === "pro") {
    return "border-emerald-500/45 bg-gradient-to-b from-emerald-500/[0.07] to-card";
  }
  return "border-border bg-card";
}

export function MembershipPage({
  me,
  onRefreshMe,
  onNavigate,
}: MembershipPageProps) {
  const [config, setConfig] = useState<MembershipConfig | null>(null);
  const [dashboard, setDashboard] = useState<ReferralDashboard | null>(null);
  const [loading, setLoading] = useState(true);
  const [copiedKey, setCopiedKey] = useState<string>("");
  const [checkoutTier, setCheckoutTier] = useState<CardTier | null>(null);

  const [bindCode, setBindCode] = useState<string>(() => getSavedInviteCode());
  const [bindBusy, setBindBusy] = useState(false);
  const [bindMsg, setBindMsg] = useState<{ ok: boolean; text: string } | null>(null);

  const [payoutMethod, setPayoutMethod] = useState<"points" | "alipay" | "usdt" | "bank">("points");
  const [payoutYuan, setPayoutYuan] = useState<string>("10");
  const [payoutAccount, setPayoutAccount] = useState<string>("");
  const [payoutBusy, setPayoutBusy] = useState(false);
  const [payoutMsg, setPayoutMsg] = useState<{ ok: boolean; text: string } | null>(null);

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      const plansRes = await apiFetch<{ ok: boolean; config: MembershipConfig }>(
        "/api/membership/plans"
      );
      setConfig(plansRes.config);
      if (me) {
        const dashRes = await apiFetch<{ ok: boolean; dashboard: ReferralDashboard }>(
          "/api/referral/me"
        );
        setDashboard(dashRes.dashboard);
      } else {
        setDashboard(null);
      }
    } catch {
      // keep existing UI state gracefully
    } finally {
      setLoading(false);
    }
  }, [me]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  async function copyText(key: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      window.setTimeout(() => setCopiedKey(""), 1800);
    } catch {
      // fallback ignored
    }
  }

  async function handleBindReferrer(e: React.FormEvent) {
    e.preventDefault();
    if (!bindCode.trim()) return;
    setBindBusy(true);
    setBindMsg(null);
    try {
      const res = await apiFetch<{ ok: boolean; referrer_username: string }>(
        "/api/referral/bind",
        {
          method: "POST",
          body: JSON.stringify({ invite_code: bindCode.trim() }),
        }
      );
      setBindMsg({
        ok: true,
        text: `已成功绑定推荐人：${res.referrer_username}`,
      });
      await loadData();
    } catch (err) {
      setBindMsg({
        ok: false,
        text: err instanceof Error ? err.message : "绑定失败",
      });
    } finally {
      setBindBusy(false);
    }
  }

  async function handlePayout(e: React.FormEvent) {
    e.preventDefault();
    const yuan = Number(payoutYuan);
    if (!Number.isFinite(yuan) || yuan <= 0) {
      setPayoutMsg({ ok: false, text: "请输入有效的提现金额（元）" });
      return;
    }
    setPayoutBusy(true);
    setPayoutMsg(null);
    try {
      const res = await apiFetch<{ ok: boolean; payout: { status: string; admin_note: string } }>(
        "/api/referral/payout",
        {
          method: "POST",
          body: JSON.stringify({
            amount_cents: Math.round(yuan * 100),
            payout_method: payoutMethod,
            payout_account: payoutMethod === "points" ? "" : payoutAccount.trim(),
          }),
        }
      );
      setPayoutMsg({
        ok: true,
        text: res.payout.admin_note || "提现申请已提交",
      });
      setPayoutAccount("");
      onRefreshMe();
      await loadData();
    } catch (err) {
      setPayoutMsg({
        ok: false,
        text: err instanceof Error ? err.message : "操作失败",
      });
    } finally {
      setPayoutBusy(false);
    }
  }

  function renderPerkIcon(id: string) {
    if (id === "moji-manga") return <BookOpen className="h-5 w-5 text-emerald-500" />;
    if (id === "lyco-music") return <Music className="h-5 w-5 text-emerald-500" />;
    return <Gift className="h-5 w-5 text-emerald-500" />;
  }

  const tiers: TierSpec[] = config?.tiers || [];
  const perks = config?.perks || [];
  const shareUrl = dashboard?.share_url || "";
  const promoText = shareUrl
    ? `我在用 Lain42 极速专线 + 免费 Moji 漫画 & Lyco Music 无损音乐，邀请链接：${shareUrl}`
    : "";

  return (
    <div className="space-y-6 min-w-0">
      {/* Header Banner */}
      <Card className="p-5 sm:p-6 bg-card">
        <div className="flex flex-col gap-4 md:flex-row md:items-center md:justify-between">
          <div className="space-y-1.5 min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant="emerald">会员体系 + 邀请裂变</Badge>
              {dashboard && (
                <Badge variant="outline">
                  当前身份：{tierDisplayName(dashboard.membership_tier)}
                </Badge>
              )}
            </div>
            <h1 className="text-xl sm:text-2xl font-bold tracking-tight">
              Lain42 会员福利与 VPN 分销计划
            </h1>
            <p className="text-sm text-muted-foreground leading-relaxed">
              开通即享极速专线、Moji 免费漫画与 Lyco Music 无损音乐；邀请好友购买 VPN / 会员最高享{" "}
              <span className="font-semibold text-foreground">64 分成（40% 实付返佣）</span>。
            </p>
          </div>
          <div className="flex flex-wrap gap-2 shrink-0">
            <Button
              variant="emerald"
              className="min-h-11"
              onClick={() => setCheckoutTier("black")}
            >
              <Crown className="h-4 w-4" />
              立即开通 Ultra / 升级会员
            </Button>
            {!me && (
              <Button
                variant="outline"
                className="min-h-11"
                onClick={() => onNavigate("account")}
              >
                登录查看邀请码
              </Button>
            )}
          </div>
        </div>
      </Card>

      {loading && !config ? (
        <div className="flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground">
          <Loader2 className="h-4 w-4 animate-spin text-emerald-500" />
          <span>加载会员与分销方案...</span>
        </div>
      ) : null}

      {/* Three Tiers: Plus (91) / Pro (82) / Ultra (64) */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-base sm:text-lg font-semibold flex items-center gap-2">
              <Percent className="h-4 w-4 text-emerald-500" />
              会员等级与利润分成阶梯
            </h2>
            <p className="text-xs text-muted-foreground">
              实付订单自动按套餐等级结算佣金，杜绝赠分套利，支持秒转站内实付积分或提现
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          {tiers.map((t) => {
            const isCurrent = dashboard?.membership_tier === t.id;
            const promoterPct = Math.round(t.commission_bps / 100);
            const platformPct = Math.round(t.platform_bps / 100);
            return (
              <Card
                key={t.id}
                className={`p-5 flex flex-col justify-between gap-4 transition-colors ${tierAccentClass(t.id)}`}
              >
                <div className="space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="font-bold text-base flex items-center gap-2">
                        {t.name}
                        {isCurrent && <Badge variant="emerald">当前等级</Badge>}
                      </div>
                      <div className="text-xs text-muted-foreground mt-0.5">
                        {t.split_label}
                      </div>
                    </div>
                    <Badge variant={t.id === "ultra" ? "emerald" : "outline"}>
                      {t.badge}
                    </Badge>
                  </div>

                  <div className="flex items-baseline gap-1">
                    <span className="text-2xl font-bold font-mono">
                      ¥{t.monthly_price_cny}
                    </span>
                    <span className="text-xs text-muted-foreground">/ 月起</span>
                  </div>

                  {/* Profit split bar */}
                  <div className="space-y-1.5 rounded-lg bg-muted/60 p-3">
                    <div className="flex items-center justify-between text-xs">
                      <span className="text-muted-foreground">利润分成比例</span>
                      <span className="font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                        推广 {promoterPct}% / 平台 {platformPct}%
                      </span>
                    </div>
                    <div className="h-2 w-full rounded-full bg-background overflow-hidden">
                      <div
                        className="h-full rounded-full bg-emerald-500"
                        style={{ width: `${promoterPct}%` }}
                      />
                    </div>
                  </div>

                  <ul className="space-y-2 text-xs sm:text-sm text-muted-foreground">
                    {t.highlights.map((item) => (
                      <li key={item} className="flex items-start gap-2">
                        <Check className="h-4 w-4 text-emerald-500 shrink-0 mt-0.5" />
                        <span>{item}</span>
                      </li>
                    ))}
                  </ul>
                </div>

                <Button
                  variant={t.id === "ultra" ? "emerald" : "outline"}
                  className="w-full min-h-11"
                  onClick={() => setCheckoutTier(membershipTierToCardTier(t.id))}
                >
                  <span>立即购买 {t.name}</span>
                  <ArrowRight className="h-4 w-4" />
                </Button>
              </Card>
            );
          })}
        </div>
      </section>

      {/* Member Ecosystem Perks: Moji Manga & Lyco Music */}
      <section className="space-y-3">
        <div>
          <h2 className="text-base sm:text-lg font-semibold flex items-center gap-2">
            <Sparkles className="h-4 w-4 text-emerald-500" />
            会员专属生态福利
          </h2>
          <p className="text-xs text-muted-foreground">
            一站式畅享免费漫画、无损音乐与高速开发资源
          </p>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
          {perks.map((perk) => {
            const inner = (
              <Card className="p-4 h-full flex items-start justify-between gap-3 hover:border-emerald-500/40 transition-colors">
                <div className="flex items-start gap-3 min-w-0">
                  <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-emerald-500/10">
                    {renderPerkIcon(perk.id)}
                  </div>
                  <div className="min-w-0 space-y-1">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="font-semibold text-sm">{perk.title}</span>
                      <Badge variant="outline" className="text-[10px]">
                        {perk.badge}
                      </Badge>
                    </div>
                    <p className="text-xs text-muted-foreground leading-relaxed">
                      {perk.subtitle}
                    </p>
                  </div>
                </div>
                {perk.external ? (
                  <ExternalLink className="h-4 w-4 text-muted-foreground shrink-0 mt-1" />
                ) : (
                  <ArrowRight className="h-4 w-4 text-muted-foreground shrink-0 mt-1" />
                )}
              </Card>
            );

            if (perk.external) {
              return (
                <a
                  key={perk.id}
                  href={perk.url}
                  target="_blank"
                  rel="noreferrer"
                  className="block min-w-0"
                >
                  {inner}
                </a>
              );
            }
            const targetTab = perk.url.replace(/^\//, "") || "home";
            return (
              <button
                key={perk.id}
                type="button"
                onClick={() => onNavigate(targetTab)}
                className="block text-left min-w-0 cursor-pointer"
              >
                {inner}
              </button>
            );
          })}
        </div>
      </section>

      {/* Affiliate / Referral Dashboard */}
      <section className="space-y-4">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-base sm:text-lg font-semibold flex items-center gap-2">
              <Share2 className="h-4 w-4 text-emerald-500" />
              我的邀请裂变与分销账本
            </h2>
            <p className="text-xs text-muted-foreground">
              分享专属邀请链接，好友注册并实付购买任意 VPN 套餐即自动返佣入账
            </p>
          </div>
        </div>

        {!me ? (
          <Card className="p-6 text-center space-y-3">
            <Users className="h-8 w-8 mx-auto text-emerald-500" />
            <div className="font-semibold">登录后获取专属邀请码与 64 分成返佣链接</div>
            <p className="text-xs text-muted-foreground max-w-md mx-auto">
              无需审核，注册账号即可成为推广员，实时查看邀请下级、每一笔分润流水并随时提现或秒转站内积分。
            </p>
            <Button
              variant="emerald"
              className="min-h-11"
              onClick={() => onNavigate("account")}
            >
              前往登录 / 注册
            </Button>
          </Card>
        ) : dashboard ? (
          <div className="space-y-4">
            {/* Summary Metrics */}
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <Card className="p-4 space-y-1">
                <div className="text-xs text-muted-foreground flex items-center gap-1.5">
                  <Users className="h-3.5 w-3.5 text-emerald-500" />
                  累计邀请好友
                </div>
                <div className="text-2xl font-bold font-mono">
                  {dashboard.invited_count}
                </div>
              </Card>
              <Card className="p-4 space-y-1">
                <div className="text-xs text-muted-foreground flex items-center gap-1.5">
                  <Wallet className="h-3.5 w-3.5 text-emerald-500" />
                  可提现佣金余额
                </div>
                <div className="text-2xl font-bold font-mono text-emerald-600 dark:text-emerald-400">
                  {formatCny(dashboard.profile.commission_balance_cents)}
                </div>
              </Card>
              <Card className="p-4 space-y-1">
                <div className="text-xs text-muted-foreground flex items-center gap-1.5">
                  <Crown className="h-3.5 w-3.5 text-emerald-500" />
                  累计已赚返佣
                </div>
                <div className="text-2xl font-bold font-mono">
                  {formatCny(dashboard.profile.total_earned_cents)}
                </div>
              </Card>
            </div>

            {/* Invite Link + Bind Referrer */}
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              <Card className="p-4 sm:p-5 space-y-3">
                <div className="flex items-center justify-between gap-2">
                  <div className="font-semibold text-sm flex items-center gap-2">
                    <Link2 className="h-4 w-4 text-emerald-500" />
                    专属邀请码与推广链接
                  </div>
                  <Badge variant="emerald" className="font-mono">
                    {dashboard.profile.invite_code}
                  </Badge>
                </div>
                <div className="rounded-lg border bg-muted/50 px-3 py-2.5 text-xs font-mono break-all">
                  {shareUrl}
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  <Button
                    variant="emerald"
                    className="min-h-11 w-full"
                    onClick={() => copyText("link", shareUrl)}
                  >
                    {copiedKey === "link" ? (
                      <Check className="h-4 w-4" />
                    ) : (
                      <Copy className="h-4 w-4" />
                    )}
                    {copiedKey === "link" ? "已复制链接" : "复制邀请链接"}
                  </Button>
                  <Button
                    variant="outline"
                    className="min-h-11 w-full"
                    onClick={() => copyText("promo", promoText)}
                  >
                    {copiedKey === "promo" ? (
                      <Check className="h-4 w-4" />
                    ) : (
                      <Share2 className="h-4 w-4" />
                    )}
                    {copiedKey === "promo" ? "已复制文案" : "复制推广文案"}
                  </Button>
                </div>

                {/* Referrer binding */}
                <div className="pt-3 border-t space-y-2">
                  {dashboard.referrer_username ? (
                    <div className="text-xs text-muted-foreground">
                      我的推荐人：
                      <span className="font-semibold text-foreground ml-1">
                        {dashboard.referrer_username}
                      </span>
                    </div>
                  ) : (
                    <form onSubmit={handleBindReferrer} className="space-y-2">
                      <div className="text-xs text-muted-foreground">
                        补填推荐人邀请码（绑定后不可更改）：
                      </div>
                      <div className="flex flex-col sm:flex-row gap-2">
                        <Input
                          value={bindCode}
                          onChange={(e) => setBindCode(e.target.value)}
                          placeholder="输入邀请码（如 L42XXXX）"
                          className="min-h-11 flex-1"
                        />
                        <Button
                          type="submit"
                          variant="outline"
                          className="min-h-11 shrink-0"
                          disabled={bindBusy}
                        >
                          {bindBusy ? "绑定中..." : "绑定推荐人"}
                        </Button>
                      </div>
                      {bindMsg && (
                        <div
                          className={`text-xs ${
                            bindMsg.ok ? "text-emerald-500" : "text-destructive"
                          }`}
                        >
                          {bindMsg.text}
                        </div>
                      )}
                    </form>
                  )}
                </div>
              </Card>

              {/* Payout / Convert to Points */}
              <Card className="p-4 sm:p-5 space-y-3">
                <div className="font-semibold text-sm flex items-center gap-2">
                  <Wallet className="h-4 w-4 text-emerald-500" />
                  佣金提现 / 秒转实付积分
                </div>
                <form onSubmit={handlePayout} className="space-y-3">
                  <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                    {(
                      [
                        { id: "points", label: "转实付积分" },
                        { id: "alipay", label: "支付宝" },
                        { id: "bank", label: "银行卡" },
                        { id: "usdt", label: "USDT" },
                      ] as const
                    ).map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        onClick={() => setPayoutMethod(m.id)}
                        className={`min-h-11 rounded-lg border px-2 text-xs font-medium transition-colors cursor-pointer ${
                          payoutMethod === m.id
                            ? "border-emerald-500 bg-emerald-500/12 text-emerald-600 dark:text-emerald-400"
                            : "bg-background text-muted-foreground hover:bg-accent"
                        }`}
                      >
                        {m.label}
                      </button>
                    ))}
                  </div>

                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                    <div className="space-y-1">
                      <label className="text-xs text-muted-foreground">
                        金额（人民币元，{payoutMethod === "points" ? "最低 ¥1" : "最低 ¥10"}）
                      </label>
                      <Input
                        type="number"
                        min={payoutMethod === "points" ? 1 : 10}
                        step="1"
                        value={payoutYuan}
                        onChange={(e) => setPayoutYuan(e.target.value)}
                        className="min-h-11"
                      />
                    </div>
                    {payoutMethod !== "points" && (
                      <div className="space-y-1">
                        <label className="text-xs text-muted-foreground">
                          {payoutMethod === "alipay"
                            ? "支付宝账号"
                            : payoutMethod === "bank"
                            ? "银行卡号 + 持卡人姓名"
                            : "USDT (TRC20) 地址"}
                        </label>
                        <Input
                          value={payoutAccount}
                          onChange={(e) => setPayoutAccount(e.target.value)}
                          placeholder={
                            payoutMethod === "alipay"
                              ? "手机号或邮箱"
                              : payoutMethod === "bank"
                              ? "卡号 / 姓名 / 开户行"
                              : "T... 钱包地址"
                          }
                          className="min-h-11"
                        />
                      </div>
                    )}
                  </div>

                  <Button
                    type="submit"
                    variant="emerald"
                    className="w-full min-h-11"
                    disabled={payoutBusy}
                  >
                    {payoutBusy
                      ? "处理中..."
                      : payoutMethod === "points"
                      ? `立即转为 ${Math.max(0, Math.round(Number(payoutYuan || 0) * (config?.payout.points_per_yuan || 10)))} 实付积分`
                      : "提交提现申请"}
                  </Button>
                  {payoutMsg && (
                    <div
                      className={`text-xs ${
                        payoutMsg.ok ? "text-emerald-500" : "text-destructive"
                      }`}
                    >
                      {payoutMsg.text}
                    </div>
                  )}
                </form>
              </Card>
            </div>

            {/* Commission & Payout Ledgers (Mobile-friendly Card Lists) */}
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              <Card className="p-4 sm:p-5 space-y-3">
                <div className="font-semibold text-sm">最近返佣流水</div>
                {dashboard.commissions.length === 0 ? (
                  <div className="py-6 text-center text-xs text-muted-foreground">
                    暂无返佣记录，分享邀请链接给好友即可开始获得 64/82/91 分成
                  </div>
                ) : (
                  <div className="divide-y">
                    {dashboard.commissions.map((c) => (
                      <div
                        key={c.id}
                        className="py-2.5 flex items-center justify-between gap-2 text-xs"
                      >
                        <div className="min-w-0 space-y-0.5">
                          <div className="font-medium truncate">
                            {c.buyer_username || `用户#${c.buyer_user_id}`} · {c.product_code}
                          </div>
                          <div className="text-muted-foreground font-mono truncate">
                            {c.order_no} · {formatSplitTag(c.commission_bps)}
                          </div>
                        </div>
                        <div className="text-right shrink-0">
                          <div className="font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                            +{formatCny(c.commission_cents)}
                          </div>
                          <div className="text-[11px] text-muted-foreground">
                            订单 {formatCny(c.order_amount_cents)}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </Card>

              <Card className="p-4 sm:p-5 space-y-3">
                <div className="font-semibold text-sm">提现 / 转积分记录</div>
                {dashboard.payouts.length === 0 ? (
                  <div className="py-6 text-center text-xs text-muted-foreground">
                    暂无提现或转积分记录
                  </div>
                ) : (
                  <div className="divide-y">
                    {dashboard.payouts.map((p) => (
                      <div
                        key={p.id}
                        className="py-2.5 flex items-center justify-between gap-2 text-xs"
                      >
                        <div className="min-w-0 space-y-0.5">
                          <div className="font-medium truncate">
                            {p.payout_method.toUpperCase()} · {p.payout_account}
                          </div>
                          <div className="text-muted-foreground truncate">
                            {p.admin_note || p.status}
                          </div>
                        </div>
                        <div className="text-right shrink-0">
                          <div className="font-mono font-semibold">
                            {formatCny(p.amount_cents)}
                          </div>
                          <Badge
                            variant={p.status === "paid" ? "emerald" : "outline"}
                            className="text-[10px]"
                          >
                            {p.status}
                          </Badge>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </Card>
            </div>
          </div>
        ) : null}
      </section>

      <CardCheckoutDrawer
        open={checkoutTier !== null}
        tier={checkoutTier ?? "black"}
        me={me}
        onClose={() => setCheckoutTier(null)}
        onRefreshMe={() => {
          onRefreshMe();
          void loadData();
        }}
        onNeedAuth={() => onNavigate("account")}
        onGoAccount={() => onNavigate("account")}
      />
    </div>
  );
}
