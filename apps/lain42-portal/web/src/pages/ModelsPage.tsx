import { useEffect, useMemo, useState } from "react";
import {
  ArrowUpRight,
  Check,
  Copy,
  Cpu,
  Gift,
  KeyRound,
  Play,
  Search,
  Sparkles,
  Terminal,
  Zap,
} from "lucide-react";
import { apiFetch, getToken, type AiModel } from "../lib/api";
import { Badge, Button, Card, Input } from "../components/ui/primitives";

interface RelayModelRaw {
  id: string;
  owned_by: string;
  input_per_m: number;
  output_per_m: number;
  allow_free: boolean;
}

interface UnifiedModel {
  id: string;
  displayName: string;
  provider: string;
  groupName: string;
  inputCredits: number;
  outputCredits: number;
  allowFree: boolean;
  available: boolean;
  latencyMs: number;
  quotaBadge?: string;
  note: string;
}

const FREE_QUOTA_HINTS: Record<string, { quota: string; note: string }> = {
  "free:gemma-4-31b": {
    quota: "30 RPM · 14.4K 次/天",
    note: "Google AI Studio 免费池主力大模型，高并发零扣费",
  },
  "free:gemma-4-26b": {
    quota: "30 RPM · 14.4K 次/天",
    note: "Google AI Studio 免费池轻量高吞吐 MoE，日常对话首选",
  },
  "free:gemini-3.5-flash-lite": {
    quota: "15 RPM · 250K TPM · 500 次/天",
    note: "Google AI Studio 超长上下文高速免费额度",
  },
  "free:gemini-3.1-flash-lite": {
    quota: "15 RPM · 250K TPM · 500 次/天",
    note: "Google AI Studio 轻量极速推理免费额度",
  },
  "free:gemini-2.5-flash": {
    quota: "5 RPM · 250K TPM · 20 次/天",
    note: "Google AI Studio 经典多模态均衡免费体验",
  },
  "free:nemotron-lightning": {
    quota: "0 积分 · 限流保底",
    note: "NVIDIA Nemotron 3.5 Lightning 极速免费推理",
  },
  "free:qwen3-8b": {
    quota: "0 积分 · 限流保底",
    note: "OpenRouter 免费中文轻量对话保底通道",
  },
  "free:groq-llama-3.3-70b": {
    quota: "Groq LPU · 超低延迟免费池",
    note: "Groq 免费极速 Llama 3.3 70B 推理",
  },
  "free:cerebras-llama-3.3-70b": {
    quota: "Cerebras · 千 token/s 免费池",
    note: "Cerebras 晶圆级芯片超高速免费推理",
  },
  "free:nim-llama-3.3-70b": {
    quota: "NVIDIA NIM · 免费推理池",
    note: "NVIDIA 官方 Serverless API 免费额度",
  },
  "free:nim-deepseek-r1": {
    quota: "NVIDIA NIM · 免费推理池",
    note: "NVIDIA NIM 托管 DeepSeek R1 深度推理",
  },
  "free:sf-qwen2.5-7b": {
    quota: "SiliconFlow · 国内直连免费",
    note: "硅基流动国内低延迟免费中文对话",
  },
  "free:flux-1-schnell": {
    quota: "AI 生图 · 0 积分免费极速",
    note: "SiliconFlow FLUX.1-schnell 免费文生图接口",
  },
  "free:github-gpt-4o-mini": {
    quota: "GitHub Models · 免费推理池",
    note: "GitHub Models 官方免费 GPT-4o-mini 额度",
  },
  "free:github-deepseek-r1": {
    quota: "GitHub Models · 免费推理池",
    note: "GitHub Models 官方免费 DeepSeek-R1 额度",
  },
};

