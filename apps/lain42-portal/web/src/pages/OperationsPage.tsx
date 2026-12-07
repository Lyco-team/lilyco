import { useEffect, useRef, useState } from "react";
import { Activity, ArrowUpRight, BarChart3, Database, Globe, LayoutGrid, Package, RefreshCw, Share2, Users, Wallet } from "lucide-react";
import { Area, AreaChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { apiFetch, type MeResponse } from "../lib/api";
import { AdminReferralsTab } from "../components/AdminReferralsTab";
import { AdminUsersTab } from "../components/AdminUsersTab";
import { AdminAnalyticsPage } from "./AdminAnalyticsPage";
import "./operations.css";

interface Breakdown { key: string; count: number }
interface ProductOrders { code: string; orders: number; points: number }
interface Day { day_unix: number; views: number; registrations: number; paid_orders: number }
interface Overview {
  site: string;
  period: { days: number; start_unix: number; end_unix: number };
  commerce: {
    users: { total: number; registered: number; active: number };
    points: { paid_balance: number; bonus_balance: number; order_points: number };
    orders: number;
    products: ProductOrders[];
  };
  activity: { timeline: Day[]; pages: Breakdown[]; systems: Breakdown[]; regions: Breakdown[] };
  system: { environment: string; version: string; platform: string; uptime_secs: number; db_latency_ms: number; region_enabled: boolean };
}
interface CatalogProduct {
  code: string; name: string; points_price: number; price_cny: number | null;
  sale_open: boolean | null; duration_days: number | null; traffic_gb: number | null;
}
type CatalogState = "matched" | "different" | "dev_only" | "classic_only" | "unverified";
interface CatalogComparison {
  fetched_unix: number; classic_available: boolean;
  rows: { code: string; dev: CatalogProduct | null; classic: CatalogProduct | null; state: CatalogState }[];
}

const SECTIONS = [
  { id: "overview", label: "总览", icon: LayoutGrid },
  { id: "users", label: "用户", icon: Users },
  { id: "products", label: "商品", icon: Package },
  { id: "points", label: "积分", icon: Wallet },
  { id: "activity", label: "行为", icon: Activity },
  { id: "system", label: "系统", icon: Database },
  { id: "regions", label: "地区", icon: Globe },
  { id: "downloads", label: "下载分析", icon: BarChart3 },
  { id: "referrals", label: "分销返佣", icon: Share2 },
] as const;
type Section = (typeof SECTIONS)[number]["id"];

const number = new Intl.NumberFormat("zh-CN");
const dayLabel = new Intl.DateTimeFormat("zh-CN", { month: "numeric", day: "numeric", timeZone: "UTC" });
const timeLabel = new Intl.DateTimeFormat("zh-CN", { dateStyle: "short", timeStyle: "short", timeZone: "UTC" });
const regionLabel = new Intl.DisplayNames("zh-CN", { type: "region" });
const pageNames: Record<string, string> = {
  home: "首页", vpn: "极速专线", shop: "积分商城", downloads: "下载中心", models: "AI 模型",
  account: "账户", tool: "开发者工具", campus: "校园服务", "account-pool": "账号池",
  "my-agent": "我的 Agent", "api-keys": "API Key",
};
const catalogState: Record<CatalogState, string> = {
  matched: "目录一致", different: "存在差异", dev_only: "仅 dev", classic_only: "仅主站", unverified: "待核对",
};

function formatDate(unix: number) {
  return timeLabel.format(new Date(unix * 1000));
}

function Metric({ label, value, description }: { label: string; value: number; description: string }) {
  return <article className="ops-card ops-metric">
    <div className="ops-muted">{label}</div>
    <strong>{number.format(value)}</strong>
    <div className="ops-muted">{description}</div>
  </article>;
}

function Empty({ children }: { children: React.ReactNode }) {
  return <div className="ops-empty">{children}</div>;
}

function BreakdownList({ title, items, label }: { title: string; items: Breakdown[]; label?: (key: string) => string }) {
  const total = items.reduce((sum, item) => sum + item.count, 0);
  return <article className="ops-card">
    <h2>{title}</h2>
    {total === 0 ? <Empty>所选时段暂无数据</Empty> : <ul className="ops-breakdown">
      {items.map((item) => <li key={item.key}>
        <div><span>{label?.(item.key) ?? item.key}</span><span className="ops-mono">{number.format(item.count)} · {(item.count * 100 / total).toFixed(1)}%</span></div>
        <div className="ops-progress" aria-hidden="true"><span style={{ width: item.count * 100 / total + "%" }} /></div>
      </li>)}
    </ul>}
  </article>;
}

function Trend({ days }: { days: Day[] }) {
  const [metric, setMetric] = useState<"views" | "registrations" | "paid_orders">("views");
  const labels = { views: "页面访问", registrations: "新注册", paid_orders: "已支付订单" };
  return <article className="ops-card">
    <div className="ops-section-heading">
      <div><h2>每日趋势</h2><p className="ops-muted">按 UTC 自然日 · 当天数据持续累积</p></div>
      <label className="ops-field">指标
        <select value={metric} onChange={(event) => setMetric(event.target.value as typeof metric)}>
          <option value="views">页面访问</option><option value="registrations">新注册</option><option value="paid_orders">已支付订单</option>
        </select>
      </label>
    </div>
    {days.some((item) => item[metric] > 0) ?
      <div className="ops-chart">
        <ResponsiveContainer width="100%" height="100%" minWidth={0}>
          <AreaChart data={days} accessibilityLayer margin={{ top: 14, right: 14, left: 0, bottom: 4 }}>
            <defs><linearGradient id="ops-chart-fill" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stopColor="var(--ops-accent)" stopOpacity={0.24} /><stop offset="100%" stopColor="var(--ops-accent)" stopOpacity={0.02} /></linearGradient></defs>
            <CartesianGrid vertical={false} stroke="var(--ops-line)" />
            <XAxis dataKey="day_unix" tickFormatter={(value) => dayLabel.format(new Date(Number(value) * 1000))} tick={{ fill: "var(--ops-muted)", fontSize: 11 }} axisLine={false} tickLine={false} minTickGap={22} />
            <YAxis width={42} allowDecimals={false} tick={{ fill: "var(--ops-muted)", fontSize: 11 }} axisLine={false} tickLine={false} />
            <Tooltip labelFormatter={(value) => dayLabel.format(new Date(Number(value) * 1000))} contentStyle={{ background: "var(--ops-surface)", border: "1px solid var(--ops-line)", borderRadius: 8, color: "var(--ops-ink)" }} />
            <Area dataKey={metric} name={labels[metric]} type="monotone" stroke="var(--ops-accent)" strokeWidth={2} fill="url(#ops-chart-fill)" isAnimationActive={false} />
          </AreaChart>
        </ResponsiveContainer>
      </div> : <Empty>所选时段暂无{labels[metric]}记录</Empty>}
  </article>;
}

function ProductOrdersList({ items }: { items: ProductOrders[] }) {
  return <article className="ops-card">
    <h2>已支付订单 · 按商品</h2>
    {items.length ? <ul className="ops-list">
      {items.map((row) => <li key={row.code}><span className="ops-mono">{row.code}</span><span>{number.format(row.orders)} 笔 · {number.format(row.points)} 分</span></li>)}
    </ul> : <Empty>所选时段暂无已支付订单</Empty>}
  </article>;
}

function CatalogPanel({ orders }: { orders: ProductOrders[] }) {
  const [data, setData] = useState<CatalogComparison>();
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [differences, setDifferences] = useState(false);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const abort = new AbortController();
    setError("");
    apiFetch<CatalogComparison>("/api/admin/catalog-comparison", { signal: abort.signal })
      .then(setData).catch(() => { if (!abort.signal.aborted) setError("商品目录暂时无法读取"); });
    return () => abort.abort();
  }, [revision]);
  const search = query.trim().toLowerCase();
  const rows = data?.rows.filter((row) => (!differences || row.state !== "matched")
    && [row.code, row.dev?.name, row.classic?.name].some((part) => part?.toLowerCase().includes(search)));
  return <div className="ops-stack">
    <article className="ops-card">
      <div className="ops-section-heading">
        <div><h2>两站商品目录</h2><p className="ops-muted">按商品编码比对价格、上下架、有效期与流量。订单仍按当前站点统计。</p></div>
        <button className="ops-button" onClick={() => setRevision((value) => value + 1)}>重新比对</button>
      </div>
      {error && <p role="alert">{error}</p>}
      {!data && !error && <Empty>正在读取商品目录…</Empty>}
      {data && <>
        <p className="ops-muted">{data.classic_available ? "已读取 lain42.top 公开目录" : "主站目录暂时不可用，差异待核对"} · {formatDate(data.fetched_unix)} UTC</p>
        <div className="ops-section-heading">
          <label className="ops-field">搜索商品<input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="名称或商品编码" /></label>
          <label className="ops-check"><input type="checkbox" checked={differences} onChange={(event) => setDifferences(event.target.checked)} />仅看差异</label>
        </div>
        {!rows?.length ? <Empty>没有符合筛选条件的商品</Empty> : <ul className="ops-list ops-catalog">
          {rows.map((row) => <li key={row.code}>
            <div><strong>{row.dev?.name ?? row.classic?.name}</strong><div className="ops-muted ops-mono">{row.code}</div></div>
            <CatalogCell domain="dev.lain42.top" product={row.dev} missing="未上架" />
            <CatalogCell domain="lain42.top" product={row.classic} missing={data.classic_available ? "未上架" : "待核对"} />
            <span className="ops-status">{catalogState[row.state]}</span>
          </li>)}
        </ul>}
      </>}
    </article>
    <ProductOrdersList items={orders} />
  </div>;
}

