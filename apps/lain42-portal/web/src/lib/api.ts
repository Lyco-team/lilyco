export interface Announcement {
  id: number;
  published_date: string;
  title: string;
  summary: string;
  link_url: string;
  pinned: boolean;
}

export interface AiModel {
  id: string;
  display_name: string;
  provider: string;
  group_name: string;
  category: string;
  input_credits_per_m: number;
  output_credits_per_m: number;
  available: boolean;
  latency_ms: number;
  note: string;
}

export interface StudioProduct {
  code: string;
  name: string;
  desc: string;
  points_price: number;
  price_cny?: number;
  price_usdt?: number;
  duration_days?: number;
  traffic_gb?: number;
  sale_open?: boolean;
  delivery_kind?: string;
}

export interface DownloadItem {
  slug: string;
  name: string;
  repo: string;
  category: string;
  stars: number;
  version: string;
  platform: string;
  summary: string;
  asset_name: string;
  asset_size_bytes?: number;
  quark_url: string;
  github_release_url: string;
  github_download_url?: string;
  download_count: number;
}

export interface MirrorLink {
  id: string;
  label: string;
  url: string;
  recommended: boolean;
}

export interface ResolvedAsset {
  name: string;
  os: "win" | "mac" | "linux" | "android" | "ios" | "other" | string;
  arch: "x64" | "arm64" | "x86" | "universal" | string;
  ext: string;
  size_bytes: number;
  is_auxiliary: boolean;
  mirrors: MirrorLink[];
}

export interface ReleaseAssetsResponse {
  slug: string;
  name: string;
  repo: string;
  version: string;
  release_url: string;
  quark_url: string;
  source: "github_live" | "catalog_fallback" | string;
  assets: ResolvedAsset[];
}

export interface ProxyQualityNode {
  name: string;
  region: string;
  protocol: string;
  state: "reachable" | "unreachable" | "unverified" | "unknown";
  latency_ms: number | null;
  jitter_ms: number | null;
}

export interface ProxyQualityReport {
  source: string;
  tested_at: string | null;
  measurement: string | null;
  stale: boolean;
  nodes: ProxyQualityNode[];
}

export interface OfficialProxyAudit {
  checked_unix: number;
  rows: {
    region: string;
    protocol: string;
    state: "approved" | "https_failed" | "slow";
    elapsed_ms: number | null;
  }[];
}

export interface UserPoints {
  balance: number;
  paid_balance: number;
  bonus_balance: number;
}

export interface UserEntitlementMeta {
  sub_url?: string;
  traffic_gb?: number;
  expires_at?: string;
  panel_username?: string;
  purchase_product?: string;
}

export interface UserEntitlement {
  product: string;
  license_key: string;
  status: string;
  expires_at?: string;
  created_at?: number;
  meta?: UserEntitlementMeta;
}

export interface MeResponse {
  ok: boolean;
  is_admin?: boolean;
  username: string;
  email: string;
  points: UserPoints;
  entitlements: UserEntitlement[];
  orders?: OrderRecord[];
}

export interface OrderRecord {
  order_no: string;
  product: string;
  status: string;
  payment_method?: string;
  points_delta?: number;
  points_amount?: number;
  created_at: string | number;
}

const TOKEN_KEY = import.meta.env.VITE_TOKEN_KEY || "lain42_studio_token";
const ADMIN_TOKEN_KEY = TOKEN_KEY + "_admin";
const INVITE_REF_KEY = "lain42_pending_ref";

export interface PayoutRule {
  min_payout_cents: number;
  points_per_yuan: number;
  share_base_url: string;
}

export interface TierSpec {
  id: "plus" | "pro" | "ultra" | string;
  name: string;
  name_en?: string;
  badge: string;
  badge_en?: string;
  split_label: string;
  split_label_en?: string;
  commission_bps: number;
  platform_bps: number;
  monthly_price_cny: number;
  recommended_product: string;
  quota_label?: string;
  quota_label_en?: string;
  devices_label?: string;
  devices_label_en?: string;
  ip_type_label?: string;
  ip_type_label_en?: string;
  product_codes: string[];
  highlights: string[];
  highlights_en?: string[];
}

export interface PerkSpec {
  id: string;
  title: string;
  title_en?: string;
  subtitle: string;
  subtitle_en?: string;
  url: string;
  min_tier: string;
  badge: string;
  badge_en?: string;
  external: boolean;
}

export interface MembershipConfig {
  payout: PayoutRule;
  tiers: TierSpec[];
  perks: PerkSpec[];
}

export interface ReferralProfile {
  user_id: number;
  invite_code: string;
  referrer_user_id: number | null;
  commission_balance_cents: number;
  total_earned_cents: number;
  total_withdrawn_cents: number;
  created_unix: number;
}

