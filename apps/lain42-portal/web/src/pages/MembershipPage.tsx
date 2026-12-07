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
  ShieldCheck,
  Sparkles,
  Users,
  Wallet,
} from "lucide-react";
import {
  apiFetch,
  getSavedInviteCode,
  type MeResponse,
  type MembershipConfig,
  type PerkSpec,
  type ReferralDashboard,
  type TierSpec,
} from "../lib/api";
import { useI18n } from "../lib/i18n";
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
  const { locale, t } = useI18n();
  const isEn = locale === "en";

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

  function pickTierName(tier: TierSpec): string {
    return isEn && tier.name_en ? tier.name_en : tier.name;
  }
  function pickTierBadge(tier: TierSpec): string {
    return isEn && tier.badge_en ? tier.badge_en : tier.badge;
  }
  function pickTierSplit(tier: TierSpec): string {
    return isEn && tier.split_label_en ? tier.split_label_en : tier.split_label;
  }
  function pickTierHighlights(tier: TierSpec): string[] {
    return isEn && tier.highlights_en?.length ? tier.highlights_en : tier.highlights;
  }
  function pickTierQuota(tier: TierSpec): string {
    return isEn && tier.quota_label_en ? tier.quota_label_en : (tier.quota_label || "-");
  }
  function pickTierDevices(tier: TierSpec): string {
    return isEn && tier.devices_label_en ? tier.devices_label_en : (tier.devices_label || "-");
  }
  function pickTierIp(tier: TierSpec): string {
    return isEn && tier.ip_type_label_en ? tier.ip_type_label_en : (tier.ip_type_label || "-");
  }
  function pickPerkTitle(perk: PerkSpec): string {
    return isEn && perk.title_en ? perk.title_en : perk.title;
  }
  function pickPerkSubtitle(perk: PerkSpec): string {
    return isEn && perk.subtitle_en ? perk.subtitle_en : perk.subtitle;
  }
  function pickPerkBadge(perk: PerkSpec): string {
    return isEn && perk.badge_en ? perk.badge_en : perk.badge;
  }

  function formatSplitTag(bps: number): string {
    if (bps >= 4000) return t("vip.split.64");
    if (bps >= 2000) return t("vip.split.82");
    if (bps >= 1000) return t("vip.split.91");
    return `${(bps / 100).toFixed(0)}%`;
  }

  function tierDisplayName(tier: string): string {
    if (tier === "ultra") return t("vip.tier.ultra");
    if (tier === "pro") return t("vip.tier.pro");
    if (tier === "plus") return t("vip.tier.plus");
    return t("vip.tier.free");
  }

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
        text: t("vip.aff.bindSuccess", { name: res.referrer_username }),
      });
      await loadData();
    } catch (err) {
      setBindMsg({
        ok: false,
        text: err instanceof Error ? err.message : t("vip.aff.bindFail"),
      });
    } finally {
      setBindBusy(false);
    }
  }

  async function handlePayout(e: React.FormEvent) {
    e.preventDefault();
    const yuan = Number(payoutYuan);
    if (!Number.isFinite(yuan) || yuan <= 0) {
      setPayoutMsg({ ok: false, text: t("vip.payout.invalidAmount") });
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
        text: res.payout.admin_note || t("vip.payout.successDefault"),
      });
      setPayoutAccount("");
      onRefreshMe();
      await loadData();
    } catch (err) {
      setPayoutMsg({
        ok: false,
        text: err instanceof Error ? err.message : t("vip.payout.failDefault"),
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
  const perks: PerkSpec[] = config?.perks || [];
  const shareUrl = dashboard?.share_url || "";
  const promoText = shareUrl ? t("vip.aff.promoTemplate", { url: shareUrl }) : "";

  const plusTier = tiers.find((x) => x.id === "plus");
  const proTier = tiers.find((x) => x.id === "pro");
  const ultraTier = tiers.find((x) => x.id === "ultra");

  const entitlementRows: {
    label: string;
    plus: string;
    pro: string;
    ultra: string;
  }[] = [
    {
      label: t("vip.matrix.row.price"),
      plus: plusTier ? `¥${plusTier.monthly_price_cny}` : "¥15",
      pro: proTier ? `¥${proTier.monthly_price_cny}` : "¥30",
      ultra: ultraTier ? `¥${ultraTier.monthly_price_cny}` : "¥120",
    },
    {
      label: t("vip.matrix.row.quota"),
      plus: plusTier ? pickTierQuota(plusTier) : "100 GB",
      pro: proTier ? pickTierQuota(proTier) : "220 GB",
      ultra: ultraTier ? pickTierQuota(ultraTier) : "1000 GB",
    },
    {
      label: t("vip.matrix.row.devices"),
      plus: plusTier ? pickTierDevices(plusTier) : "3",
      pro: proTier ? pickTierDevices(proTier) : "5",
      ultra: ultraTier ? pickTierDevices(ultraTier) : "10",
    },
    {
      label: t("vip.matrix.row.ip"),
      plus: plusTier ? pickTierIp(plusTier) : "-",
      pro: proTier ? pickTierIp(proTier) : "-",
      ultra: ultraTier ? pickTierIp(ultraTier) : "-",
    },
    {
      label: t("vip.matrix.row.split"),
      plus: plusTier ? pickTierBadge(plusTier) : "10%",
      pro: proTier ? pickTierBadge(proTier) : "20%",
      ultra: ultraTier ? pickTierBadge(ultraTier) : "40%",
    },
    {
      label: t("vip.matrix.row.moji"),
      plus: t("vip.matrix.included"),
      pro: t("vip.matrix.included"),
      ultra: t("vip.matrix.included"),
    },
    {
      label: t("vip.matrix.row.music"),
      plus: t("vip.matrix.included"),
      pro: t("vip.matrix.included"),
      ultra: t("vip.matrix.included"),
    },
    {
      label: t("vip.matrix.row.downloads"),
      plus: t("vip.matrix.included"),
      pro: t("vip.matrix.included"),
      ultra: t("vip.matrix.included"),
    },
    {
      label: t("vip.matrix.row.support"),
      plus: t("vip.matrix.support.plus"),
      pro: t("vip.matrix.support.pro"),
      ultra: t("vip.matrix.support.ultra"),
    },
  ];

  return (
    <div className="space-y-6 min-w-0">
      {/* Header Banner */}
      <Card className="p-5 sm:p-6 bg-card">
        <div className="flex flex-col gap-4 md:flex-row md:items-center md:justify-between">
          <div className="space-y-1.5 min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant="emerald">{t("vip.badge.system")}</Badge>
              {dashboard && (
                <Badge variant="outline">
                  {t("vip.badge.current")}
                  {tierDisplayName(dashboard.membership_tier)}
                </Badge>
              )}
            </div>
            <h1 className="text-xl sm:text-2xl font-bold tracking-tight">
              {t("vip.hero.title")}
            </h1>
            <p className="text-sm text-muted-foreground leading-relaxed">
              {t("vip.hero.desc.prefix")}
              <span className="font-semibold text-foreground">
                {t("vip.hero.desc.highlight")}
              </span>
              {t("vip.hero.desc.suffix")}
            </p>
          </div>
          <div className="flex flex-wrap gap-2 shrink-0">
            <Button
              variant="emerald"
              className="min-h-11"
              onClick={() => setCheckoutTier("black")}
            >
              <Crown className="h-4 w-4" />
              {t("vip.cta.upgrade")}
            </Button>
            {!me && (
              <Button
                variant="outline"
                className="min-h-11"
                onClick={() => onNavigate("account")}
              >
                {t("vip.cta.loginCode")}
              </Button>
            )}
          </div>
        </div>
      </Card>

      {loading && !config ? (
        <div className="flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground">
          <Loader2 className="h-4 w-4 animate-spin text-emerald-500" />
          <span>{t("vip.loading")}</span>
        </div>
      ) : null}

      {/* Three Tiers: Plus (91) / Pro (82) / Ultra (64) */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-base sm:text-lg font-semibold flex items-center gap-2">
              <Percent className="h-4 w-4 text-emerald-500" />
              {t("vip.tiers.title")}
            </h2>
            <p className="text-xs text-muted-foreground">
              {t("vip.tiers.subtitle")}
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          {tiers.map((tier) => {
            const isCurrent = dashboard?.membership_tier === tier.id;
            const promoterPct = Math.round(tier.commission_bps / 100);
            const platformPct = Math.round(tier.platform_bps / 100);
            const tName = pickTierName(tier);
            return (
              <Card
                key={tier.id}
                className={`p-5 flex flex-col justify-between gap-4 transition-colors ${tierAccentClass(tier.id)}`}
              >
                <div className="space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="font-bold text-base flex items-center gap-2 flex-wrap">
                        {tName}
                        {isCurrent && (
                          <Badge variant="emerald">{t("vip.tiers.currentBadge")}</Badge>
                        )}
                      </div>
                      <div className="text-xs text-muted-foreground mt-0.5">
                        {pickTierSplit(tier)}
                      </div>
                    </div>
                    <Badge variant={tier.id === "ultra" ? "emerald" : "outline"}>
                      {pickTierBadge(tier)}
                    </Badge>
                  </div>

                  <div className="flex items-baseline gap-1">
                    <span className="text-2xl font-bold font-mono">
                      ¥{tier.monthly_price_cny}
                    </span>
                    <span className="text-xs text-muted-foreground">
                      {t("vip.tiers.perMonth")}
                    </span>
                  </div>

                  {/* Quick Spec Pills */}
                  <div className="flex flex-wrap gap-1.5 text-[11px]">
                    <span className="rounded-md border bg-background/70 px-2 py-0.5 font-medium">
                      {pickTierQuota(tier)}
                    </span>
                    <span className="rounded-md border bg-background/70 px-2 py-0.5 font-medium">
                      {pickTierDevices(tier)}
                    </span>
                    <span className="rounded-md border bg-background/70 px-2 py-0.5 text-muted-foreground">
                      {pickTierIp(tier)}
                    </span>
                  </div>

                  {/* Profit split bar */}
                  <div className="space-y-1.5 rounded-lg bg-muted/60 p-3">
                    <div className="flex items-center justify-between text-xs gap-2">
                      <span className="text-muted-foreground">
                        {t("vip.tiers.splitLabel")}
                      </span>
                      <span className="font-mono font-semibold text-emerald-600 dark:text-emerald-400">
                        {t("vip.tiers.splitRatio", {
                          promoter: promoterPct,
                          platform: platformPct,
                        })}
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
                    {pickTierHighlights(tier).map((item) => (
                      <li key={item} className="flex items-start gap-2">
                        <Check className="h-4 w-4 text-emerald-500 shrink-0 mt-0.5" />
                        <span>{item}</span>
                      </li>
                    ))}
                  </ul>
                </div>

                <Button
                  variant={tier.id === "ultra" ? "emerald" : "outline"}
                  className="w-full min-h-11"
                  onClick={() => setCheckoutTier(membershipTierToCardTier(tier.id))}
                >
                  <span>{t("vip.tiers.buyBtn", { name: tName })}</span>
                  <ArrowRight className="h-4 w-4" />
                </Button>
              </Card>
            );
          })}
        </div>
      </section>

      {/* Card Entitlements Comparison Matrix (Desktop Table + Mobile Stacked Cards) */}
      {tiers.length > 0 && (
        <section className="space-y-3">
          <div>
            <h2 className="text-base sm:text-lg font-semibold flex items-center gap-2">
              <ShieldCheck className="h-4 w-4 text-emerald-500" />
              {t("vip.matrix.title")}
            </h2>
            <p className="text-xs text-muted-foreground">
              {t("vip.matrix.subtitle")}
            </p>
          </div>

          {/* Desktop / Tablet Matrix */}
          <Card className="hidden md:block overflow-hidden">
            <table className="w-full text-sm border-collapse">
              <thead>
                <tr className="border-b bg-muted/40 text-left text-xs text-muted-foreground">
                  <th className="py-3 px-4 font-medium w-[24%]">
                    {t("vip.matrix.col.feature")}
                  </th>
                  <th className="py-3 px-4 font-semibold text-foreground w-[24%]">
                    {plusTier ? pickTierName(plusTier) : "Plus"}
                  </th>
                  <th className="py-3 px-4 font-semibold text-emerald-600 dark:text-emerald-400 w-[26%]">
                    {proTier ? pickTierName(proTier) : "Pro"}
                  </th>
                  <th className="py-3 px-4 font-semibold text-amber-600 dark:text-amber-400 w-[26%]">
                    {ultraTier ? pickTierName(ultraTier) : "Ultra"}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y">
                {entitlementRows.map((row) => (
                  <tr key={row.label} className="hover:bg-muted/20 transition-colors">
                    <td className="py-3 px-4 text-xs font-medium text-muted-foreground">
                      {row.label}
                    </td>
                    <td className="py-3 px-4 text-xs">{row.plus}</td>
                    <td className="py-3 px-4 text-xs font-medium">{row.pro}</td>
                    <td className="py-3 px-4 text-xs font-semibold text-foreground">
                      {row.ultra}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Card>

          {/* Mobile Stacked Entitlements */}
          <div className="grid grid-cols-1 gap-2 md:hidden">
            {entitlementRows.map((row) => (
              <Card key={row.label} className="p-3.5 space-y-2">
                <div className="text-xs font-semibold text-foreground">
                  {row.label}
                </div>
                <div className="grid grid-cols-3 gap-2 text-[11px]">
                  <div className="rounded-lg bg-muted/50 p-2">
                    <div className="text-muted-foreground mb-0.5">Plus</div>
                    <div className="font-medium break-words">{row.plus}</div>
                  </div>
                  <div className="rounded-lg bg-emerald-500/10 p-2">
                    <div className="text-emerald-600 dark:text-emerald-400 mb-0.5">
                      Pro
                    </div>
                    <div className="font-medium break-words">{row.pro}</div>
                  </div>
                  <div className="rounded-lg bg-amber-500/10 p-2">
                    <div className="text-amber-600 dark:text-amber-400 mb-0.5">
                      Ultra
                    </div>
                    <div className="font-semibold break-words">{row.ultra}</div>
                  </div>
                </div>
              </Card>
            ))}
          </div>
        </section>
      )}

      {/* Member Ecosystem Perks: Moji Manga & Lyco Music */}
      <section className="space-y-3">
        <div>
          <h2 className="text-base sm:text-lg font-semibold flex items-center gap-2">
            <Sparkles className="h-4 w-4 text-emerald-500" />
            {t("vip.perks.title")}
          </h2>
          <p className="text-xs text-muted-foreground">
            {t("vip.perks.subtitle")}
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
                      <span className="font-semibold text-sm">
                        {pickPerkTitle(perk)}
                      </span>
                      <Badge variant="outline" className="text-[10px]">
                        {pickPerkBadge(perk)}
                      </Badge>
                    </div>
                    <p className="text-xs text-muted-foreground leading-relaxed">
                      {pickPerkSubtitle(perk)}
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
              {t("vip.aff.title")}
            </h2>
            <p className="text-xs text-muted-foreground">
              {t("vip.aff.subtitle")}
            </p>
          </div>
        </div>

        {!me ? (
          <Card className="p-6 text-center space-y-3">
            <Users className="h-8 w-8 mx-auto text-emerald-500" />
            <div className="font-semibold">{t("vip.aff.guestTitle")}</div>
            <p className="text-xs text-muted-foreground max-w-md mx-auto">
              {t("vip.aff.guestDesc")}
            </p>
            <Button
              variant="emerald"
              className="min-h-11"
              onClick={() => onNavigate("account")}
            >
              {t("vip.aff.guestBtn")}
            </Button>
          </Card>
        ) : dashboard ? (
          <div className="space-y-4">
            {/* Summary Metrics */}
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <Card className="p-4 space-y-1">
                <div className="text-xs text-muted-foreground flex items-center gap-1.5">
                  <Users className="h-3.5 w-3.5 text-emerald-500" />
                  {t("vip.aff.metric.invited")}
                </div>
                <div className="text-2xl font-bold font-mono">
                  {dashboard.invited_count}
                </div>
              </Card>
              <Card className="p-4 space-y-1">
                <div className="text-xs text-muted-foreground flex items-center gap-1.5">
                  <Wallet className="h-3.5 w-3.5 text-emerald-500" />
                  {t("vip.aff.metric.balance")}
                </div>
                <div className="text-2xl font-bold font-mono text-emerald-600 dark:text-emerald-400">
                  {formatCny(dashboard.profile.commission_balance_cents)}
                </div>
              </Card>
              <Card className="p-4 space-y-1">
                <div className="text-xs text-muted-foreground flex items-center gap-1.5">
                  <Crown className="h-3.5 w-3.5 text-emerald-500" />
                  {t("vip.aff.metric.total")}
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
                    {t("vip.aff.codeTitle")}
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
                    {copiedKey === "link" ? t("vip.aff.copiedLink") : t("vip.aff.copyLink")}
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
                    {copiedKey === "promo" ? t("vip.aff.copiedPromo") : t("vip.aff.copyPromo")}
                  </Button>
                </div>

                {/* Referrer binding */}
                <div className="pt-3 border-t space-y-2">
                  {dashboard.referrer_username ? (
                    <div className="text-xs text-muted-foreground">
                      {t("vip.aff.myReferrer")}
                      <span className="font-semibold text-foreground ml-1">
                        {dashboard.referrer_username}
                      </span>
                    </div>
                  ) : (
                    <form onSubmit={handleBindReferrer} className="space-y-2">
                      <div className="text-xs text-muted-foreground">
                        {t("vip.aff.bindLabel")}
                      </div>
                      <div className="flex flex-col sm:flex-row gap-2">
                        <Input
                          value={bindCode}
                          onChange={(e) => setBindCode(e.target.value)}
                          placeholder={t("vip.aff.bindPlaceholder")}
                          className="min-h-11 flex-1"
                        />
                        <Button
                          type="submit"
                          variant="outline"
                          className="min-h-11 shrink-0"
                          disabled={bindBusy}
                        >
                          {bindBusy ? t("vip.aff.binding") : t("vip.aff.bindBtn")}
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
                  {t("vip.payout.title")}
                </div>
                <form onSubmit={handlePayout} className="space-y-3">
                  <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                    {(
                      [
                        { id: "points", label: t("vip.payout.points") },
                        { id: "alipay", label: t("vip.payout.alipay") },
                        { id: "bank", label: t("vip.payout.bank") },
                        { id: "usdt", label: t("vip.payout.usdt") },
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
                        {payoutMethod === "points"
                          ? t("vip.payout.amountLabelPoints")
                          : t("vip.payout.amountLabelCash")}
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
                            ? t("vip.payout.alipayLabel")
                            : payoutMethod === "bank"
                            ? t("vip.payout.bankLabel")
                            : t("vip.payout.usdtLabel")}
                        </label>
                        <Input
                          value={payoutAccount}
                          onChange={(e) => setPayoutAccount(e.target.value)}
                          placeholder={
                            payoutMethod === "alipay"
                              ? t("vip.payout.alipayPlaceholder")
                              : payoutMethod === "bank"
                              ? t("vip.payout.bankPlaceholder")
                              : t("vip.payout.usdtPlaceholder")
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
                      ? t("vip.payout.submitting")
                      : payoutMethod === "points"
                      ? t("vip.payout.submitPoints", {
                          pts: Math.max(
                            0,
                            Math.round(
                              Number(payoutYuan || 0) *
                                (config?.payout.points_per_yuan || 10)
                            )
                          ),
                        })
                      : t("vip.payout.submitCash")}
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

            {/* Commission & Payout Ledgers */}
            <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
              <Card className="p-4 sm:p-5 space-y-3">
                <div className="font-semibold text-sm">
                  {t("vip.ledger.commissions")}
                </div>
                {dashboard.commissions.length === 0 ? (
                  <div className="py-6 text-center text-xs text-muted-foreground">
                    {t("vip.ledger.commissionsEmpty")}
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
                            {c.buyer_username ||
                              `${t("vip.ledger.userPrefix")}${c.buyer_user_id}`}{" "}
                            · {c.product_code}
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
                            {t("vip.ledger.orderAmount", {
                              amount: formatCny(c.order_amount_cents),
                            })}
                          </div>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </Card>

              <Card className="p-4 sm:p-5 space-y-3">
                <div className="font-semibold text-sm">
                  {t("vip.ledger.payouts")}
                </div>
                {dashboard.payouts.length === 0 ? (
                  <div className="py-6 text-center text-xs text-muted-foreground">
                    {t("vip.ledger.payoutsEmpty")}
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
