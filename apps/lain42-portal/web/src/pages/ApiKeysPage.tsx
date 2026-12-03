import { useCallback, useEffect, useState } from "react";
import { KeyRound } from "lucide-react";
import { apiFetch, poolApiPath, type MeResponse } from "../lib/api";
import { Badge, Button, Card, Input } from "../components/ui/primitives";

interface PoolResp<T> {
  ok?: boolean;
  data?: T;
}

type ApiKeyInfo = {
  id: number;
  name: string;
  prefix: string;
  status: string;
  created_at: number;
};

export function ApiKeysPage({
  me,
  onNeedAuth,
}: {
  me: MeResponse | null;
  onNeedAuth: () => void;
}) {
  const [keys, setKeys] = useState<ApiKeyInfo[]>([]);
  const [name, setName] = useState("");
  const [token, setToken] = useState("");
  const [feedback, setFeedback] = useState<{ ok: boolean; msg: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    if (!me) return;
    try {
      const res = await apiFetch<PoolResp<{ items: ApiKeyInfo[] }>>(poolApiPath("/api-keys"));
      setKeys(res.data?.items || []);
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "加载失败" });
    }
  }, [me]);

  useEffect(() => {
    load();
  }, [load]);

  async function createKey(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setFeedback(null);
    try {
      const res = await apiFetch<PoolResp<{ token: string }>>(poolApiPath("/api-keys"), {
        method: "POST",
        body: JSON.stringify({ name }),
      });
      setToken(res.data?.token || "");
      setName("");
      setFeedback({ ok: true, msg: "API Key 已创建，请立即复制保存，页面不会再次显示完整 Key" });
      await load();
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "创建失败" });
    } finally {
      setBusy(false);
    }
  }

  async function revoke(id: number) {
    if (!window.confirm("确认撤销这把 API Key？")) return;
    setBusy(true);
    try {
      await apiFetch(poolApiPath(`/api-keys/${id}`), { method: "DELETE" });
      await load();
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "撤销失败" });
    } finally {
      setBusy(false);
    }
  }

  if (!me) {
    return (
      <Card className="p-6">
        <h1 className="text-xl font-semibold">API Key</h1>
        <p className="mt-2 text-sm text-muted-foreground">登录后可创建绑定你私有池的 API Key。</p>
        <Button className="mt-4" variant="emerald" onClick={onNeedAuth}>去登录</Button>
      </Card>
    );
  }

  return (
    <div className="space-y-5">
      <div>
        <h1 className="flex items-center gap-2 text-2xl font-semibold"><KeyRound className="h-5 w-5" />API Key</h1>
        <p className="mt-1 text-sm text-muted-foreground">API Key 绑定你的私有池，服务端只保存哈希与前缀。</p>
      </div>

      <Card className="p-5">
        <form onSubmit={createKey} className="flex flex-col gap-3 sm:flex-row">
          <Input className="h-12 text-base" placeholder="Key 名称，例如 Claude Code" value={name} onChange={(e) => setName(e.target.value)} required />
          <Button type="submit" variant="emerald" disabled={busy}>创建 Key</Button>
        </form>
        {feedback && <p className={`mt-3 break-words text-sm ${feedback.ok ? "text-emerald-600" : "text-red-500"}`}>{feedback.msg}</p>}
        {token && (
          <div className="mt-4 rounded-lg border bg-muted/30 p-3">
            <div className="text-xs text-muted-foreground">完整 Key（仅显示一次）</div>
            <code className="mt-1 block break-all text-sm font-mono">{token}</code>
          </div>
        )}
      </Card>

      <Card className="p-5">
        <h2 className="font-semibold">我的 Keys</h2>
        <div className="mt-3 grid grid-cols-1 gap-3">
          {keys.length === 0 && <p className="text-sm text-muted-foreground">暂无 API Key。</p>}
          {keys.map((k) => (
            <div key={k.id} className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3">
              <div className="min-w-0">
                <div className="truncate font-medium">{k.name}</div>
                <div className="break-all text-xs text-muted-foreground">{k.prefix}…</div>
              </div>
              <div className="flex items-center gap-2">
                <Badge variant={k.status === "active" ? "emerald" : "amber"}>{k.status}</Badge>
                {k.status === "active" && <Button size="sm" variant="destructive" disabled={busy} onClick={() => revoke(k.id)}>撤销</Button>}
              </div>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}