function inferProviderMeta(m: RelayModelRaw): {
  provider: string;
  groupName: string;
  note: string;
} {
  const id = m.id.toLowerCase();
  const hint = FREE_QUOTA_HINTS[m.id];
  if (m.owned_by.includes("cerebras") || id.includes("cerebras")) {
    return {
      provider: "Cerebras",
      groupName: "超高速免费池",
      note: hint?.note || "Cerebras 晶圆级芯片超高速免费推理",
    };
  }
  if (m.owned_by.includes("siliconflow") || id.includes("sf-") || id.includes("flux")) {
    return {
      provider: "SiliconFlow",
      groupName: id.includes("flux") ? "免费生图 (Kolors)" : "国内免费直连",
      note: hint?.note || "硅基流动国内 94ms 极速直连（含免费文生图）",
    };
  }
  if (m.owned_by.includes("nvidia-nim") || id.includes("nim-") || id.startsWith("free:nvidia/") || id.startsWith("free:moonshotai/") || id.startsWith("free:z-ai/")) {
    return {
      provider: "NVIDIA NIM",
      groupName: "NIM 免费池",
      note: hint?.note || "NVIDIA NIM 官方免费 Serverless 推理",
    };
  }
  if (m.owned_by.includes("github") || id.includes("github-")) {
    return {
      provider: "GitHub Models",
      groupName: "GitHub 免费池",
      note: hint?.note || "GitHub Models 官方免费推理额度",
    };
  }
  if (m.owned_by.includes("groq") || id.includes("groq")) {
    return {
      provider: "Groq",
      groupName: "Groq LPU",
      note: hint?.note || "Groq 低延迟推理",
    };
  }
  if (m.owned_by === "gemini-aistudio-free") {
    return {
      provider: "Google AI Studio",
      groupName: "AI Studio 免费池",
      note: hint?.note || "Google AI Studio 免费额度直连",
    };
  }
  if (m.owned_by === "gemini-aistudio" || id.includes("gemini") || id.includes("gemma")) {
    return {
      provider: "Google AI Studio",
      groupName: m.allow_free ? "AI Studio 免费池" : "Gemini Tier 1",
      note: hint?.note || "Google AI Studio 官方渠道，支持 OpenAI / Gemini 兼容",
    };
  }
  if (id.includes("claude")) {
    return {
      provider: "Anthropic",
      groupName: "Claude 原生协议",
      note: "原生支持 /relay/v1/messages 与 Claude Code",
    };
  }
  if (id.includes("gpt-")) {
    return {
      provider: "OpenAI",
      groupName: "GPT 旗舰系列",
      note: "OpenAI 协议原生直连，支持工具调用与结构化输出",
    };
  }
  if (m.owned_by === "deepseek-official") {
    return {
      provider: "DeepSeek / 国产",
      groupName: m.allow_free ? "免费体验" : "国内极速直连",
      note: hint?.note || "国内服务器极速直连（50ms 级上游响应）",
    };
  }
  return {
    provider: "OpenRouter",
    groupName: m.allow_free ? "免费额度" : "全球聚合路由",
    note: hint?.note || "OpenRouter 多节点高可用自动容灾",
  };
}

type ClientTab = "openai" | "anthropic" | "ide" | "ccswitch" | "curl";

const CURATED_IDS = new Set([
  "free:gemma-4-31b",
  "free:gemma-4-26b",
  "free:gemini-3.5-flash-lite",
  "free:gemini-3.1-flash-lite",
  "free:gemini-2.5-flash",
  "free:cerebras-llama-3.3-70b",
  "free:sf-qwen2.5-7b",
  "free:flux-1-schnell",
  "free:nim-deepseek-r1",
  "free:nim-llama-3.3-70b",
  "free:moonshotai/kimi-k3.1-pro",
  "free:github-gpt-4o-mini",
  "free:nemotron-lightning",
  "free:ernie-5.5-flash",
  "deepseek-v4.1-flash",
  "deepseek-v4-pro",
  "kimi-k3.1-pro",
  "glm-5.3",
  "gemini-3.8-flash",
  "gemini-2.5-pro",
  "gemini-2.5-flash",
  "claude-sonnet-5.5",
  "gpt-6.2-astra",
]);

