import { Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowLeftRight,
  BarChart3,
  BookOpen,
  Cpu,
  Crown,
  Download,
  ExternalLink,
  Globe,
  GraduationCap,
  Grid2x2,
  KeyRound,
  LayoutDashboard,
  Loader2,
  Music,
  PanelLeftClose,
  PanelLeftOpen,
  ShoppingBag,
  Sparkles,
  User,
  Wallet,
  WandSparkles,
  Wrench,
  X,
} from "lucide-react";
import {
  apiFetch,
  captureInviteCodeFromUrl,
  getToken,
  setToken,
  type MeResponse,
} from "./lib/api";
import { useTheme } from "./lib/theme";
import { useI18n } from "./lib/i18n";
import { Badge, Button } from "./components/ui/primitives";

const HomePage = lazy(() =>
  import("./pages/HomePage").then((m) => ({ default: m.HomePage }))
);
const MembershipPage = lazy(() =>
  import("./pages/MembershipPage").then((m) => ({ default: m.MembershipPage }))
);
const VpnPage = lazy(() =>
  import("./pages/VpnPage").then((m) => ({ default: m.VpnPage }))
);
const ShopPage = lazy(() =>
  import("./pages/ShopPage").then((m) => ({ default: m.ShopPage }))
);
const DownloadsPage = lazy(() =>
  import("./pages/DownloadsPage").then((m) => ({ default: m.DownloadsPage }))
);
const ModelsPage = lazy(() =>
  import("./pages/ModelsPage").then((m) => ({ default: m.ModelsPage }))
);
const AccountPage = lazy(() =>
  import("./pages/AccountPage").then((m) => ({ default: m.AccountPage }))
);
const ToolsPage = lazy(() =>
  import("./pages/ToolsPage").then((m) => ({ default: m.ToolsPage }))
);
const AccountPoolPage = lazy(() =>
  import("./pages/AccountPoolPage").then((m) => ({ default: m.AccountPoolPage }))
);
const MyAgentPage = lazy(() =>
  import("./pages/MyAgentPage").then((m) => ({ default: m.MyAgentPage }))
);
const ApiKeysPage = lazy(() =>
  import("./pages/ApiKeysPage").then((m) => ({ default: m.ApiKeysPage }))
);
const OperationsPage = lazy(() =>
  import("./pages/OperationsPage").then((m) => ({ default: m.OperationsPage }))
);
const CampusServicePage = lazy(() =>
  import("./pages/CampusServicePage").then((m) => ({
    default: m.CampusServicePage,
  }))
);
const MossStudioPage = lazy(() =>
  import("./pages/MossStudioPage").then((m) => ({
    default: m.MossStudioPage,
  }))
);

type NavGroup = "guest" | "user" | "developer" | "admin";

interface NavItem {
  id: string;
  path: string;
  label: string;
  shortLabel?: string;
  group: NavGroup;
  badgeKey?: string;
  badge?: string;
  icon: React.ReactNode;
}

const NAV_GROUPS: { id: NavGroup; label: string }[] = [
  { id: "guest", label: "访客与探索" },
  { id: "user", label: "用户中心" },
  { id: "developer", label: "开发者" },
  { id: "admin", label: "管理员" },
];

