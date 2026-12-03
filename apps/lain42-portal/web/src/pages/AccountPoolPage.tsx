import { useCallback, useEffect, useState } from "react";
import { RefreshCw, Trash2, Wallet } from "lucide-react";
import { apiFetch, poolApiPath, type MeResponse } from "../lib/api";
import { Badge, Button, Card, Input } from "../components/ui/primitives";

interface PoolResp<T> {
  ok?: boolean;
  data?: T;
}

type Pool = { id: number; name: string; account_count: number; status: string };
type Account = {
  id: number;
  provider: string;
  label: string;
  status: string;
  last_checkin_at: number | null;
  last_error: string;
};
type CheckinRun = {
  id: number;
  status: string;
  total: number;
  succeeded: number;
  failed: number;
  created_at: number;
};
type CheckinResult = {
  total: number;
  succeeded: number;
  failed: number;
  items: Array<{ account_id: number; status: string; message: string }>;
};

const PROVIDERS = ["workbuddy", "qoder", "trae"] as const;
type Provider = (typeof PROVIDERS)[number];

function prettyTime(ts: number | null | undefined) {
  if (!ts) return "—";
  return new Date(ts * 1000).toLocaleString("zh-CN", { hour12: false });
}

export function AccountPoolPage({
  me,
  onNeedAuth,
}: {
  me: MeResponse | null;
  onNeedAuth: () => void;
}) {
  const [pool, setPool] = useState<Pool | null>(null);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [runs, setRuns] = useState<CheckinRun[]>([]);
  const [provider, setProvider] = useState<Provider>("workbuddy");
  const [label, setLabel] = useState("");
  const [secret, setSecret] = useState("");
  const [feedback, setFeedback] = useState<{ ok: boolean; msg: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    if (!me) return;
    try {
      const [poolRes, accountsRes, runsRes] = await Promise.all([
        apiFetch<PoolResp<{ pool: Pool }>>(poolApiPath("/pools/me")),
        apiFetch<PoolResp<{ items: Account[] }>>(poolApiPath("/accounts")),
        apiFetch<PoolResp<{ items: CheckinRun[] }>>(poolApiPath("/checkin/runs?limit=20")),
      ]);
      setPool(poolRes.data?.pool || null);
      setAccounts(accountsRes.data?.items || []);
      setRuns(runsRes.data?.items || []);
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "加载失败" });
    }
  }, [me]);

  useEffect(() => {
    load();
  }, [load]);

  async function addAccount(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setFeedback(null);
    try {
      await apiFetch(poolApiPath("/accounts"), {
        method: "POST",
        body: JSON.stringify({ provider, label, secret }),
      });
      setLabel("");
      setSecret("");
      setFeedback({ ok: true, msg: "账号已加入你的私有池，凭证已加密存储" });
      await load();
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "添加失败" });
    } finally {
      setBusy(false);
    }
  }

  async function checkin(id: number) {
    setBusy(true);
    setFeedback(null);
    try {
      const res = await apiFetch<PoolResp<CheckinResult>>(poolApiPath("/checkin/run"), {
        method: "POST",
        body: JSON.stringify({ account_ids: [id] }),
      });
      const item = res.data?.items?.[0];
      setFeedback({
        ok: res.data?.failed === 0,
        msg: `${item?.status || "unknown"}: ${item?.message || "签到已提交"}`,
      });
      await load();
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "签到失败" });
    } finally {
      setBusy(false);
    }
  }

  async function toggleAccount(account: Account) {
    setBusy(true);
    try {
      await apiFetch(poolApiPath(`/accounts/${account.id}`), {
        method: "PATCH",
        body: JSON.stringify({ status: account.status === "active" ? "paused" : "active" }),
      });
      await load();
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "更新失败" });
    } finally {
      setBusy(false);
    }
  }

  async function removeAccount(id: number) {
    if (!window.confirm("确认从私有池移除这个账号？")) return;
    setBusy(true);
    try {
      await apiFetch(poolApiPath(`/accounts/${id}`), { method: "DELETE" });
      await load();
    } catch (e) {
      setFeedback({ ok: false, msg: e instanceof Error ? e.message : "删除失败" });
    } finally {
      setBusy(false);
    }
  }

  if (!me) {
    return (
      <Card className="p-6">
        <h1 className="text-xl font-semibold">我的账号池</h1>
        <p className="mt-2 text-sm text-muted-foreground">请先登录网站账户，再用自己的账号接入私有池。</p>
        <Button className="mt-4" variant="emerald" onClick={onNeedAuth}>去登录</Button>
      </Card>
    );
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="flex items-center gap-2 text-2xl font-semibold"><Wallet className="h-5 w-5" />我的账号池</h1>
          <p className="mt-1 text-sm text-muted-foreground">你的账号只进入自己的私有池，凭证服务端加密保存。</p>
        </div>
        <div className="flex items-center gap-2">
          {pool && <Badge variant="emerald">{pool.name} · {pool.account_count} 个账号</Badge>}
          <Button size="sm" variant="outline" onClick={load}><RefreshCw className="h-4 w-4" />刷新</Button>
        </div>
      </div>

      <Card className="p-4 sm:p-5">
        <h2 className="font-semibold">接入新账号</h2>
        <form onSubmit={addAccount} className="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-[140px_1fr]">
          <select
            value={provider}
            onChange={(e) => setProvider(e.target.value as Provider)}
            className="flex h-12 w-full rounded-md border border-input bg-background px-3 text-base"
          >
            {PROVIDERS.map((p) => <option key={p} value={p}>{p}</option>)}
          </select>
          <Input className="h-12 text-base" placeholder="备注名，例如 我的 WorkBuddy" value={label} onChange={(e) => setLabel(e.target.value)} required />
          <textarea
            className="min-h-28 w-full rounded-md border border-input bg-background px-3 py-2 text-base sm:col-span-2"
            placeholder='凭证 JSON，例如 {"kind":"cookie","cookie":"...","scope":"wb-cn"}'
            value={secret}
            onChange={(e) => setSecret(e.target.value)}
            required
          />
          <div className="sm:col-span-2"><Button type="submit" variant="emerald" disabled={busy}>加入私有池</Button></div>
        </form>
        {feedback && <p className={`mt-3 break-words text-sm ${feedback.ok ? "text-emerald-600" : "text-red-500"}`}>{feedback.msg}</p>}
      </Card>

      <Card className="p-4 sm:p-5">
        <h2 className="font-semibold">账号列表</h2>
        <div className="mt-3 grid grid-cols-1 gap-3">
          {accounts.length === 0 && <p className="text-sm text-muted-foreground">还没有账号，先接入一个。</p>}
          {accounts.map((a) => (
            <div key={a.id} className="rounded-lg border p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0">
                  <div className="truncate font-medium">{a.label}</div>
                  <div className="text-xs text-muted-foreground">{a.provider} · 上次签到 {prettyTime(a.last_checkin_at)}</div>
                </div>
                <Badge variant={a.status === "active" ? "emerald" : "amber"}>{a.status}</Badge>
              </div>
              {a.last_error && <p className="mt-2 break-words text-xs text-red-500">{a.last_error}</p>}
              <div className="mt-3 flex flex-wrap gap-2">
                <Button size="sm" variant="emerald" disabled={busy} onClick={() => checkin(a.id)}>手动签到</Button>
                <Button size="sm" variant="outline" disabled={busy} onClick={() => toggleAccount(a)}>{a.status === "active" ? "暂停" : "启用"}</Button>
                <Button size="sm" variant="destructive" disabled={busy} onClick={() => removeAccount(a.id)}><Trash2 className="h-4 w-4" />删除</Button>
              </div>
            </div>
          ))}
        </div>
      </Card>

      <Card className="p-4 sm:p-5">
        <h2 className="font-semibold">签到记录</h2>
        <div className="mt-3 space-y-2">
          {runs.length === 0 && <p className="text-sm text-muted-foreground">暂无签到记录。</p>}
          {runs.map((r) => (
            <div key={r.id} className="flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-sm">
              <span>{prettyTime(r.created_at)}</span>
              <span>成功 {r.succeeded} / 失败 {r.failed} / 共 {r.total}</span>
              <Badge variant={r.status === "completed" ? "emerald" : "amber"}>{r.status}</Badge>
            </div>
          ))}
        </div>
      </Card>
    </div>
  );
}
