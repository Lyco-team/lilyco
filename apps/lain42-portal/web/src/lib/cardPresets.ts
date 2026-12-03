import type { CardTier } from "../components/MembershipCard";

export type PresetCategory = "all" | "run" | "qbank" | "plugin" | "proxy";

export interface PresetPlanOption {
  code: string;
  label: string;
  priceCny: number;
  pointsPrice: number;
  durationText: string;
  badge?: string;
}

export interface CardPreset {
  id: string;
  category: Exclude<PresetCategory, "all">;
  tier: CardTier;
  title: string;
  subtitle: string;
  cardNo: string;
  quotaBadge: string;
  highlights: string[];
  options: PresetPlanOption[];
  dockTitle: string;
  dockSteps: string[];
  buildConfig: (origin: string, licenseKey: string) => string;
}

export const CARD_PRESETS: CardPreset[] = [
  {
    id: "campus-run",
    category: "run",
    tier: "silver",
    title: "校园跑 · 畅跑通行卡",
    subtitle: "跑都不跑 App 路线规划 / 步频模拟 / 有效期内不限次畅跑",
    cardNo: "PAOD-2026-CAMP-RUN1",
    quotaBadge: "不限次数",
    highlights: [
      "支持 30 天体验卡（¥12）与 6 个月学期畅跑卡（¥45）",
      "有效期内模拟路线不再按次扣积分，到期自动回落",
      "购买后秒发授权码，客户端输入或扫码绑定即生效",
    ],
    options: [
      { code: "paodou_1m", label: "30 天体验卡", priceCny: 12, pointsPrice: 120, durationText: "30 天" },
      { code: "paodou_6m", label: "6 个月畅跑卡", priceCny: 45, pointsPrice: 450, durationText: "180 天", badge: "最划算" },
    ],
    dockTitle: "跑都不跑 App · 授权对接配置",
    dockSteps: [
      "在本页开通「校园跑 · 畅跑通行卡」后，上方「我的已开通卡片」会自动出现翻面银卡。",
      "点击卡片背面复制授权码（格式 PD1M-xxxx 或 PDBP-xxxx）。",
      "在跑都不跑 App「设置 → 账号与授权」填入下方接口地址与授权码，点击验证即解锁不限次畅跑。",
    ],
    buildConfig: (origin, key) =>
      JSON.stringify(
        {
          app: "paodou-campus-run",
          verifyEndpoint: `${origin}/studio/api/verify`,
          product: "paodou_6m",
          licenseKey: key || "请先开通获取您的授权码",
        },
        null,
        2,
      ),
  },
  {
    id: "campus-qbank",
    category: "qbank",
    tier: "gold",
    title: "智能题库 · 搜题解析卡",
    subtitle: "高校网课 / 考研 / 四六级 / 计算机题库 + AI 深度解析",
    cardNo: "QBNK-2026-AI42-GOLD",
    quotaBadge: "题库 + AI",
    highlights: [
      "聚合高校公共课、考研政治/数学/408、四六级高频题库检索",
      "支持无缝直连 Lilyco AI Studio（DeepSeek v4.1 / Gemini 3.8）分步讲解",
      "提供标准 REST API 与油猴脚本接口，支持自定义题库端点接入",
    ],
    options: [
      { code: "campus_qbank_1m", label: "30 天搜题解析卡", priceCny: 12, pointsPrice: 120, durationText: "30 天", badge: "推荐" },
    ],
    dockTitle: "智能题库 · API / 搜题脚本对接配置",
    dockSteps: [
      "开通「智能题库 · 搜题解析卡」获取 QBNK-xxxx 授权码。",
      "将下方 JSON 填入你的搜题脚本 / OCS 网课助手「自定义题库接口」配置中。",
      "如需 AI 深度解题，可直接填用 /relay/v1 的 sk-l42-... 令牌，自动路由国内极速 DeepSeek 模型。",
    ],
    buildConfig: (origin, key) =>
      JSON.stringify(
        {
          name: "Lain42 智能题库 + AI 解析",
          verifyUrl: `${origin}/studio/api/verify`,
          aiBaseUrl: `${origin}/relay/v1`,
          defaultModel: "deepseek-v4.1-flash",
          licenseKey: key || "请先开通获取您的授权码",
        },
        null,
        2,
      ),
  },
  {
    id: "zuoyebang-plugin",
    category: "plugin",
    tier: "black",
    title: "作业帮 / 学习插件 · 对接卡",
    subtitle: "浏览器扩展 & 油猴脚本专属对接 · 一键绑定鉴权与 AI 辅导",
    cardNo: "ZYBP-2026-PLUG-0042",
    quotaBadge: "扩展对接",
    highlights: [
      "专为浏览器扩展（Chrome / Edge）与 Tampermonkey 油猴脚本设计的统一对接通道",
      "支持 /studio/api/verify 离线签名回执校验，防盗刷与多设备同步",
      "内置页面可视化配置生成器，复制配置粘贴进插件设置页即可 10 秒完成接入",
    ],
    options: [
      { code: "zuoyebang_plugin_1m", label: "30 天插件对接卡", priceCny: 15, pointsPrice: 150, durationText: "30 天", badge: "黑金卡" },
    ],
    dockTitle: "作业帮 / 浏览器插件 · 一键对接配置",
    dockSteps: [
      "安装浏览器扩展或 Tampermonkey 脚本后，打开插件「服务商 / 自定义接口」设置页。",
      "开通本卡并复制下方插件对接配置 JSON（含鉴权接口、AI 解析网关与您的专属授权码）。",
      "点击插件内「测试连接」，提示 valid: true 即完成与本网站的无缝对接。",
    ],
    buildConfig: (origin, key) =>
      JSON.stringify(
        {
          provider: "lain42-study-plugin",
          portalOrigin: origin,
          authVerifyUrl: `${origin}/studio/api/verify`,
          aiRelayUrl: `${origin}/relay/v1/chat/completions`,
          model: "deepseek-v4.1-flash",
          product: "zuoyebang_plugin_1m",
          licenseKey: key || "请先开通获取您的授权码",
        },
        null,
        2,
      ),
  },
  {
    id: "campus-proxy",
    category: "proxy",
    tier: "white",
    title: "校园学术 · 极速专线卡",
    subtitle: "内置「📚 学术文献 · 校园网直连」· 查知网/WOS 不断梯子",
    cardNo: "PRXY-2026-ACAD-100G",
    quotaBadge: "学术直连",
    highlights: [
      "已内置 40+ 国内外学术数据库与 *.edu.cn 校园网直连分流规则",
      "知网 / 万方 / Web of Science / ScienceDirect / IEEE 挂梯子不白屏、不掉认证",
      "支持 Clash Verge Rev / Mihomo 一键刷新订阅，韩/美/澳/德多线自动测速",
    ],
    options: [
      { code: "proxy_1m", label: "轻量极速月卡 (100GB)", priceCny: 15, pointsPrice: 150, durationText: "30 天" },
      { code: "proxy_1m_220g", label: "标准极速月卡 (220GB)", priceCny: 30, pointsPrice: 300, durationText: "30 天", badge: "主力" },
    ],
    dockTitle: "校园学术代理 · Clash 订阅接入指引",
    dockSteps: [
      "开通后前往「账户与工单」或上方翻面卡片，点击「复制订阅链接」。",
      "在 Clash Verge Rev 客户端点击「订阅 → 刷新」，确认模式为「规则模式 (Rule)」。",
      "策略组中「📚 学术文献 · 校园网直连」默认选 DIRECT，校园网看文献与海外加速同时生效。",
    ],
    buildConfig: (origin, key) =>
      `# Clash Verge Rev 订阅地址（含 📚 学术文献 · 校园网直连 分流）\n${origin}/studio/api/sub/${key || "请先开通获取授权码"}/clash`,
  },
];
