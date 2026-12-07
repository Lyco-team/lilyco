import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

export type LocaleMode = "system" | "zh" | "en";
export type ResolvedLocale = "zh" | "en";

const LOCALE_KEY = "lain42_locale_mode";

const DICT: Record<ResolvedLocale, Record<string, string>> = {
  zh: {
    "brand.subtitle": "极速专线 · 会员生态",
    "skip.content": "跳到主要内容",
    "group.guest": "访客与探索",
    "group.user": "用户中心",
    "group.developer": "开发者",
    "group.admin": "管理员",
    "nav.home": "总览面板",
    "nav.home.short": "总览",
    "nav.membership": "会员与分销",
    "nav.membership.short": "会员",
    "nav.vpn": "极速专线",
    "nav.vpn.short": "专线",
    "nav.shop": "积分商城",
    "nav.shop.short": "商城",
    "nav.models": "AI 模型中转",
    "nav.downloads": "免费下载库",
    "nav.moss": "MOSS 绘梦",
    "nav.tool": "开发者工具",
    "nav.campus": "校园服务",
    "nav.account": "账户与工单",
    "nav.api-keys": "API Key",
    "nav.account-pool": "我的账号池",
    "nav.my-agent": "我的 Agent",
    "nav.admin": "运营管理",
    "nav.more": "更多",
    "badge.split64": "64分成",
    "badge.mossPrice": "10分/张",
    "perks.section": "会员生态福利",
    "perks.moji": "Moji 免费漫画",
    "perks.music": "Lyco Music 无损音乐",
    "classic.switch": "经典版 lain42.top",
    "auth.login": "登录",
    "wallet.paidBonus": "付费 / {bonus} 赠",
    "theme.system": "跟随系统",
    "theme.light": "浅色",
    "theme.dark": "深色",
    "lang.system": "语言: 自动",
    "lang.zh": "中文",
    "lang.en": "English",
    "mobile.sheet.title": "全部功能与会员福利",
    "mobile.perks.title": "会员免费福利直达",
    "mobile.appearance": "外观主题",
    "mobile.language": "界面语言",
    "loading.module": "正在加载模块...",
    "footer.tagline": "商业化会员控制台",

    // MembershipPage full i18n
    "vip.badge.system": "用户中心 · 会员体系与邀请裂变",
    "vip.badge.current": "当前身份：",
    "vip.tier.free": "普通用户",
    "vip.tier.plus": "Plus 会员",
    "vip.tier.pro": "Pro 会员",
    "vip.tier.ultra": "Ultra 高级会员",
    "vip.hero.title": "Lain42 会员卡权益与 VPN 分销计划",
    "vip.hero.desc.prefix": "开通即享极速专线、Moji 免费漫画与 Lyco Music 无损音乐；邀请好友购买 VPN / 会员最高享 ",
    "vip.hero.desc.highlight": "64 分成（40% 实付返佣）",
    "vip.hero.desc.suffix": "。",
    "vip.cta.upgrade": "立即开通 Ultra / 升级会员",
    "vip.cta.loginCode": "登录查看邀请码",
    "vip.loading": "加载会员与分销方案...",
    "vip.tiers.title": "会员等级与利润分成阶梯",
    "vip.tiers.subtitle": "实付订单自动按套餐等级结算佣金，杜绝赠分套利，支持秒转站内实付积分或提现",
    "vip.tiers.currentBadge": "当前等级",
    "vip.tiers.perMonth": "/ 月起",
    "vip.tiers.splitLabel": "利润分成比例",
    "vip.tiers.splitRatio": "推广 {promoter}% / 平台 {platform}%",
    "vip.tiers.buyBtn": "立即购买 {name}",

    // Entitlements comparison table
    "vip.matrix.title": "会员卡权益对比一览",
    "vip.matrix.subtitle": "清晰列出每档会员卡的流量配额、设备上限、IP 线路、生态福利与推广返佣比例",
    "vip.matrix.col.feature": "权益项目",
    "vip.matrix.row.price": "参考月费",
    "vip.matrix.row.quota": "月度专线流量",
    "vip.matrix.row.devices": "同时在线设备",
    "vip.matrix.row.ip": "线路 / IP 类型",
    "vip.matrix.row.split": "推广利润分成",
    "vip.matrix.row.moji": "Moji 免费漫画",
    "vip.matrix.row.music": "Lyco Music 无损音乐",
    "vip.matrix.row.downloads": "免费下载库 1000+",
    "vip.matrix.row.support": "专属支持与交付",
    "vip.matrix.included": "免费畅享",
    "vip.matrix.support.plus": "自助工单支持",
    "vip.matrix.support.pro": "优先工单加速",
    "vip.matrix.support.ultra": "1 对 1 专属定制交付",

    // Ecosystem Perks
    "vip.perks.title": "会员专属生态福利",
    "vip.perks.subtitle": "一站式畅享免费漫画、无损音乐与高速开发资源",

    // Affiliate Dashboard
    "vip.aff.title": "我的邀请裂变与分销账本",
    "vip.aff.subtitle": "分享专属邀请链接，好友注册或付款时填写邀请码即自动返佣入账",
    "vip.aff.guestTitle": "登录后获取专属邀请码与 64 分成返佣链接",
    "vip.aff.guestDesc": "无需审核，注册账号即可成为推广员，实时查看邀请下级、每一笔分润流水并随时提现或秒转站内积分。",
    "vip.aff.guestBtn": "前往登录 / 注册",
    "vip.aff.metric.invited": "累计邀请好友",
    "vip.aff.metric.balance": "可提现佣金余额",
    "vip.aff.metric.total": "累计已赚返佣",
    "vip.aff.codeTitle": "专属邀请码与推广链接",
    "vip.aff.copyLink": "复制邀请链接",
    "vip.aff.copiedLink": "已复制链接",
    "vip.aff.copyPromo": "复制推广文案",
    "vip.aff.copiedPromo": "已复制文案",
    "vip.aff.promoTemplate": "我在用 Lain42 极速专线 + 免费 Moji 漫画 & Lyco Music 无损音乐，邀请链接：{url}",
    "vip.aff.myReferrer": "我的推荐人：",
    "vip.aff.bindLabel": "补填推荐人邀请码（绑定后不可更改）：",
    "vip.aff.bindPlaceholder": "输入邀请码（如 L42XXXX）",
    "vip.aff.bindBtn": "绑定推荐人",
    "vip.aff.binding": "绑定中...",
    "vip.aff.bindSuccess": "已成功绑定推荐人：{name}",
    "vip.aff.bindFail": "绑定失败",

    // Payout
    "vip.payout.title": "佣金提现 / 秒转实付积分",
    "vip.payout.points": "转实付积分",
    "vip.payout.alipay": "支付宝",
    "vip.payout.bank": "银行卡",
    "vip.payout.usdt": "USDT",
    "vip.payout.amountLabelPoints": "金额（人民币元，最低 ¥1）",
    "vip.payout.amountLabelCash": "金额（人民币元，最低 ¥10）",
    "vip.payout.alipayLabel": "支付宝账号",
    "vip.payout.alipayPlaceholder": "手机号或邮箱",
    "vip.payout.bankLabel": "银行卡号 + 持卡人姓名",
    "vip.payout.bankPlaceholder": "卡号 / 姓名 / 开户行",
    "vip.payout.usdtLabel": "USDT (TRC20) 地址",
    "vip.payout.usdtPlaceholder": "T... 钱包地址",
    "vip.payout.submitPoints": "立即转为 {pts} 实付积分",
    "vip.payout.submitCash": "提交提现申请",
    "vip.payout.submitting": "处理中...",
    "vip.payout.invalidAmount": "请输入有效的提现金额（元）",
    "vip.payout.successDefault": "提现申请已提交",
    "vip.payout.failDefault": "操作失败",

    // Ledgers
    "vip.ledger.commissions": "最近返佣流水",
    "vip.ledger.commissionsEmpty": "暂无返佣记录，分享邀请链接给好友即可开始获得 64/82/91 分成",
    "vip.ledger.orderAmount": "订单 {amount}",
    "vip.ledger.payouts": "提现 / 转积分记录",
    "vip.ledger.payoutsEmpty": "暂无提现或转积分记录",
    "vip.ledger.userPrefix": "用户#",
    "vip.split.64": "64 分成 · 40%",
    "vip.split.82": "82 分成 · 20%",
    "vip.split.91": "91 分成 · 10%",
  },
  en: {
    "brand.subtitle": "Express VPN · Ecosystem",
    "skip.content": "Skip to main content",
    "group.guest": "Explore",
    "group.user": "User Hub",
    "group.developer": "Developer",
    "group.admin": "Admin",
    "nav.home": "Dashboard",
    "nav.home.short": "Home",
    "nav.membership": "Membership & Affiliate",
    "nav.membership.short": "VIP",
    "nav.vpn": "Express VPN",
    "nav.vpn.short": "VPN",
    "nav.shop": "Store & Credits",
    "nav.shop.short": "Store",
    "nav.models": "AI Model Relay",
    "nav.downloads": "Free Downloads",
    "nav.moss": "MOSS Studio",
    "nav.tool": "Dev Tools",
    "nav.campus": "Campus",
    "nav.account": "Account & Support",
    "nav.api-keys": "API Keys",
    "nav.account-pool": "Account Pool",
    "nav.my-agent": "My Agent",
    "nav.admin": "Operations",
    "nav.more": "More",
    "badge.split64": "60/40 Split",
    "badge.mossPrice": "10 pts/img",
    "perks.section": "Member Perks",
    "perks.moji": "Moji Free Manga",
    "perks.music": "Lyco Music Lossless",
    "classic.switch": "Classic lain42.top",
    "auth.login": "Sign In",
    "wallet.paidBonus": "Paid / {bonus} Bonus",
    "theme.system": "System",
    "theme.light": "Light",
    "theme.dark": "Dark",
    "lang.system": "Lang: Auto",
    "lang.zh": "中文",
    "lang.en": "English",
    "mobile.sheet.title": "All Features & Member Perks",
    "mobile.perks.title": "Free Member Perks",
    "mobile.appearance": "Theme",
    "mobile.language": "Language",
    "loading.module": "Loading module...",
    "footer.tagline": "Commercial Member Console",

    // MembershipPage full i18n
    "vip.badge.system": "User Hub · Membership & Affiliate",
    "vip.badge.current": "Current Tier: ",
    "vip.tier.free": "Free Member",
    "vip.tier.plus": "Plus Membership",
    "vip.tier.pro": "Pro Membership",
    "vip.tier.ultra": "Ultra Membership",
    "vip.hero.title": "Lain42 Membership Entitlements & VPN Affiliate Program",
    "vip.hero.desc.prefix": "Unlock Express VPN, free Moji Manga & Lyco Music Lossless; refer friends to VPN / membership plans and earn up to ",
    "vip.hero.desc.highlight": "60/40 profit share (40% paid commission)",
    "vip.hero.desc.suffix": ".",
    "vip.cta.upgrade": "Upgrade to Ultra / Buy Now",
    "vip.cta.loginCode": "Sign In for Invite Code",
    "vip.loading": "Loading membership & affiliate plans...",
    "vip.tiers.title": "Membership Tiers & Profit-Share Rates",
    "vip.tiers.subtitle": "Commissions settle automatically on paid orders only (anti-abuse), convertible to paid credits or cash payout",
    "vip.tiers.currentBadge": "Active Tier",
    "vip.tiers.perMonth": "/ mo from",
    "vip.tiers.splitLabel": "Profit Share Ratio",
    "vip.tiers.splitRatio": "Affiliate {promoter}% / Platform {platform}%",
    "vip.tiers.buyBtn": "Buy {name}",

    // Entitlements comparison table
    "vip.matrix.title": "Card Entitlements Comparison",
    "vip.matrix.subtitle": "Clear breakdown of traffic quota, device limits, IP quality, ecosystem perks, and affiliate commission rates",
    "vip.matrix.col.feature": "Entitlement",
    "vip.matrix.row.price": "Starting Monthly Price",
    "vip.matrix.row.quota": "Monthly VPN Traffic",
    "vip.matrix.row.devices": "Concurrent Devices",
    "vip.matrix.row.ip": "Network / IP Type",
    "vip.matrix.row.split": "Affiliate Commission",
    "vip.matrix.row.moji": "Moji Free Manga",
    "vip.matrix.row.music": "Lyco Music Lossless",
    "vip.matrix.row.downloads": "Free Downloads 1000+",
    "vip.matrix.row.support": "Support & Onboarding",
    "vip.matrix.included": "Included Free",
    "vip.matrix.support.plus": "Standard Ticket Support",
    "vip.matrix.support.pro": "Priority Ticket Queue",
    "vip.matrix.support.ultra": "1-on-1 Dedicated Setup",

    // Ecosystem Perks
    "vip.perks.title": "Exclusive Member Ecosystem Perks",
    "vip.perks.subtitle": "One account for free manga, lossless music, and high-speed developer resources",

    // Affiliate Dashboard
    "vip.aff.title": "My Referral & Commission Ledger",
    "vip.aff.subtitle": "Share your invite link; earn automatic commissions when friends sign up or checkout with your code",
    "vip.aff.guestTitle": "Sign in to get your invite code & up to 40% commission link",
    "vip.aff.guestDesc": "No approval required. Register to start referring, track every commission in real time, and withdraw or convert to credits anytime.",
    "vip.aff.guestBtn": "Sign In / Register",
    "vip.aff.metric.invited": "Invited Users",
    "vip.aff.metric.balance": "Available Commission",
    "vip.aff.metric.total": "Total Earned",
    "vip.aff.codeTitle": "Your Invite Code & Share Link",
    "vip.aff.copyLink": "Copy Invite Link",
    "vip.aff.copiedLink": "Link Copied",
    "vip.aff.copyPromo": "Copy Share Text",
    "vip.aff.copiedPromo": "Text Copied",
    "vip.aff.promoTemplate": "I use Lain42 Express VPN + free Moji Manga & Lyco Music Lossless. Join via my link: {url}",
    "vip.aff.myReferrer": "Referred by: ",
    "vip.aff.bindLabel": "Bind a referrer invite code (can only be set once):",
    "vip.aff.bindPlaceholder": "Enter invite code (e.g. L42XXXX)",
    "vip.aff.bindBtn": "Bind Referrer",
    "vip.aff.binding": "Binding...",
    "vip.aff.bindSuccess": "Successfully bound referrer: {name}",
    "vip.aff.bindFail": "Failed to bind referrer",

    // Payout
    "vip.payout.title": "Withdraw / Convert to Paid Credits",
    "vip.payout.points": "Paid Credits",
    "vip.payout.alipay": "Alipay",
    "vip.payout.bank": "Bank Card",
    "vip.payout.usdt": "USDT",
    "vip.payout.amountLabelPoints": "Amount (CNY, min ¥1)",
    "vip.payout.amountLabelCash": "Amount (CNY, min ¥10)",
    "vip.payout.alipayLabel": "Alipay Account",
    "vip.payout.alipayPlaceholder": "Phone or email",
    "vip.payout.bankLabel": "Bank Card Number + Holder Name",
    "vip.payout.bankPlaceholder": "Card No / Holder Name / Bank",
    "vip.payout.usdtLabel": "USDT (TRC20) Address",
    "vip.payout.usdtPlaceholder": "T... wallet address",
    "vip.payout.submitPoints": "Convert to {pts} Paid Credits",
    "vip.payout.submitCash": "Submit Payout Request",
    "vip.payout.submitting": "Submitting...",
    "vip.payout.invalidAmount": "Please enter a valid amount in CNY",
    "vip.payout.successDefault": "Payout request submitted",
    "vip.payout.failDefault": "Operation failed",

    // Ledgers
    "vip.ledger.commissions": "Recent Commissions",
    "vip.ledger.commissionsEmpty": "No commission records yet. Share your invite link to start earning 10% / 20% / 40%.",
    "vip.ledger.orderAmount": "Order {amount}",
    "vip.ledger.payouts": "Payout & Conversion History",
    "vip.ledger.payoutsEmpty": "No payout or conversion records yet.",
    "vip.ledger.userPrefix": "User#",
    "vip.split.64": "60/40 · 40%",
    "vip.split.82": "80/20 · 20%",
    "vip.split.91": "90/10 · 10%",
  },
};

