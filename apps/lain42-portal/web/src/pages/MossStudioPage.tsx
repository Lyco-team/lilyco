import { useCallback, useState } from "react";
import { Download, ImagePlus, Loader2, Sparkles, WandSparkles } from "lucide-react";
import { getToken, type MeResponse } from "../lib/api";
import { Badge, Button, Card } from "../components/ui/primitives";

const IMAGE_MODEL = "img:lchatgpt";
const PRICE_PER_IMAGE = 10;
const KEY_STORAGE = "lilyco-active-api-key";

type GeneratedImage = {
  src: string;
  prompt: string;
  size: string;
  elapsedMs: number;
};

const SIZES = ["1024x1024", "1536x1024", "1024x1536"] as const;

function readActiveKey(): string {
  if (typeof window === "undefined") return "";
  return localStorage.getItem(KEY_STORAGE) || "";
}

async function ensureRelayKey(): Promise<string> {
  const existing = readActiveKey();
  if (existing) return existing;
  const jwt = getToken();
  if (!jwt) throw new Error("请先登录，再进入创作工坊");
  const resp = await fetch("/relay/api/v1/keys", {
    method: "POST",
    headers: { "Content-Type": "application/json", Authorization: `Bearer ${jwt}` },
    body: JSON.stringify({ name: "moss-dream-studio", quota_limit: 50000, rpm_limit: 60, scope: { allowed_models: [IMAGE_MODEL] } }),
  });
  const data = await resp.json().catch(() => ({}));
  if (!resp.ok || !data.api_key) {
    throw new Error((data as { message?: string; detail?: string }).message || (data as { detail?: string }).detail || "自动签发 API Key 失败");
  }
  const key = data.api_key as string;
  localStorage.setItem(KEY_STORAGE, key);
  return key;
}

function b64ToSrc(b64: string): string {
  return b64.startsWith("data:") ? b64 : `data:image/png;base64,${b64}`;
}

