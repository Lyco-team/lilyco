import { useEffect, useState } from "react";
import {
  Activity,
  ArrowUpRight,
  BookOpen,
  Cpu,
  Crown,
  Download,
  Globe,
  Megaphone,
  Music,
  ShieldCheck,
  ShoppingBag,
  Sparkles,
} from "lucide-react";
import { apiFetch, type Announcement, type ProxyQualityReport } from "../lib/api";
import { Badge, Button, Card } from "../components/ui/primitives";

interface HomePageProps {
  onNavigate: (tab: string) => void;
}

export function HomePage({ onNavigate }: HomePageProps) {
  const [announcements, setAnnouncements] = useState<Announcement[]>([]);
  const [quality, setQuality] = useState<ProxyQualityReport>();
  const [dlTotal, setDlTotal] = useState<number>(538);

  useEffect(() => {
    apiFetch<Announcement[]>("/api/announcements")
      .then((res) => setAnnouncements(Array.isArray(res) ? res : []))
      .catch(() => {});
    apiFetch<ProxyQualityReport>("/api/proxy/quality")
      .then(setQuality)
      .catch(() => {});
    apiFetch<{ total?: number; items?: unknown[] }>("/api/downloads")
      .then((res) => {
        if (typeof res.total === "number") setDlTotal(res.total);
        else if (Array.isArray(res.items)) setDlTotal(res.items.length);
      })
      .catch(() => {});
  }, []);

  const reachable = quality?.nodes.filter((node) => node.state === "reachable").length;

  return (
    <div className="space-y-6">
      {/* Hero Banner */}
      <Card className="relative overflow-hidden border-emerald-500/20 bg-gradient-to-br from-card via-card to-emerald-500/5 p-6 md:p-8">
        <div className="flex flex-col gap-5 md:flex-row md:items-center md:justify-between">
          <div className="max-w-2xl space-y-3">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant="emerald" className="gap-1">
                <Sparkles className="h-3 w-3" /> Lain42 2.0 商业级控制台
              </Badge>
              <Badge variant="outline">React + shadcn/ui + Rust Turso</Badge>
            </div>
            <h1 className="text-2xl font-bold tracking-tight md:text-3xl">
              把想法做成能直接使用的产品
            </h1>
            <p className="text-sm leading-relaxed text-muted-foreground md:text-base">
              在门户查看 AI API、主站专线状态以及{" "}
              <span className="font-semibold text-foreground">{dlTotal}+</span>{" "}
              款自研与高星开源软件免费高速下载。
            </p>
            <div className="flex flex-wrap gap-2.5 pt-1">
              <Button variant="emerald" className="min-h-11" onClick={() => onNavigate("membership")}>
                <Crown className="h-4 w-4" /> 会员与 64 分成推广
              </Button>
              <Button variant="default" className="min-h-11" onClick={() => onNavigate("vpn")}>
                <Globe className="h-4 w-4" /> 极速专线 (¥15 / ¥30)
              </Button>
              <Button variant="outline" className="min-h-11" onClick={() => onNavigate("shop")}>
                <ShoppingBag className="h-4 w-4" /> 商城与积分充值
              </Button>
              <Button variant="outline" className="min-h-11" onClick={() => onNavigate("downloads")}>
                <Download className="h-4 w-4" /> 免费下载中心 ({dlTotal})
              </Button>
            </div>
            <div className="flex flex-wrap items-center gap-2 pt-1 text-xs text-muted-foreground">
              <span>会员免费生态福利：</span>
              <a
                href="https://moji.lilyco42.top"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 rounded-full border bg-background/80 px-2.5 py-1 text-foreground hover:border-emerald-500/50 transition-colors"
              >
                <BookOpen className="h-3.5 w-3.5 text-emerald-500" />
                Moji 免费漫画
                <ArrowUpRight className="h-3 w-3 opacity-60" />
              </a>
              <a
                href="https://lain42.top/lyco-music/"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 rounded-full border bg-background/80 px-2.5 py-1 text-foreground hover:border-emerald-500/50 transition-colors"
              >
                <Music className="h-3.5 w-3.5 text-emerald-500" />
                Lyco Music 无损音乐
                <ArrowUpRight className="h-3 w-3 opacity-60" />
              </a>
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3 sm:min-w-[260px]">
            <div className="rounded-lg border bg-background/80 p-3.5">
              <div className="text-xs text-muted-foreground">主站可达节点</div>
              <div className="mt-1 text-xl font-bold text-emerald-600 dark:text-emerald-400">
                {reachable == null ? "待获取" : reachable}
              </div>
              <div className="mt-0.5 text-[11px] text-muted-foreground">{quality?.stale ? "上次检测" : "网关连通性"}</div>
            </div>
            <div className="rounded-lg border bg-background/80 p-3.5">
              <div className="text-xs text-muted-foreground">月卡两档区分</div>
              <div className="mt-1 text-xl font-bold">¥15 / ¥30</div>
              <div className="mt-0.5 text-[11px] text-muted-foreground">100GB / 220GB</div>
            </div>
            <div className="rounded-lg border bg-background/80 p-3.5">
              <div className="text-xs text-muted-foreground">免费开源库</div>
              <div className="mt-1 text-xl font-bold">{dlTotal}+</div>
              <div className="mt-0.5 text-[11px] text-muted-foreground">夸克网盘免密直连</div>
            </div>
            <div className="rounded-lg border bg-background/80 p-3.5">
              <div className="text-xs text-muted-foreground">AI API 汇率</div>
              <div className="mt-1 text-xl font-bold">1元 = 10分</div>
              <div className="mt-0.5 text-[11px] text-muted-foreground">上游失败自动退款</div>
            </div>
          </div>
        </div>
      </Card>

      {/* Announcements */}
      {announcements.length > 0 && (
        <div className="space-y-3">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <Megaphone className="h-4 w-4 text-emerald-500" />
            最新站点公告与测速报告
          </div>
          <div className="grid gap-3 md:grid-cols-2">
            {announcements.slice(0, 4).map((a) => (
              <Card key={a.id} className="p-4 transition-colors hover:border-emerald-500/40">
                <div className="flex items-center justify-between gap-2">
                  <Badge variant={a.pinned ? "emerald" : "secondary"}>
                    {a.pinned ? "置顶公告" : "动态"} · {a.published_date}
                  </Badge>
                  {a.link_url && (
                    <a
                      href={a.link_url}
                      className="inline-flex items-center gap-1 text-xs font-medium text-emerald-600 hover:underline dark:text-emerald-400"
                    >
                      查看详情 <ArrowUpRight className="h-3 w-3" />
                    </a>
                  )}
                </div>
                <h3 className="mt-2.5 text-sm font-semibold leading-snug">{a.title}</h3>
                <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">{a.summary}</p>
              </Card>
            ))}
          </div>
        </div>
      )}

      {/* Feature Matrix */}
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <Card
          onClick={() => onNavigate("vpn")}
          className="cursor-pointer p-5 transition-all hover:border-emerald-500/40 hover:shadow-sm"
        >
          <Globe className="h-5 w-5 text-emerald-500" />
          <h3 className="mt-3 font-semibold">LYCO Connect 高速专线</h3>
          <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
            韩/美/澳/德/菲 20+ 实测高速节点，支持 AnyTLS / Reality / Hy2 端口跳跃与 120s 自动切换。
          </p>
        </Card>
        <Card
          onClick={() => onNavigate("models")}
          className="cursor-pointer p-5 transition-all hover:border-emerald-500/40 hover:shadow-sm"
        >
          <Cpu className="h-5 w-5 text-blue-500" />
          <h3 className="mt-3 font-semibold">AI API · 模型与文档</h3>
          <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
            DeepSeek / GLM / Kimi / Qwen / Claude / 生图模型，OpenAI 与 Anthropic 原生双协议兼容。
          </p>
        </Card>
        <Card
          onClick={() => onNavigate("downloads")}
          className="cursor-pointer p-5 transition-all hover:border-emerald-500/40 hover:shadow-sm"
        >
          <Download className="h-5 w-5 text-violet-500" />
          <h3 className="mt-3 font-semibold">免费高速软件下载中心</h3>
          <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
            126 款云枢自研工具 + 412 款高星开源项目（游戏/影视/音乐/电子书/效率），夸克网盘永久免密。
          </p>
        </Card>
        <Card
          onClick={() => onNavigate("account")}
          className="cursor-pointer p-5 transition-all hover:border-emerald-500/40 hover:shadow-sm"
        >
          <ShieldCheck className="h-5 w-5 text-amber-500" />
          <h3 className="mt-3 font-semibold">双钱包与零信任风控</h3>
          <p className="mt-1 text-xs leading-relaxed text-muted-foreground">
            充值积分（全站通用含代理）与赠送积分（软件/可复制资源）硬隔离，订单与权益透明可查。
          </p>
        </Card>
      </div>

      {quality && (
        <Card className="p-5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <Activity className="h-4 w-4" aria-hidden="true" />
              <h2 className="text-sm font-semibold">主站代理连通性</h2>
            </div>
            <Button variant="outline" onClick={() => onNavigate("vpn")}>查看节点状态</Button>
          </div>
          <p className="mt-2 text-sm text-muted-foreground">
            {quality.source} · {quality.stale ? "缓存结果" : "网关检测"} · {reachable} / {quality.nodes.length} 条可达
          </p>
        </Card>
      )}

    </div>
  );
}