export interface InvitedUserSummary {
  username: string;
  joined_unix: number;
  orders_count: number;
  commission_cents: number;
}

export interface ReferralCommission {
  id: number;
  order_no: string;
  referrer_user_id: number;
  buyer_user_id: number;
  buyer_username: string;
  product_code: string;
  membership_tier: string;
  order_amount_cents: number;
  commission_bps: number;
  commission_cents: number;
  status: string;
  created_unix: number;
}

export interface ReferralPayout {
  id: number;
  user_id: number;
  username: string;
  amount_cents: number;
  payout_method: string;
  payout_account: string;
  status: string;
  admin_note: string;
  created_unix: number;
  updated_unix: number;
}

export interface ReferralDashboard {
  username: string;
  membership_tier: "free" | "plus" | "pro" | "ultra" | string;
  active_products: string[];
  profile: ReferralProfile;
  share_url: string;
  referrer_username: string | null;
  invited_count: number;
  invited_users: InvitedUserSummary[];
  commissions: ReferralCommission[];
  payouts: ReferralPayout[];
}

export interface AdminReferralOverview {
  total_promoters: number;
  total_bound_users: number;
  total_commission_cents: number;
  pending_payout_cents: number;
  recent_commissions: ReferralCommission[];
  payouts: ReferralPayout[];
}

export function captureInviteCodeFromUrl(): string {
  try {
    const url = new URL(window.location.href);
    const ref = (
      url.searchParams.get("ref") ||
      url.searchParams.get("invite") ||
      ""
    )
      .trim()
      .toUpperCase();
    if (ref.length >= 4 && ref.length <= 32) {
      localStorage.setItem(INVITE_REF_KEY, ref);
      // 静默捕获后清理地址栏参数，避免被邀请方全程看到推广参数
      url.searchParams.delete("ref");
      url.searchParams.delete("invite");
      window.history.replaceState({}, "", url.pathname + url.search + url.hash);
      return ref;
    }
  } catch {
    // ignore storage errors
  }
  return getSavedInviteCode();
}

export function getSavedInviteCode(): string {
  try {
    return localStorage.getItem(INVITE_REF_KEY) || "";
  } catch {
    return "";
  }
}

export function clearSavedInviteCode(): void {
  try {
    localStorage.removeItem(INVITE_REF_KEY);
  } catch {
    // ignore
  }
}

export function getToken(): string {
  return localStorage.getItem(TOKEN_KEY) || "";
}

export function getPoolApiBase(): string {
  return import.meta.env.VITE_POOL_API_BASE || "/api/pool/api/v1";
}

export function poolApiPath(path: string): string {
  const base = getPoolApiBase().replace(/\/+$/, "");
  const suffix = path.startsWith("/") ? path : `/${path}`;
  return `${base}${suffix}`;
}

export function setToken(token: string, adminToken?: string): void {
  if (token) localStorage.setItem(TOKEN_KEY, token);
  else localStorage.removeItem(TOKEN_KEY);
  if (token && adminToken) {
    localStorage.setItem(ADMIN_TOKEN_KEY, adminToken);
    sessionStorage.setItem(ADMIN_TOKEN_KEY, adminToken);
  } else {
    localStorage.removeItem(ADMIN_TOKEN_KEY);
    sessionStorage.removeItem(ADMIN_TOKEN_KEY);
  }
}

export async function apiFetch<T>(
  path: string,
  options: RequestInit = {}
): Promise<T> {
  const headers: Record<string, string> = {
    ...(options.body ? { "Content-Type": "application/json" } : {}),
    ...(options.headers as Record<string, string>),
  };
  const tok = getToken();
  if (tok && !headers["Authorization"]) {
    headers["Authorization"] = `Bearer ${tok}`;
  }
  if (path.startsWith("/api/admin/") || path === "/studio/api/me") {
    const adminToken =
      localStorage.getItem(ADMIN_TOKEN_KEY) ||
      sessionStorage.getItem(ADMIN_TOKEN_KEY);
    if (adminToken) headers["X-Admin-Session"] = adminToken;
  }
  const resp = await fetch(path, { ...options, headers });
  const data = (await resp.json().catch(() => ({}))) as T & {
    detail?: string;
    error?: string | { message?: string; code?: string };
  };
  if (!resp.ok) {
    const message =
      (typeof data.error === "string" ? data.error : data.error?.message) ||
      data.detail ||
      (resp.status === 403 && path.startsWith("/api/admin/") ? "管理员会话无效或已过期，请重新登录" : undefined) ||
      `请求失败 (${resp.status})`;
    throw new Error(message);
  }
  return data;
}