function readMode(): LocaleMode {
  try {
    const v = localStorage.getItem(LOCALE_KEY);
    if (v === "zh" || v === "en" || v === "system") return v;
  } catch {
    // ignore
  }
  return "system";
}

function resolveMode(mode: LocaleMode): ResolvedLocale {
  if (mode === "zh" || mode === "en") return mode;
  const lang = (navigator.language || "zh").toLowerCase();
  return lang.startsWith("en") ? "en" : "zh";
}

export interface I18nContextValue {
  mode: LocaleMode;
  locale: ResolvedLocale;
  select: (next: string) => void;
  t: (key: string, paramsOrFallback?: Record<string, string | number> | string) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [mode, setMode] = useState<LocaleMode>(() => readMode());
  const locale = resolveMode(mode);

  useEffect(() => {
    document.documentElement.lang = locale === "en" ? "en" : "zh-CN";
  }, [locale]);

  function select(next: string) {
    const valid: LocaleMode =
      next === "zh" || next === "en" || next === "system" ? next : "system";
    setMode(valid);
    try {
      localStorage.setItem(LOCALE_KEY, valid);
    } catch {
      // ignore
    }
  }

  function t(
    key: string,
    paramsOrFallback?: Record<string, string | number> | string
  ): string {
    let text = DICT[locale][key];
    if (text === undefined) {
      return typeof paramsOrFallback === "string" ? paramsOrFallback : key;
    }
    if (paramsOrFallback && typeof paramsOrFallback === "object") {
      for (const [k, v] of Object.entries(paramsOrFallback)) {
        text = text.replace(`{${k}}`, String(v));
      }
    }
    return text;
  }

  return (
    <I18nContext.Provider value={{ mode, locale, select, t }}>
      {children}
    </I18nContext.Provider>
  );
}

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error("useI18n must be used within I18nProvider");
  }
  return ctx;
}