export function MossStudioPage({
  me,
  onNeedAuth,
}: {
  me: MeResponse | null;
  onNeedAuth: () => void;
}) {
  const [prompt, setPrompt] = useState("");
  const [size, setSize] = useState<string>(SIZES[0]);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ ok: boolean; msg: string } | null>(null);
  const [images, setImages] = useState<GeneratedImage[]>([]);

  const generate = useCallback(async (e: React.FormEvent) => {
    e.preventDefault();
    const text = prompt.trim();
    if (!text) {
      setFeedback({ ok: false, msg: "请先描述你想画的画面" });
      return;
    }
    setBusy(true);
    setFeedback(null);
    const started = Date.now();
    const controller = new AbortController();
    const timer = window.setTimeout(() => controller.abort(), 95000);
    try {
      const key = await ensureRelayKey();
      const resp = await fetch("/relay/v1/images/generations", {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${key}` },
        body: JSON.stringify({ model: IMAGE_MODEL, prompt: text, n: 1, size }),
        signal: controller.signal,
      });
      const data = await resp.json().catch(() => ({}));
      if (!resp.ok) {
        const detail = (data as { detail?: string; message?: string; error?: { message?: string } }).detail
          || (data as { message?: string }).message
          || (data as { error?: { message?: string } }).error?.message
          || `HTTP ${resp.status}`;
        throw new Error(detail);
      }
      const first = (data as { data?: { b64_json?: string; url?: string }[] }).data?.[0];
      const b64 = first?.b64_json;
      const url = first?.url;
      if (!b64 && !url) throw new Error("后端未返回图片数据");
      const src = b64 ? b64ToSrc(b64) : url!;
      setImages((prev) => [{ src, prompt: text, size, elapsedMs: Date.now() - started }, ...prev].slice(0, 12));
      setFeedback({ ok: true, msg: `生成完成，用时 ${((Date.now() - started) / 1000).toFixed(1)} 秒，已扣除 ${PRICE_PER_IMAGE} 积分` });
      setPrompt("");
    } catch (err) {
      const aborted = err instanceof DOMException && err.name === "AbortError";
      setFeedback({
        ok: false,
        msg: aborted
          ? "生成超时（上游生图可能需要 30–60 秒），请稍后重试；若已扣费系统会自动退还"
          : `生成失败：${err instanceof Error ? err.message : String(err)}`,
      });
    } finally {
      window.clearTimeout(timer);
      setBusy(false);
    }
  }, [prompt, size]);

  if (!me) {
    return (
      <Card className="p-6">
        <h1 className="text-xl font-semibold">MOSS 绘梦 · 多模态创作工坊</h1>
        <p className="mt-2 text-sm text-muted-foreground">登录后可生成图像，按张计费。系统会为你自动签发专属 API Key。</p>
        <Button className="mt-4 min-h-11" variant="emerald" onClick={onNeedAuth}>去登录</Button>
      </Card>
    );
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold">
            <WandSparkles className="h-6 w-6 text-emerald-500" />MOSS 绘梦 · 多模态创作工坊
          </h1>
          <p className="mt-1 text-sm text-muted-foreground">
            用文字描述画面，AI 为你绘制。由 ChatGPT 生图驱动，约 30–60 秒出图。
          </p>
        </div>
        <Badge variant="emerald">{PRICE_PER_IMAGE} 积分 / 张</Badge>
      </div>

      <Card className="p-4 sm:p-5">
        <form onSubmit={generate} className="space-y-4">
          <div>
            <label htmlFor="moss-prompt" className="mb-2 block text-sm font-medium">画面描述</label>
            <textarea
              id="moss-prompt"
              className="flex min-h-28 w-full rounded-md border border-input bg-background px-3 py-2 text-base shadow-xs placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              placeholder="例如：一只橘猫坐在月球上，卡通风格，简洁背景"
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              disabled={busy}
              maxLength={1200}
            />
            <p className="mt-1 text-right text-xs text-muted-foreground">{prompt.length} / 1200</p>
          </div>

          <div>
            <span className="mb-2 block text-sm font-medium">画面比例</span>
            <div className="flex flex-wrap gap-2">
              {SIZES.map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => setSize(s)}
                  disabled={busy}
                  className={`min-h-11 rounded-md border px-4 text-sm transition-colors ${
                    size === s
                      ? "border-emerald-500 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400"
                      : "border-input bg-background hover:bg-accent"
                  }`}
                >
                  {s}
                </button>
              ))}
            </div>
          </div>

          <Button type="submit" variant="emerald" disabled={busy || !prompt.trim()} className="min-h-11 w-full sm:w-auto">
            {busy ? <><Loader2 className="h-4 w-4 animate-spin" />生成中，请稍候…</> : <><Sparkles className="h-4 w-4" />开始绘梦</>}
          </Button>
        </form>
        {feedback && (
          <p className={`mt-4 break-words text-sm ${feedback.ok ? "text-emerald-600" : "text-red-500"}`}>
            {feedback.msg}
          </p>
        )}
      </Card>

      {images.length > 0 && (
        <Card className="p-4 sm:p-5">
          <h2 className="mb-3 flex items-center gap-2 font-semibold"><ImagePlus className="h-4 w-4" />我的作品</h2>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            {images.map((img, i) => (
              <div key={`${img.elapsedMs}-${i}`} className="rounded-lg border p-3">
                <img
                  src={img.src}
                  alt={img.prompt}
                  className="aspect-square w-full rounded-md object-cover"
                  loading="lazy"
                />
                <p className="mt-2 line-clamp-2 text-sm text-muted-foreground" title={img.prompt}>{img.prompt}</p>
                <div className="mt-2 flex items-center justify-between gap-2">
                  <span className="text-xs text-muted-foreground">{img.size} · {(img.elapsedMs / 1000).toFixed(1)}s</span>
                  <a
                    href={img.src}
                    download={`moss-dream-${Date.now()}-${i}.png`}
                    className="inline-flex min-h-11 items-center gap-1 rounded-md border border-input px-3 text-sm hover:bg-accent"
                  >
                    <Download className="h-4 w-4" />下载
                  </a>
                </div>
              </div>
            ))}
          </div>
        </Card>
      )}
    </div>
  );
}
