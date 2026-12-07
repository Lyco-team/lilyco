import { useCallback, useEffect, useState } from "react";
import { apiFetch, type AdminReferralOverview } from "../lib/api";

function fmtCny(cents: number): string {
  return `¥${(cents / 100).toFixed(2)}`;
}

export function AdminReferralsTab() {
  const [data, setData] = useState<AdminReferralOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [busyId, setBusyId] = useState<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const res = await apiFetch<{ ok: boolean; overview: AdminReferralOverview }>(
        "/api/admin/referrals"
      );
      setData(res.overview);
    } catch (err) {
      setError(err instanceof Error ? err.message : "加载分销数据失败");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function updatePayout(payoutId: number, status: "paid" | "rejected") {
    const note =
      status === "paid" ? "管理员已审核打款" : "管理员已驳回并退回佣金余额";
    setBusyId(payoutId);
    setError("");
    try {
      await apiFetch("/api/admin/referrals/payout-status", {
        method: "POST",
        body: JSON.stringify({ payout_id: payoutId, status, admin_note: note }),
      });
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "审核操作失败");
    } finally {
      setBusyId(null);
    }
  }

  if (loading && !data) {
    return <p className="ops-muted">正在加载分销返佣数据…</p>;
  }

  return (
    <div className="ops-stack">
      {error && (
        <p className="ops-card" role="alert">
          {error}
        </p>
      )}
      {data && (
        <>
          <div className="ops-grid ops-grid-four">
            <article className="ops-card ops-metric">
              <div className="ops-muted">推广员总数</div>
              <strong>{data.total_promoters}</strong>
              <div className="ops-muted">已生成邀请码用户</div>
            </article>
            <article className="ops-card ops-metric">
              <div className="ops-muted">已绑定下级用户</div>
              <strong>{data.total_bound_users}</strong>
              <div className="ops-muted">通过邀请码注册/绑定</div>
            </article>
            <article className="ops-card ops-metric">
              <div className="ops-muted">累计已结算返佣</div>
              <strong>{fmtCny(data.total_commission_cents)}</strong>
              <div className="ops-muted">64 / 82 / 91 分成汇总</div>
            </article>
            <article className="ops-card ops-metric">
              <div className="ops-muted">待审核提现</div>
              <strong>{fmtCny(data.pending_payout_cents)}</strong>
              <div className="ops-muted">等待打款审核</div>
            </article>
          </div>

          <article className="ops-card">
            <h2>提现申请审核</h2>
            {data.payouts.length === 0 ? (
              <div className="ops-empty">暂无提现申请</div>
            ) : (
              <ul className="ops-list">
                {data.payouts.map((p) => (
                  <li key={p.id}>
                    <div>
                      <div>
                        <strong>{p.username || `用户#${p.user_id}`}</strong> ·{" "}
                        <span className="ops-mono">{fmtCny(p.amount_cents)}</span> ·{" "}
                        {p.payout_method.toUpperCase()}
                      </div>
                      <div className="ops-muted">
                        收款：{p.payout_account} · 状态：{p.status}
                        {p.admin_note ? `（${p.admin_note}）` : ""}
                      </div>
                    </div>
                    <div className="ops-toolbar">
                      {p.status === "pending" ? (
                        <>
                          <button
                            type="button"
                            className="ops-button"
                            disabled={busyId === p.id}
                            onClick={() => updatePayout(p.id, "paid")}
                          >
                            标记已打款
                          </button>
                          <button
                            type="button"
                            className="ops-button"
                            disabled={busyId === p.id}
                            onClick={() => updatePayout(p.id, "rejected")}
                          >
                            驳回退款
                          </button>
                        </>
                      ) : (
                        <span className="ops-status">{p.status}</span>
                      )}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </article>

          <article className="ops-card">
            <h2>最近返佣明细</h2>
            {data.recent_commissions.length === 0 ? (
              <div className="ops-empty">暂无返佣流水</div>
            ) : (
              <ul className="ops-list">
                {data.recent_commissions.map((c) => (
                  <li key={c.id}>
                    <div>
                      <div>
                        <strong>{c.buyer_username || `用户#${c.buyer_user_id}`}</strong> 购买{" "}
                        <span className="ops-mono">{c.product_code}</span>（{c.membership_tier.toUpperCase()}）
                      </div>
                      <div className="ops-muted ops-mono">
                        {c.order_no} · 实付 {fmtCny(c.order_amount_cents)} · 比例{" "}
                        {(c.commission_bps / 100).toFixed(0)}%
                      </div>
                    </div>
                    <span className="ops-mono">
                      <strong>+{fmtCny(c.commission_cents)}</strong>
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </article>
        </>
      )}
    </div>
  );
}