const NAV_ITEMS: NavItem[] = [
  // 访客与探索
  { id: "home", path: "/", label: "总览面板", shortLabel: "总览", group: "guest", icon: <LayoutDashboard className="h-4 w-4" /> },
  { id: "vpn", path: "/vpn", label: "极速专线", shortLabel: "专线", group: "guest", icon: <Globe className="h-4 w-4" /> },
  { id: "shop", path: "/shop", label: "积分商城", shortLabel: "商城", group: "guest", icon: <ShoppingBag className="h-4 w-4" /> },
  { id: "downloads", path: "/downloads", label: "免费下载库", shortLabel: "下载", group: "guest", badge: "1000+", icon: <Download className="h-4 w-4" /> },
  { id: "campus", path: "/campus", label: "校园服务", shortLabel: "校园", group: "guest", icon: <GraduationCap className="h-4 w-4" /> },
  // 用户中心（含会员等级、卡权益与分销子资源）
  { id: "account", path: "/account", label: "账户与工单", shortLabel: "我的", group: "user", icon: <User className="h-4 w-4" /> },
  { id: "membership", path: "/membership", label: "会员与分销", shortLabel: "会员", group: "user", badgeKey: "badge.split64", icon: <Crown className="h-4 w-4" /> },
  { id: "account-pool", path: "/account-pool", label: "我的账号池", shortLabel: "账号池", group: "user", icon: <Wallet className="h-4 w-4" /> },
  { id: "my-agent", path: "/my-agent", label: "我的 Agent", shortLabel: "Agent", group: "user", icon: <Sparkles className="h-4 w-4" /> },
  { id: "moss", path: "/moss", label: "MOSS 绘梦", shortLabel: "绘梦", group: "user", badgeKey: "badge.mossPrice", icon: <WandSparkles className="h-4 w-4" /> },
  // 开发者
  { id: "models", path: "/models", label: "AI 模型中转", shortLabel: "AI", group: "developer", icon: <Cpu className="h-4 w-4" /> },
  { id: "api-keys", path: "/api-keys", label: "API Key", shortLabel: "密钥", group: "developer", icon: <KeyRound className="h-4 w-4" /> },
  { id: "tool", path: "/tool", label: "开发者工具", shortLabel: "工具", group: "developer", icon: <Wrench className="h-4 w-4" /> },
  // 管理员
  { id: "admin", path: "/admin", label: "运营管理", shortLabel: "运营", group: "admin", icon: <BarChart3 className="h-4 w-4" /> },
];

const MOBILE_PRIMARY_TABS = ["home", "membership", "vpn", "shop"] as const;

const PUBLIC_BASE = (import.meta.env.VITE_PUBLIC_BASE || "").replace(/\/$/, "");

function withBase(path: string): string {
  if (!PUBLIC_BASE) return path;
  if (path === PUBLIC_BASE || path.startsWith(`${PUBLIC_BASE}/`)) return path;
  return `${PUBLIC_BASE}${path}`;
}

function pathToTab(pathname: string): string {
  const raw =
    PUBLIC_BASE && pathname.startsWith(PUBLIC_BASE)
      ? pathname.slice(PUBLIC_BASE.length) || "/"
      : pathname;
  const clean = raw.replace(/\/+$/, "") || "/";
  if (clean === "/referral" || clean === "/affiliate" || clean === "/vip") {
    return "membership";
  }
  const found = NAV_ITEMS.find((item) => item.path === clean);
  if (found) return found.id;
  if (clean === "/campus-dock") return "campus";
  if (clean.startsWith("/downloads")) return "downloads";
  return "home";
}