function CatalogCell({ domain, product, missing }: { domain: string; product: CatalogProduct | null; missing: string }) {
  return <div><div className="ops-muted">{domain}</div>
    {product ? <><strong>{number.format(product.points_price)} 分{product.price_cny != null ? " · ¥" + product.price_cny : ""}</strong>
      <div className="ops-muted">{[product.sale_open === false ? "停售" : product.sale_open === true ? "在售" : "", product.duration_days && product.duration_days + " 天", product.traffic_gb && product.traffic_gb + " GB"].filter(Boolean).join(" · ")}</div></> : <span>{missing}</span>}
  </div>;
}

function SystemPanel({ data }: { data: Overview }) {
  const system = data.system;
  return <article className="ops-card">
    <h2>服务运行信息</h2>
    <dl className="ops-list">
      <div><dt>服务环境</dt><dd>{data.site} · {system.environment}</dd></div>
      <div><dt>版本 / 平台</dt><dd>{system.version} · {system.platform}</dd></div>
      <div><dt>运行时长</dt><dd>{number.format(Math.floor(system.uptime_secs / 60))} 分钟</dd></div>
      <div><dt>Turso 查询延迟</dt><dd>{system.db_latency_ms.toFixed(2)} ms</dd></div>
      <div><dt>地区采集</dt><dd>{system.region_enabled ? "已加载地区数据库" : "地区数据库未启用"}</dd></div>
    </dl>
  </article>;
}

