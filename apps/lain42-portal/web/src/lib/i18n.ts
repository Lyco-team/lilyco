import { useEffect, useState } from "react";

export type LocaleMode = "system" | "zh" | "en";
export type ResolvedLocale = "zh" | "en";

const LOCALE_KEY = "lain42_locale_mode";

const DICT: Record<ResolvedLocale, Record<string, string>> = {
  zh: {
    "brand.subtitle": "极速专线 · 会员生态",
    "skip.content": "跳到主要内容",
    "group.core": "核心服务",
    "group.perks": "福利与工具",
    "group.assets": "我的资产",
    "group.admin": "运营后台",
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
    "perks.section": "会员生态福利",
    "perks.moji": "Moji 免费漫画",
    "perks.music": "Lyco Music 无损音乐",
    "classic.switch": "经典版 lain42.top",
    "auth.login": "登录",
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
  },
  en: {
    "brand.subtitle": "High-Speed VPN · Ecosystem",
    "skip.content": "Skip to main content",
    "group.core": "Core Services",
    "group.perks": "Perks & Tools",
    "group.assets": "My Assets",
    "group.admin": "Admin",
    "nav.home": "Dashboard",
    "nav.home.short": "Home",
    "nav.membership": "VIP & Affiliate",
    "nav.membership.short": "VIP",
    "nav.vpn": "Express VPN",
    "nav.vpn.short": "VPN",
    "nav.shop": "Store & Credits",
    "nav.shop.short": "Store",
    "nav.models": "AI Relay",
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
    "perks.section": "Member Perks",
    "perks.moji": "Moji Free Manga",
    "perks.music": "Lyco Music Lossless",
    "classic.switch": "Classic lain42.top",
    "auth.login": "Sign In",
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

export function useI18n() {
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

  function t(key: string, fallback?: string): string {
    return DICT[locale][key] ?? fallback ?? key;
  }

  return { mode, locale, select, t };
}