export function ModelsPage() {
  const [models, setModels] = useState<UnifiedModel[]>([]);
  const [source, setSource] = useState<"relay" | "portal">("relay");
  const [query, setQuery] = useState("");
  const [provider, setProvider] = useState("featured");
  const [copiedId, setCopiedId] = useState("");
  const [clientTab, setClientTab] = useState<ClientTab>("openai");
  const [snippetModel, setSnippetModel] = useState("free:gemma-4-26b");
  const [quickPrompt, setQuickPrompt] = useState("用一句话介绍你能帮我做什么？");
  const [quickReply, setQuickReply] = useState("");
  const [quickBusy, setQuickBusy] = useState(false);
  const [quickKey, setQuickKey] = useState(
    () => (typeof window !== "undefined" ? localStorage.getItem("lilyco-active-api-key") || "" : "")
  );

  async function runQuickTest() {
    if (!quickPrompt.trim()) return;
    setQuickBusy(true);
    setQuickReply("");
    try {
      let key = quickKey.trim();
      if (!key) {
        const jwt = getToken();
        if (!jwt) {
          setQuickReply("请先点击右上角「登录 / 注册」，登录后将自动为你签发专属免费体验 Key 并直接开聊。");
          return;
        }
        const kr = await fetch("/relay/api/v1/keys", {
          method: "POST",
          headers: { "Content-Type": "application/json", Authorization: `Bearer ${jwt}` },
          body: JSON.stringify({ name: "quick-playground", quota_limit: 5000, rpm_limit: 60, allowed_ips: "" }),
        });
        const kd = await kr.json();
        if (!kr.ok || !kd.api_key) throw new Error(kd.message || kd.detail || "自动签发 Key 失败");
        key = kd.api_key;
        setQuickKey(key);
        localStorage.setItem("lilyco-active-api-key", key);
      }
      const r = await fetch("/relay/v1/chat/completions", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${key}` },
        body: JSON.stringify({
          model: snippetModel,
          messages: [{ role: "user", content: quickPrompt.trim() }],
          max_tokens: 512,
        }),
      });
      const d = await r.json();
      if (!r.ok) throw new Error(d.message || d.detail || `HTTP ${r.status}`);
      setQuickReply(d.choices?.[0]?.message?.content || JSON.stringify(d));
    } catch (e) {
      setQuickReply(`调用失败：${(e as Error).message}`);
    } finally {
      setQuickBusy(false);
    }
  }

  useEffect(() => {
    let active = true;
    fetch("/relay/v1/models")
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error("relay unavailable"))))
      .then((payload: { data?: RelayModelRaw[] }) => {
        if (!active) return;
        const rows = payload.data || [];
        if (rows.length > 0) {
          const mapped: UnifiedModel[] = rows.map((m) => {
            const meta = inferProviderMeta(m);
            const hint = FREE_QUOTA_HINTS[m.id];
            return {
              id: m.id,
              displayName: m.id,
              provider: meta.provider,
              groupName: meta.groupName,
              inputCredits: m.input_per_m,
              outputCredits: m.output_per_m,
              allowFree: m.allow_free || (m.input_per_m === 0 && m.output_per_m === 0),
              available: true,
              latencyMs: 0,
              quotaBadge: hint?.quota,
              note: meta.note,
            };
          });
          setModels(mapped);
          setSource("relay");
          return;
        }
        throw new Error("empty relay catalog");
      })
      .catch(() => {
        apiFetch<{ models?: AiModel[] } | AiModel[]>("/api/models")
          .then((res) => {
            if (!active) return;
            const list = Array.isArray(res) ? res : res.models || [];
            setModels(
              list.map((m) => ({
                id: m.id,
                displayName: m.display_name || m.id,
                provider: m.provider,
                groupName: m.group_name || m.category,
                inputCredits: m.input_credits_per_m,
                outputCredits: m.output_credits_per_m,
                allowFree: m.input_credits_per_m === 0 && m.output_credits_per_m === 0,
                available: m.available,
                latencyMs: m.latency_ms,
                quotaBadge: FREE_QUOTA_HINTS[m.id]?.quota,
                note: m.note,
              }))
            );
            setSource("portal");
          })
          .catch(() => {});
      });
    return () => {
      active = false;
    };
  }, []);

  const freeModels = useMemo(() => models.filter((m) => m.allowFree), [models]);

  const providers = useMemo(() => {
    const unique = Array.from(new Set(models.map((m) => m.provider).filter(Boolean)));
    return ["featured", "free", "all", ...unique];
  }, [models]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return models.filter((m) => {
      if (q) {
        return (
          m.id.toLowerCase().includes(q) ||
          m.provider.toLowerCase().includes(q) ||
          m.groupName.toLowerCase().includes(q) ||
          m.note.toLowerCase().includes(q)
        );
      }
      if (provider === "featured") return CURATED_IDS.has(m.id);
      if (provider === "free" && !m.allowFree) return false;
      if (provider !== "all" && provider !== "free" && m.provider !== provider) return false;
      return true;
    });
  }, [models, provider, query]);

  const origin =
    typeof window !== "undefined" ? window.location.origin : "https://dev.lain42.top";
  const baseV1 = `${origin}/relay/v1`;

  const snippets: Record<ClientTab, { title: string; code: string }> = {
    openai: {
      title: "OpenAI SDK (TypeScript / Python)",
      code: `import OpenAI from "openai";

const client = new OpenAI({
  baseURL: "${baseV1}",
  apiKey: "sk-l42-your-token",
});

const res = await client.chat.completions.create({
  model: "${snippetModel}",
  messages: [{ role: "user", content: "你好，请介绍一下你的能力！" }],
});
console.log(res.choices[0].message.content);`,
    },
    anthropic: {
      title: "Claude Code / Anthropic 原生协议",
      code: `export ANTHROPIC_BASE_URL="${origin}/relay"
export ANTHROPIC_AUTH_TOKEN="sk-l42-your-token"
export ANTHROPIC_MODEL="deepseek-v4.1-flash"

# 启动 Claude Code 直接复用中转站
claude`,
    },
    ide: {
      title: "Cursor / Cherry Studio / Cline / ChatBox",
      code: `# 在客户端选择 OpenAI Compatible 渠道并填写：
Base URL:  ${baseV1}
API Key:   sk-l42-your-token

# 推荐免费额度模型（0 积分直接用）：
- free:gemma-4-31b          (Google AI Studio · 14.4K 次/天)
- free:gemini-3.5-flash-lite (Google AI Studio · 500 次/天 · 250K TPM)
- free:nemotron-lightning   (极速推理保底)

# 推荐高性价比主力模型：
- deepseek-v4.1-flash / gemini-2.5-flash / claude-sonnet-5.5`,
    },
    ccswitch: {
      title: "cc-switch JSON 预设",
      code: JSON.stringify(
        {
          name: "Lain42 · Lilyco AI Studio",
          baseUrl: baseV1,
          apiKey: "sk-l42-your-token",
          models: [
            "free:gemma-4-31b",
            "free:gemini-3.5-flash-lite",
            "deepseek-v4.1-flash",
            "gemini-2.5-flash",
            "claude-sonnet-5.5",
          ],
        },
        null,
        2
      ),
    },
    curl: {
      title: "cURL 命令行 1 秒测通",
      code: `curl -X POST "${baseV1}/chat/completions" \\
  -H "Authorization: Bearer sk-l42-your-token" \\
  -H "Content-Type: application/json" \\
  -d '{
    "model": "${snippetModel}",
    "messages": [{"role": "user", "content": "Say hi in one sentence."}]
  }'`,
    },
  };

  function copyText(id: string, text: string) {
    navigator.clipboard.writeText(text).then(() => {
      setCopiedId(id);
      setTimeout(() => setCopiedId(""), 1800);
    });
  }

  return (
    <div className="space-y-6">
      {/* Hero Header + Direct Console Links */}
      <Card className="p-5 border-emerald-500/20 bg-gradient-to-br from-emerald-500/[0.06] via-background to-background">
        <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
          <div className="space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant="emerald">
                <Sparkles className="h-3 w-3 mr-1" />
                Lilyco AI Studio · {source === "relay" ? "实时同步" : "标准目录"}
              </Badge>
              <Badge variant="outline">OpenAI /relay/v1</Badge>
              <Badge variant="outline">Anthropic /relay</Badge>
              <Badge variant="amber">
                <Gift className="h-3 w-3 mr-1" />
                {freeModels.length} 个免费额度模型在线
              </Badge>
            </div>
            <h1 className="text-2xl font-bold tracking-tight flex items-center gap-2 pt-1">
              <Cpu className="h-6 w-6 text-emerald-500" />
              AI 模型聚合中转 & Google AI Studio 免费额度中心
            </h1>
            <p className="text-sm text-muted-foreground max-w-2xl">
              单一 <code className="font-mono text-foreground">sk-l42-...</code> 密钥直连 Google AI Studio（含每日 14.4K 次 Gemma 4 / 500 次 Gemini Flash Lite 免费额度）、DeepSeek 国内极速直连、Claude 与 GPT 全系列，上游异常自动 100% 退回积分。
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <a href="/relay/" target="_blank" rel="noreferrer">
              <Button variant="emerald" size="default">
                <Play className="h-4 w-4" />
                打开 AI 中转控制台 & 演练场
                <ArrowUpRight className="h-4 w-4" />
              </Button>
            </a>
            <a href="/relay/" target="_blank" rel="noreferrer">
              <Button variant="outline" size="default">
                <KeyRound className="h-4 w-4" />
                签发 API Key
              </Button>
            </a>
          </div>
        </div>
      </Card>

      {/* Inline Quick Chat Bar (No Redirect Needed!) */}
      <Card className="p-4 space-y-3 border-emerald-500/25">
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <Play className="h-4 w-4 text-emerald-500" />
            极速在线试聊（当前模型：<code className="font-mono text-emerald-500">{snippetModel}</code>）
          </div>
          <span className="text-xs text-muted-foreground">
            {quickKey ? "已自动同步你的专属 API Key" : "登录后点击发送自动签发免费 Key"}
          </span>
        </div>
        <div className="flex flex-col gap-2 sm:flex-row">
          <Input
            value={quickPrompt}
            onChange={(e) => setQuickPrompt(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !quickBusy) runQuickTest();
            }}
            placeholder="输入问题，直接在此测试所选模型..."
            className="flex-1"
          />
          <Button variant="emerald" disabled={quickBusy} onClick={runQuickTest}>
            {quickBusy ? "生成中..." : "立即发送测试"}
          </Button>
        </div>
        {quickReply && (
          <div className="rounded-lg bg-muted/70 p-3 text-xs leading-relaxed whitespace-pre-wrap">
            {quickReply}
          </div>
        )}
      </Card>

      {/* Free Quota Showcase */}
      {freeModels.length > 0 && (
        <div className="space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Gift className="h-4 w-4 text-emerald-500" />
              <h2 className="text-base font-semibold">
                免费额度专区（0 积分体验 · Google AI Studio & OpenRouter 免费池）
              </h2>
            </div>
            <span className="text-xs text-muted-foreground">
              点击卡片模型 ID 可一键复制到下方接入代码
            </span>
          </div>

          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {freeModels.map((m) => (
              <Card
                key={m.id}
                className="p-4 flex flex-col justify-between gap-3 border-emerald-500/20 hover:border-emerald-500/45 transition-colors"
              >
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <button
                      type="button"
                      onClick={() => {
                        setSnippetModel(m.id);
                        copyText(`free-${m.id}`, m.id);
                      }}
                      className="font-mono text-xs font-semibold text-emerald-500 hover:underline text-left truncate"
                      title="点击复制模型 ID 并填入下方代码示例"
                    >
                      {m.id}
                    </button>
                    <Badge variant="emerald">免费 0 积分</Badge>
                  </div>
                  <div className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
                    <span>{m.provider}</span>
                    {m.quotaBadge && (
                      <>
                        <span>·</span>
                        <span className="text-foreground/80 font-medium">{m.quotaBadge}</span>
                      </>
                    )}
                  </div>
                  <p className="text-xs text-muted-foreground leading-relaxed">{m.note}</p>
                </div>

                <div className="flex items-center justify-between pt-2 border-t border-border/60">
                  <Button
                    size="sm"
                    variant="ghost"
                    className="h-7 px-2 text-xs"
                    onClick={() => {
                      setSnippetModel(m.id);
                      copyText(`free-${m.id}`, m.id);
                    }}
                  >
                    {copiedId === `free-${m.id}` ? (
                      <>
                        <Check className="h-3 w-3 text-emerald-500" />
                        已复制
                      </>
                    ) : (
                      <>
                        <Copy className="h-3 w-3" />
                        复制 ID
                      </>
                    )}
                  </Button>
                  <a
                    href="/relay/"
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 text-xs font-medium text-emerald-500 hover:underline"
                  >
                    在线试聊 <ArrowUpRight className="h-3 w-3" />
                  </a>
                </div>
              </Card>
            ))}
          </div>
        </div>
      )}

      {/* Multi-Client Integration Hub */}
      <Card className="p-4 space-y-3">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <Terminal className="h-4 w-4 text-emerald-500" />
            多客户端一键接入（当前示例模型：
            <code className="font-mono text-emerald-500">{snippetModel}</code>）
          </div>
          <Button
            size="sm"
            variant="outline"
            onClick={() => copyText(`snippet-${clientTab}`, snippets[clientTab].code)}
          >
            {copiedId === `snippet-${clientTab}` ? (
              <>
                <Check className="h-3.5 w-3.5 text-emerald-500" />
                已复制配置
              </>
            ) : (
              <>
                <Copy className="h-3.5 w-3.5" />
                复制当前配置
              </>
            )}
          </Button>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {(
            [
              ["openai", "OpenAI SDK"],
              ["anthropic", "Claude Code"],
              ["ide", "Cursor / Cherry Studio"],
              ["ccswitch", "cc-switch JSON"],
              ["curl", "cURL 测通"],
            ] as const
          ).map(([id, label]) => (
            <Button
              key={id}
              size="sm"
              variant={clientTab === id ? "default" : "ghost"}
              onClick={() => setClientTab(id)}
            >
              {id === "anthropic" && <Zap className="h-3.5 w-3.5 text-amber-500" />}
              {label}
            </Button>
          ))}
        </div>

        <pre className="rounded-lg bg-muted/70 p-3.5 text-xs font-mono overflow-x-auto leading-relaxed">
          {snippets[clientTab].code}
        </pre>
      </Card>

      {/* Filters */}
      <Card className="p-4 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap gap-1.5">
          {providers.map((p) => (
            <Button
              key={p}
              size="sm"
              variant={provider === p ? "default" : "ghost"}
              onClick={() => setProvider(p)}
            >
              {p === "featured"
                ? "⭐ 精选常用"
                : p === "all"
                  ? `全部模型 (${models.length})`
                  : p === "free"
                    ? `🎁 免费额度 (${freeModels.length})`
                    : p}
            </Button>
          ))}
        </div>
        <div className="relative w-full sm:w-64">
          <Search className="h-4 w-4 text-muted-foreground absolute left-2.5 top-2.5" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索模型 ID，如 gemini / free..."
            className="pl-8"
          />
        </div>
      </Card>

      {/* Models Table */}
      <Card className="overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="border-b bg-muted/40 text-xs text-muted-foreground">
              <tr>
                <th className="py-3 px-4 text-left font-medium">模型 ID</th>
                <th className="py-3 px-4 text-left font-medium">厂商 / 渠道池</th>
                <th className="py-3 px-4 text-right font-medium">输入 (积分/1M)</th>
                <th className="py-3 px-4 text-right font-medium">输出 (积分/1M)</th>
                <th className="py-3 px-4 text-center font-medium">状态</th>
                <th className="py-3 px-4 text-right font-medium">操作</th>
              </tr>
            </thead>
            <tbody className="divide-y">
              {filtered.map((m) => (
                <tr key={m.id} className="hover:bg-muted/30 transition-colors">
                  <td className="py-3 px-4">
                    <div className="flex items-center gap-2 flex-wrap">
                      <button
                        type="button"
                        onClick={() => {
                          setSnippetModel(m.id);
                          copyText(m.id, m.id);
                        }}
                        className="font-mono text-xs font-semibold text-foreground hover:text-emerald-500 transition-colors text-left"
                        title="点击复制模型 ID 并同步至接入示例"
                      >
                        {m.id}
                      </button>
                      {m.allowFree && <Badge variant="emerald">免费</Badge>}
                      {copiedId === m.id && (
                        <span className="text-[10px] text-emerald-500">已复制</span>
                      )}
                    </div>
                    <p className="text-xs text-muted-foreground mt-0.5">
                      {m.quotaBadge ? `${m.quotaBadge} · ` : ""}
                      {m.note}
                    </p>
                  </td>
                  <td className="py-3 px-4">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <Badge variant="outline">{m.provider}</Badge>
                      <span className="text-xs text-muted-foreground">{m.groupName}</span>
                    </div>
                  </td>
                  <td className="py-3 px-4 text-right font-mono text-xs">
                    {m.inputCredits === 0 ? (
                      <span className="text-emerald-500 font-semibold">免费</span>
                    ) : (
                      m.inputCredits
                    )}
                  </td>
                  <td className="py-3 px-4 text-right font-mono text-xs">
                    {m.outputCredits === 0 ? (
                      <span className="text-emerald-500 font-semibold">免费</span>
                    ) : (
                      m.outputCredits
                    )}
                  </td>
                  <td className="py-3 px-4 text-center">
                    <Badge variant={m.available ? "emerald" : "amber"}>
                      {m.available ? "在线" : "维护"}
                    </Badge>
                  </td>
                  <td className="py-3 px-4 text-right whitespace-nowrap">
                    <a href="/relay/" target="_blank" rel="noreferrer">
                      <Button size="sm" variant="ghost" className="h-7 px-2.5 text-xs">
                        演练场 <ArrowUpRight className="h-3 w-3" />
                      </Button>
                    </a>
                  </td>
                </tr>
              ))}
              {filtered.length === 0 && (
                <tr>
                  <td
                    colSpan={6}
                    className="py-10 text-center text-sm text-muted-foreground"
                  >
                    暂无匹配的模型数据
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </Card>
    </div>
  );
}