function ServiceHandoffs() {
  return <article className="ops-card">
    <h2>两站服务交接</h2>
    <dl className="ops-list">
      <div><dt>账户、积分和订单</dt><dd>本页统计 dev 账本。<a className="underline" href="https://lain42.top/account">主站账户入口</a></dd></div>
      <div><dt>校园跑</dt><dd>主站发放畅跑卡权益。<a className="underline" href="https://lain42.top/shop">主站商城</a></dd></div>
      <div><dt>代理服务</dt><dd>从原购买站点续费和更新订阅。<a className="underline" href="https://lain42.top/sub/">主站订阅中心</a></dd></div>
      <div><dt>节点检测</dt><dd>dev 展示主站公开的网关连通性结果。<a className="underline" href="https://lain42.top/studio/api/proxy/site-quality">主站站点探测</a></dd></div>
    </dl>
  </article>;
}

function OverviewPanels({ data }: { data: Overview }) {
  const { commerce, activity } = data;
  const views = activity.timeline.reduce((sum, day) => sum + day.views, 0);
  return <div className="ops-stack">
    <div className="ops-grid ops-grid-four">
      <Metric label="账户总数" value={commerce.users.total} description="当前站点累计" />
      <Metric label="新注册" value={commerce.users.registered} description="所选时段" />
      <Metric label="页面访问" value={views} description="访问次数，含匿名" />
      <Metric label="已支付订单" value={commerce.orders} description="所选时段创建的已支付订单" />
    </div>
    <Trend days={activity.timeline} />
    <div className="ops-grid ops-grid-two">
      <BreakdownList title="入口访问排行" items={activity.pages} label={(key) => pageNames[key] ?? key} />
      <ProductOrdersList items={commerce.products} />
    </div>
  </div>;
}