export function App() {
  const [tab, setTab] = useState<string>(() => pathToTab(window.location.pathname));
  const [collapsed, setCollapsed] = useState(false);
  const [mobileMoreOpen, setMobileMoreOpen] = useState(false);
  const theme = useTheme();
  const i18n = useI18n();
  const [me, setMe] = useState<MeResponse | null>(null);
  const lastTracked = useRef<string | undefined>(undefined);

  useEffect(() => {
    captureInviteCodeFromUrl();
  }, []);

  useEffect(() => {
    if (lastTracked.current === tab) return;
    lastTracked.current = tab;
    if (tab === "admin" || tab === "membership") return;
    void apiFetch("/api/analytics/visit", {
      method: "POST",
      body: JSON.stringify({ page: tab }),
      keepalive: true,
    }).catch(() => {});
  }, [tab]);

  const refreshMe = useCallback(() => {
    if (!getToken()) {
      setMe(null);
      return;
    }
    apiFetch<MeResponse>("/studio/api/me")
      .then((res) => setMe(res))
      .catch(() => {
        setToken("");
        setMe(null);
      });
  }, []);

  useEffect(() => {
    refreshMe();
  }, [refreshMe]);

  useEffect(() => {
    const onPop = () => setTab(pathToTab(window.location.pathname));
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMobileMoreOpen(false);
    };
    window.addEventListener("popstate", onPop);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("popstate", onPop);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  function navigate(nextTab: string) {
    const item = NAV_ITEMS.find((n) => n.id === nextTab) || NAV_ITEMS[0];
    setTab(item.id);
    setMobileMoreOpen(false);
    const nextPath = withBase(item.path);
    if (window.location.pathname !== nextPath) {
      window.history.pushState({}, "", nextPath);
    }
    window.scrollTo({ top: 0, behavior: "smooth" });
  }

  const visibleItems = NAV_ITEMS.filter(
    (item) => item.id !== "admin" || me?.is_admin
  );
  const activeNav = NAV_ITEMS.find((n) => n.id === tab) || NAV_ITEMS[0];
  const isSecondaryTabActive = !MOBILE_PRIMARY_TABS.includes(
    tab as (typeof MOBILE_PRIMARY_TABS)[number]
  );

  const DesktopSidebar = () => (
    <div className="flex h-full flex-col bg-[var(--rail)]">
      {/* Brand */}
      <div className="flex h-14 items-center justify-between border-b px-4">
        <button
          type="button"
          onClick={() => navigate("home")}
          className="flex items-center gap-2.5 text-left cursor-pointer min-h-11"
        >
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-emerald-600 text-white font-bold shadow-xs">
            L
          </div>
          {!collapsed && (
            <div className="leading-tight">
              <div className="font-bold text-sm tracking-tight flex items-center gap-1.5">
                Lain42
                <Badge variant="emerald" className="px-1.5 py-0 text-[10px]">
                  v2
                </Badge>
              </div>
              <div className="text-[11px] text-muted-foreground">
                {i18n.t("brand.subtitle")}
              </div>
            </div>
          )}
        </button>
      </div>

      {/* Grouped Nav */}
      <nav className="flex-1 overflow-y-auto px-2.5 py-3 space-y-4">
        {NAV_GROUPS.map((grp) => {
          const items = visibleItems.filter((i) => i.group === grp.id);
          if (items.length === 0) return null;
          return (
            <div key={grp.id} className="space-y-1">
              {!collapsed && (
                <div className="px-3 pb-1 text-[11px] font-medium tracking-wide text-muted-foreground/80">
                  {i18n.t(`group.${grp.id}`, grp.label)}
                </div>
              )}
              {items.map((item) => {
                const active = tab === item.id;
                const labelText = i18n.t(`nav.${item.id}`, item.label);
                return (
                  <button
                    key={item.id}
                    type="button"
                    aria-current={active ? "page" : undefined}
                    onClick={() => navigate(item.id)}
                    title={collapsed ? labelText : undefined}
                    className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-sm font-medium transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
                      active
                        ? "bg-accent text-foreground shadow-2xs"
                        : "text-muted-foreground hover:bg-accent/70 hover:text-foreground"
                    }`}
                  >
                    <span className="flex items-center gap-2.5 truncate">
                      <span className={active ? "text-emerald-500" : ""}>
                        {item.icon}
                      </span>
                      {!collapsed && <span className="truncate">{labelText}</span>}
                    </span>
                    {!collapsed && (item.badgeKey || item.badge) && (
                      <span className="shrink-0 rounded-full bg-emerald-500/12 px-1.5 py-0.5 text-[10px] font-mono text-emerald-600 dark:text-emerald-400">
                        {item.badgeKey ? i18n.t(item.badgeKey) : item.badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          );
        })}

        {/* Member Ecosystem Quick Links */}
        {!collapsed && (
          <div className="space-y-1 pt-1 border-t">
            <div className="px-3 pt-2 pb-1 text-[11px] font-medium tracking-wide text-muted-foreground/80">
              {i18n.t("perks.section")}
            </div>
            <a
              href="https://moji.lilyco42.top"
              target="_blank"
              rel="noreferrer"
              className="flex items-center justify-between rounded-lg px-3 py-2 text-xs text-muted-foreground hover:bg-accent/70 hover:text-foreground transition-colors"
            >
              <span className="flex items-center gap-2.5 truncate">
                <BookOpen className="h-4 w-4 text-emerald-500 shrink-0" />
                <span className="truncate">{i18n.t("perks.moji")}</span>
              </span>
              <ExternalLink className="h-3 w-3 shrink-0 opacity-60" />
            </a>
            <a
              href="https://lain42.top/lyco-music/"
              target="_blank"
              rel="noreferrer"
              className="flex items-center justify-between rounded-lg px-3 py-2 text-xs text-muted-foreground hover:bg-accent/70 hover:text-foreground transition-colors"
            >
              <span className="flex items-center gap-2.5 truncate">
                <Music className="h-4 w-4 text-emerald-500 shrink-0" />
                <span className="truncate">{i18n.t("perks.music")}</span>
              </span>
              <ExternalLink className="h-3 w-3 shrink-0 opacity-60" />
            </a>
          </div>
        )}
      </nav>

      {/* Footer Classic Switch */}
      <div className="border-t p-2.5">
        <a
          href="https://lain42.top/"
          className="flex items-center justify-center gap-2 rounded-lg border bg-muted/40 px-3 py-2 text-xs text-muted-foreground hover:text-foreground hover:bg-accent transition-colors"
        >
          <ArrowLeftRight className="h-3.5 w-3.5 shrink-0" />
          {!collapsed && <span className="truncate">{i18n.t("classic.switch")}</span>}
        </a>
      </div>
    </div>
  );

  return (
    <div className="min-h-screen bg-background text-foreground flex">
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[60] focus:rounded-md focus:bg-primary focus:px-3 focus:py-2 focus:text-sm focus:text-primary-foreground"
      >
        {i18n.t("skip.content")}
      </a>
      {/* Desktop Sidebar */}
      <aside
        className={`hidden md:flex flex-col border-r shrink-0 transition-all duration-200 sticky top-0 h-screen ${
          collapsed ? "w-16" : "w-60"
        }`}
      >
        <DesktopSidebar />
      </aside>

      {/* Mobile Bottom Sheet ("更多") */}
      {mobileMoreOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={i18n.t("mobile.sheet.title")}
          className="fixed inset-0 z-50 md:hidden flex flex-col justify-end"
        >
          <div
            className="fixed inset-0 bg-black/55 backdrop-blur-xs"
            onClick={() => setMobileMoreOpen(false)}
          />
          <div className="relative z-10 max-h-[82vh] overflow-y-auto rounded-t-2xl border-t bg-[var(--rail)] p-4 pb-[calc(1.25rem+env(safe-area-inset-bottom))] shadow-2xl animate-rise">
            <div className="mx-auto mb-3 h-1 w-10 rounded-full bg-muted-foreground/30" />
            <div className="flex items-center justify-between pb-3 border-b">
              <div className="font-semibold text-sm">{i18n.t("mobile.sheet.title")}</div>
              <Button
                variant="ghost"
                size="icon"
                className="min-h-11 min-w-11"
                onClick={() => setMobileMoreOpen(false)}
                aria-label="Close"
              >
                <X className="h-5 w-5" />
              </Button>
            </div>

            <div className="mt-4 space-y-4">
              {NAV_GROUPS.map((grp) => {
                const items = visibleItems.filter((i) => i.group === grp.id);
                if (items.length === 0) return null;
                return (
                  <div key={grp.id}>
                    <div className="mb-2 text-xs font-medium text-muted-foreground">
                      {i18n.t(`group.${grp.id}`, grp.label)}
                    </div>
                    <div className="grid grid-cols-2 gap-2">
                      {items.map((item) => {
                        const active = tab === item.id;
                        const labelText = i18n.t(`nav.${item.id}`, item.label);
                        return (
                          <button
                            key={item.id}
                            type="button"
                            onClick={() => navigate(item.id)}
                            className={`flex items-center justify-between gap-2 rounded-xl border px-3 min-h-11 text-left text-sm font-medium transition-colors cursor-pointer ${
                              active
                                ? "border-emerald-500/50 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400"
                                : "bg-card text-foreground hover:bg-accent"
                            }`}
                          >
                            <span className="flex items-center gap-2 min-w-0">
                              <span className="shrink-0">{item.icon}</span>
                              <span className="truncate">{labelText}</span>
                            </span>
                            {(item.badgeKey || item.badge) && (
                              <span className="shrink-0 rounded-full bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-mono text-emerald-600 dark:text-emerald-400">
                                {item.badgeKey ? i18n.t(item.badgeKey) : item.badge}
                              </span>
                            )}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                );
              })}

              {/* 外部生态福利 */}
              <div>
                <div className="mb-2 text-xs font-medium text-muted-foreground">
                  {i18n.t("mobile.perks.title")}
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <a
                    href="https://moji.lilyco42.top"
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center justify-between gap-2 rounded-xl border bg-card px-3 min-h-11 text-sm font-medium hover:bg-accent"
                  >
                    <span className="flex items-center gap-2 min-w-0">
                      <BookOpen className="h-4 w-4 text-emerald-500 shrink-0" />
                      <span className="truncate">{i18n.t("perks.moji")}</span>
                    </span>
                    <ExternalLink className="h-3.5 w-3.5 shrink-0 opacity-60" />
                  </a>
                  <a
                    href="https://lain42.top/lyco-music/"
                    target="_blank"
                    rel="noreferrer"
                    className="flex items-center justify-between gap-2 rounded-xl border bg-card px-3 min-h-11 text-sm font-medium hover:bg-accent"
                  >
                    <span className="flex items-center gap-2 min-w-0">
                      <Music className="h-4 w-4 text-emerald-500 shrink-0" />
                      <span className="truncate">{i18n.t("perks.music")}</span>
                    </span>
                    <ExternalLink className="h-3.5 w-3.5 shrink-0 opacity-60" />
                  </a>
                </div>
              </div>

              {/* 主题与语言切换（移动端放进底部面板避免顶栏拥挤） */}
              <div className="grid grid-cols-1 gap-2">
                <div className="flex items-center justify-between gap-3 rounded-xl border bg-card px-3 py-2">
                  <span className="text-sm text-muted-foreground">
                    {i18n.t("mobile.appearance")}
                  </span>
                  <select
                    aria-label={i18n.t("mobile.appearance")}
                    className="min-h-11 rounded-lg border border-border bg-background px-3 text-base text-foreground"
                    value={theme.mode}
                    onChange={(event) => theme.select(event.target.value)}
                  >
                    <option value="system">{i18n.t("theme.system")}</option>
                    <option value="light">{i18n.t("theme.light")}</option>
                    <option value="dark">{i18n.t("theme.dark")}</option>
                  </select>
                </div>
                <div className="flex items-center justify-between gap-3 rounded-xl border bg-card px-3 py-2">
                  <span className="text-sm text-muted-foreground">
                    {i18n.t("mobile.language")}
                  </span>
                  <select
                    aria-label={i18n.t("mobile.language")}
                    className="min-h-11 rounded-lg border border-border bg-background px-3 text-base text-foreground"
                    value={i18n.mode}
                    onChange={(event) => i18n.select(event.target.value)}
                  >
                    <option value="system">{i18n.t("lang.system")}</option>
                    <option value="zh">{i18n.t("lang.zh")}</option>
                    <option value="en">{i18n.t("lang.en")}</option>
                  </select>
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Main Column */}
      <div className="flex-1 flex flex-col min-w-0">
        {/* Top Header */}
        <header className="sticky top-0 z-30 flex h-14 items-center justify-between gap-2 border-b bg-background/90 backdrop-blur-md px-3 sm:px-4 lg:px-6">
          <div className="flex items-center gap-2 min-w-0">
            <button
              type="button"
              onClick={() => navigate("home")}
              className="flex md:hidden h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-emerald-600 text-white font-bold text-sm cursor-pointer"
              aria-label="返回首页"
            >
              L
            </button>
            <Button
              variant="ghost"
              size="icon"
              className="hidden md:inline-flex"
              onClick={() => setCollapsed((c) => !c)}
              title={collapsed ? "展开侧边栏" : "收起侧边栏"}
            >
              {collapsed ? (
                <PanelLeftOpen className="h-4 w-4" />
              ) : (
                <PanelLeftClose className="h-4 w-4" />
              )}
            </Button>
            <div className="flex items-center gap-1.5 text-sm font-medium min-w-0">
              <span className="text-muted-foreground hidden sm:inline shrink-0">
                Lain42
              </span>
              <span className="text-muted-foreground hidden sm:inline">/</span>
              <span className="truncate font-semibold">
                {i18n.t(`nav.${activeNav.id}`, activeNav.label)}
              </span>
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            {me ? (
              <button
                type="button"
                onClick={() => navigate("account")}
                className="flex items-center gap-1.5 rounded-full border bg-card px-2.5 sm:px-3 min-h-9 text-xs hover:bg-accent transition-colors cursor-pointer max-w-[180px] sm:max-w-none"
              >
                <Wallet className="h-3.5 w-3.5 text-emerald-500 shrink-0" />
                <span className="font-mono font-semibold text-emerald-600 dark:text-emerald-400 shrink-0">
                  {me.points.paid_balance}
                </span>
                <span className="text-muted-foreground hidden sm:inline shrink-0">
                  {i18n.t("wallet.paidBonus", { bonus: me.points.bonus_balance })}
                </span>
                <span className="border-l pl-1.5 sm:pl-2 font-medium truncate">
                  {me.username}
                </span>
              </button>
            ) : (
              <Button
                size="sm"
                variant="emerald"
                className="min-h-9"
                onClick={() => navigate("account")}
              >
                <Sparkles className="h-3.5 w-3.5" />
                <span>{i18n.t("auth.login")}</span>
              </Button>
            )}

            <select
              aria-label="Language"
              className="hidden sm:block h-9 shrink-0 rounded-md border border-border bg-card px-2 text-xs text-foreground focus-visible:ring-2 focus-visible:ring-ring"
              value={i18n.mode}
              onChange={(event) => i18n.select(event.target.value)}
            >
              <option value="system">{i18n.t("lang.system")}</option>
              <option value="zh">{i18n.t("lang.zh")}</option>
              <option value="en">{i18n.t("lang.en")}</option>
            </select>

            <select
              aria-label="主题"
              className="hidden sm:block h-9 shrink-0 rounded-md border border-border bg-card px-2 text-xs text-foreground focus-visible:ring-2 focus-visible:ring-ring"
              value={theme.mode}
              onChange={(event) => theme.select(event.target.value)}
            >
              <option value="system">{i18n.t("theme.system")}</option>
              <option value="light">{i18n.t("theme.light")}</option>
              <option value="dark">{i18n.t("theme.dark")}</option>
            </select>
          </div>
        </header>

        {/* Main Content */}
        <main
          id="main-content"
          tabIndex={-1}
          className="flex-1 p-3 sm:p-4 lg:p-6 pb-24 md:pb-6 max-w-6xl w-full mx-auto min-w-0 animate-rise focus:outline-none"
        >
          <Suspense
            fallback={
              <div className="flex items-center justify-center gap-2 py-20 text-sm text-muted-foreground">
                <Loader2 className="h-4 w-4 animate-spin text-emerald-500" />
                <span>{i18n.t("loading.module")}</span>
              </div>
            }
          >
            {tab === "home" && <HomePage onNavigate={navigate} />}
            {tab === "membership" && (
              <MembershipPage
                me={me}
                onRefreshMe={refreshMe}
                onNavigate={navigate}
              />
            )}
            {tab === "vpn" && (
              <VpnPage
                me={me}
                onRefreshMe={refreshMe}
                onNavigate={navigate}
              />
            )}
            {tab === "shop" && (
              <ShopPage
                me={me}
                onRefreshMe={refreshMe}
                onNeedAuth={() => navigate("account")}
              />
            )}
            {tab === "downloads" && <DownloadsPage />}
            {tab === "models" && <ModelsPage />}
            {tab === "account-pool" && (
              <AccountPoolPage me={me} onNeedAuth={() => navigate("account")} />
            )}
            {tab === "my-agent" && (
              <MyAgentPage
                me={me}
                onNeedAuth={() => navigate("account")}
                onOpenApiKeys={() => navigate("api-keys")}
              />
            )}
            {tab === "moss" && (
              <MossStudioPage me={me} onNeedAuth={() => navigate("account")} />
            )}
            {tab === "api-keys" && (
              <ApiKeysPage me={me} onNeedAuth={() => navigate("account")} />
            )}
            {tab === "account" && (
              <AccountPage me={me} onRefreshMe={refreshMe} />
            )}
            {tab === "tool" && (
              <ToolsPage
                onOpenOperations={
                  me?.is_admin ? () => navigate("admin") : undefined
                }
              />
            )}
            {tab === "campus" && <CampusServicePage />}
            {tab === "admin" && (
              <OperationsPage me={me} onNeedAuth={() => navigate("account")} />
            )}
          </Suspense>
        </main>

        {/* Footer */}
        <footer className="hidden md:flex border-t py-4 px-6 text-xs text-muted-foreground flex-row items-center justify-between gap-2">
          <div>
            © {new Date().getFullYear()} Lain42 Cloud ·{" "}
            {import.meta.env.VITE_BRAND_HOST ||
              (import.meta.env.VITE_PUBLIC_BASE ? "lain42.top" : "dev.lain42.top")}{" "}
            {i18n.t("footer.tagline")}
          </div>
          <div className="flex items-center gap-4">
            <a
              href="https://moji.lilyco42.top"
              target="_blank"
              rel="noreferrer"
              className="hover:text-foreground transition-colors"
            >
              {i18n.t("perks.moji")}
            </a>
            <a
              href="https://lain42.top/lyco-music/"
              target="_blank"
              rel="noreferrer"
              className="hover:text-foreground transition-colors"
            >
              {i18n.t("perks.music")}
            </a>
            <a
              href="https://lain42.top/"
              className="hover:text-foreground transition-colors"
            >
              {i18n.t("classic.switch")}
            </a>
          </div>
        </footer>
      </div>

      {/* Mobile Fixed Bottom Tab Bar */}
      <nav
        aria-label="移动端主导航"
        className="fixed bottom-0 inset-x-0 z-40 md:hidden border-t bg-[var(--rail)]/95 backdrop-blur-md pb-[env(safe-area-inset-bottom)]"
      >
        <div className="grid grid-cols-5 h-14">
          {MOBILE_PRIMARY_TABS.map((id) => {
            const item = NAV_ITEMS.find((n) => n.id === id);
            if (!item) return null;
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => navigate(item.id)}
                className={`flex flex-col items-center justify-center gap-0.5 min-h-11 text-[11px] font-medium transition-colors cursor-pointer ${
                  active
                    ? "text-emerald-600 dark:text-emerald-400"
                    : "text-muted-foreground"
                }`}
              >
                {item.icon}
                <span className="truncate max-w-full px-0.5">
                  {i18n.t(`nav.${item.id}.short`, item.shortLabel || item.label)}
                </span>
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => setMobileMoreOpen(true)}
            className={`flex flex-col items-center justify-center gap-0.5 min-h-11 text-[11px] font-medium transition-colors cursor-pointer ${
              isSecondaryTabActive || mobileMoreOpen
                ? "text-emerald-600 dark:text-emerald-400"
                : "text-muted-foreground"
            }`}
          >
            <Grid2x2 className="h-4 w-4" />
            <span>{i18n.t("nav.more")}</span>
          </button>
        </div>
      </nav>
    </div>
  );
}