export function OperationsPage({ me, onNeedAuth }: { me: MeResponse | null; onNeedAuth: () => void }) {
  const [section, setSection] = useState<Section>("overview");
  const [days, setDays] = useState(30);
  const [revision, setRevision] = useState(0);
  const [data, setData] = useState<Overview>();
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const sectionHeading = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!me?.is_admin) return;
    const abort = new AbortController();
    setLoading(true);
    setError("");
    apiFetch<Overview>("/api/admin/overview?days=" + days, { signal: abort.signal })
      .then(setData)
      .catch((reason: Error) => { if (!abort.signal.aborted) { setData(undefined); setError(reason.message); } })
      .finally(() => { if (!abort.signal.aborted) setLoading(false); });
    return () => abort.abort();
  }, [me, days, revision]);

  return <div className="operations">
    <header className="ops-header">
      <div><h1>运营管理</h1><p className="ops-muted">账户、交易和访问数据 · {data?.site ?? "dev.lain42.top"}</p></div>
      <a className="ops-button" href="https://lain42.top/" target="_blank" rel="noreferrer">打开主站 <ArrowUpRight size={16} /></a>
    </header>
    {!me?.is_admin ? <article className="ops-card"><h2>管理员登录</h2><p className="ops-muted">请使用有管理权限的站点账户登录。已有普通会话时，请先退出再登录。</p><button className="ops-button" onClick={onNeedAuth}>前往账户</button></article> : <>
      <nav className="ops-nav" aria-label="运营管理分区">
        {SECTIONS.map(({ id, label, icon: Icon }) => <button className="ops-button" key={id}
          aria-pressed={section === id} onClick={() => { setSection(id); sectionHeading.current?.focus(); }}>
          <Icon size={17} aria-hidden="true" /> {label}
        </button>)}
      </nav>
      <section ref={sectionHeading} tabIndex={-1} className="ops-stack" aria-busy={loading}>
        <div className="ops-section-heading">
          <div><h2>{SECTIONS.find((item) => item.id === section)?.label}</h2>
            {data && <p className="ops-muted">数据截至 {formatDate(data.period.end_unix - 1)} UTC</p>}</div>
          <div className="ops-toolbar">
            <label className="ops-field">统计范围<select value={days} onChange={(event) => setDays(Number(event.target.value))}>
              <option value={7}>最近 7 天</option><option value={30}>最近 30 天</option><option value={90}>最近 90 天</option>
            </select></label>
            <button className="ops-button" onClick={() => setRevision((value) => value + 1)} disabled={loading}><RefreshCw size={16} /> 刷新</button>
          </div>
        </div>
        {error && <p className="ops-card" role="alert">{error}</p>}
        {loading && <p className="ops-muted" role="status">正在读取数据…</p>}
        {data && !loading && <>
          {section === "overview" && <OverviewPanels data={data} />}
          {section === "users" && <><div className="ops-grid ops-grid-two">
            <Metric label="账户总数" value={data.commerce.users.total} description="当前站点累计" />
            <Metric label="活跃登录账户" value={data.commerce.users.active} description="所选时段内有访问记录的唯一账户" />
          </div><AdminUsersTab /></>}
          {section === "products" && <CatalogPanel orders={data.commerce.products} />}
          {section === "points" && <><div className="ops-grid ops-grid-two">
            <Metric label="付费积分余额" value={data.commerce.points.paid_balance} description="所有账户当前余额合计" />
            <Metric label="赠送积分余额" value={data.commerce.points.bonus_balance} description="所有账户当前余额合计" />
          </div><ProductOrdersList items={data.commerce.products} /></>}
          {section === "activity" && <><Trend days={data.activity.timeline} /><BreakdownList title="访问页面" items={data.activity.pages} label={(key) => pageNames[key] ?? key} /></>}
          {section === "system" && <><SystemPanel data={data} /><ServiceHandoffs /><BreakdownList title="访问者操作系统" items={data.activity.systems} label={(key) => key === "unknown" ? "未知" : key} /></>}
          {section === "regions" && <><p className="ops-muted">{data.system.region_enabled ? <>按连接来源估算国家或地区，仅保存地区代码。 <a className="underline" href="https://db-ip.com/">IP Geolocation by DB-IP</a></> : "地区数据库未启用，访问归属记为未知。"}</p>
            <BreakdownList title="访问国家和地区" items={data.activity.regions} label={(key) => key === "unknown" ? "未知" : (regionLabel.of(key) ?? key)} /></>}
          {section === "downloads" && <AdminAnalyticsPage me={me} onNeedAuth={onNeedAuth} initialTab="analytics" />}
          {section === "referrals" && <AdminReferralsTab />}
        </>}
      </section>
    </>}
  </div>;
}
