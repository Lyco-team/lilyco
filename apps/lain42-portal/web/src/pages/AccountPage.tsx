import { useEffect, useState } from "react";
import {
  KeyRound,
  LogOut,
  MessageSquare,
  Package,
  Receipt,
  Send,
  ShieldCheck,
  User as UserIcon,
  Wallet,
} from "lucide-react";
import {
  apiFetch,
  clearSavedInviteCode,
  getSavedInviteCode,
  setToken,
  type MeResponse,
  type OrderRecord,
} from "../lib/api";
import { Badge, Button, Card, Input } from "../components/ui/primitives";
import {
  inferCardTier,
  productDisplayTitle,
} from "../components/MembershipCard";
import { FlippablePassCard } from "../components/FlippablePassCard";

interface AccountPageProps {
  me: MeResponse | null;
  onRefreshMe: () => void;
}

export function AccountPage({ me, onRefreshMe }: AccountPageProps) {
  const [authMode, setAuthMode] = useState<"login" | "register" | "reset">("login");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [email, setEmail] = useState("");
  const [inviteCode, setInviteCode] = useState(() => getSavedInviteCode());
  const [resetEmail, setResetEmail] = useState("");
  const [resetCode, setResetCode] = useState("");
  const [resetNewPass, setResetNewPass] = useState("");
  const [bindEmail, setBindEmail] = useState("");
  const [bindEmailCode, setBindEmailCode] = useState("");
  const [bindEmailBusy, setBindEmailBusy] = useState(false);
  const [bindEmailMsg, setBindEmailMsg] = useState<{ ok: boolean; msg: string } | null>(null);
  const [authMsg, setAuthMsg] = useState<{ ok: boolean; msg: string } | null>(null);
  const [authBusy, setAuthBusy] = useState(false);

  const [orders, setOrders] = useState<OrderRecord[]>([]);

  // Support ticket state
  const [contactName, setContactName] = useState("");
  const [contactInfo, setContactInfo] = useState("");
  const [contactSubject, setContactSubject] = useState("");
  const [contactBody, setContactBody] = useState("");
  const [contactBusy, setContactBusy] = useState(false);
  const [contactMsg, setContactMsg] = useState<{ ok: boolean; msg: string } | null>(
    null
  );

  useEffect(() => {
    if (!me) {
      setOrders([]);
      return;
    }
    setContactName((prev) => prev || me.username);
    setContactInfo((prev) => prev || me.email);
    apiFetch<{ orders?: OrderRecord[] }>("/studio/api/account/orders")
      .then((res) => setOrders(res.orders || []))
      .catch(() => {});
  }, [me]);

  async function handleAuth(e: React.FormEvent) {
    e.preventDefault();
    setAuthBusy(true);
    setAuthMsg(null);
    try {
      const path =
        authMode === "login"
          ? "/studio/api/login"
          : "/studio/api/register";
      const payload =
        authMode === "login"
          ? { username: username.trim(), password }
          : {
              username: username.trim(),
              password,
              email: email.trim(),
              invite_code: inviteCode.trim(),
            };
      const res = await apiFetch<{ token?: string; admin_token?: string | null; detail?: string }>(path, {
        method: "POST",
        body: JSON.stringify(payload),
      });
      if (res.token) {
        setToken(res.token, res.admin_token ?? undefined);
        if (authMode === "register") clearSavedInviteCode();
        onRefreshMe();
        setAuthMsg({
          ok: true,
          msg: authMode === "login" ? "登录成功！" : "注册并登录成功！",
        });
      }
    } catch (err) {
      setAuthMsg({
        ok: false,
        msg: err instanceof Error ? err.message : "操作失败",
      });
    } finally {
      setAuthBusy(false);
    }
  }

  async function handleSendResetCode() {
    if (!resetEmail.trim()) {
      setAuthMsg({ ok: false, msg: "请先输入已绑定的邮箱地址" });
      return;
    }
    setAuthBusy(true);
    setAuthMsg(null);
    try {
      const res = await apiFetch<{ message?: string }>("/studio/api/password/send-reset", {
        method: "POST",
        body: JSON.stringify({ email: resetEmail.trim() }),
      });
      setAuthMsg({ ok: true, msg: res.message || "重置验证码已发送，请查收邮箱" });
    } catch (err) {
      setAuthMsg({ ok: false, msg: err instanceof Error ? err.message : "发送失败" });
    } finally {
      setAuthBusy(false);
    }
  }

  async function handleConfirmReset(e: React.FormEvent) {
    e.preventDefault();
    setAuthBusy(true);
    setAuthMsg(null);
    try {
      const res = await apiFetch<{ message?: string }>("/studio/api/password/reset", {
        method: "POST",
        body: JSON.stringify({
          email: resetEmail.trim(),
          code: resetCode.trim(),
          new_password: resetNewPass,
        }),
      });
      setAuthMsg({ ok: true, msg: res.message || "密码已重置，请登录" });
      setAuthMode("login");
      setResetCode("");
      setResetNewPass("");
    } catch (err) {
      setAuthMsg({ ok: false, msg: err instanceof Error ? err.message : "重置失败" });
    } finally {
      setAuthBusy(false);
    }
  }

  async function handleSendBindEmail() {
    if (!bindEmail.trim()) return;
    setBindEmailBusy(true);
    setBindEmailMsg(null);
    try {
      const res = await apiFetch<{ message?: string }>("/studio/api/account/email/send-code", {
        method: "POST",
        body: JSON.stringify({ email: bindEmail.trim() }),
      });
      setBindEmailMsg({ ok: true, msg: res.message || "验证码已发送，请查收邮箱" });
    } catch (err) {
      setBindEmailMsg({ ok: false, msg: err instanceof Error ? err.message : "发送失败" });
    } finally {
      setBindEmailBusy(false);
    }
  }

  async function handleVerifyBindEmail(e: React.FormEvent) {
    e.preventDefault();
    if (!bindEmailCode.trim()) return;
    setBindEmailBusy(true);
    setBindEmailMsg(null);
    try {
      const res = await apiFetch<{ email?: string }>("/studio/api/account/email/verify", {
        method: "POST",
        body: JSON.stringify({ code: bindEmailCode.trim() }),
      });
      setBindEmailMsg({ ok: true, msg: `邮箱绑定成功：${res.email || bindEmail}` });
      setBindEmailCode("");
      onRefreshMe();
    } catch (err) {
      setBindEmailMsg({ ok: false, msg: err instanceof Error ? err.message : "验证失败" });
    } finally {
      setBindEmailBusy(false);
    }
  }

  function handleLogout() {
    setToken("");
    onRefreshMe();
  }

  async function handleContact(e: React.FormEvent) {
    e.preventDefault();
    if (!contactBody.trim()) {
      setContactMsg({ ok: false, msg: "请填写具体问题或需求内容" });
      return;
    }
    setContactBusy(true);
    setContactMsg(null);
    try {
      const res = await apiFetch<{ ok: boolean; ticket_id: number }>(
        "/studio/api/contact",
        {
          method: "POST",
          body: JSON.stringify({
            kind: contactSubject.trim() || "售后支持",
            contact: contactInfo.trim() || contactName.trim() || "未填写",
            order_no: contactName.trim(),
            body: contactBody.trim(),
          }),
        }
      );
      setContactMsg({
        ok: true,
        msg: `工单已提交成功（编号 #${res.ticket_id}），我们会尽快联系您。`,
      });
      setContactSubject("");
      setContactBody("");
    } catch (err) {
      setContactMsg({
        ok: false,
        msg: err instanceof Error ? err.message : "工单提交失败",
      });
    } finally {
      setContactBusy(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <h1 className="text-2xl font-bold tracking-tight flex items-center gap-2">
            <UserIcon className="h-6 w-6 text-emerald-500" />
            账户中心与工单支持
          </h1>
          <p className="text-sm text-muted-foreground mt-1">
            管理您的双钱包积分、订阅链接、历史订单，或直接提交工单联系团队
          </p>
        </div>
        {me && (
          <Button variant="outline" size="sm" onClick={handleLogout}>
            <LogOut className="h-4 w-4" />
            退出登录
          </Button>
        )}
      </div>

      {!me ? (
        <Card className="max-w-md p-6 space-y-5">
          <div className="flex gap-2 border-b pb-3">
            <Button
              size="sm"
              variant={authMode === "login" ? "default" : "ghost"}
              onClick={() => {
                setAuthMode("login");
                setAuthMsg(null);
              }}
            >
              账号登录
            </Button>
            <Button
              size="sm"
              variant={authMode === "register" ? "default" : "ghost"}
              onClick={() => {
                setAuthMode("register");
                setAuthMsg(null);
              }}
            >
              注册新账号
            </Button>
            <Button
              size="sm"
              variant={authMode === "reset" ? "default" : "ghost"}
              onClick={() => {
                setAuthMode("reset");
                setAuthMsg(null);
              }}
            >
              找回密码
            </Button>
          </div>

          {authMode === "reset" ? (
            <form onSubmit={handleConfirmReset} className="space-y-4">
              <div className="space-y-1.5">
                <label className="text-xs font-medium text-muted-foreground">
                  已绑定邮箱
                </label>
                <div className="flex gap-2">
                  <Input
                    required
                    type="email"
                    value={resetEmail}
                    onChange={(e) => setResetEmail(e.target.value)}
                    placeholder="you@example.com"
                  />
                  <Button
                    type="button"
                    variant="outline"
                    className="shrink-0"
                    disabled={authBusy}
                    onClick={handleSendResetCode}
                  >
                    发验证码
                  </Button>
                </div>
              </div>
              <div className="space-y-1.5">
                <label className="text-xs font-medium text-muted-foreground">
                  8 位邮箱验证码
                </label>
                <Input
                  required
                  value={resetCode}
                  onChange={(e) => setResetCode(e.target.value)}
                  placeholder="输入邮件中的 8 位验证码"
                />
              </div>
              <div className="space-y-1.5">
                <label className="text-xs font-medium text-muted-foreground">
                  新密码（至少 8 位）
                </label>
                <Input
                  required
                  type="password"
                  value={resetNewPass}
                  onChange={(e) => setResetNewPass(e.target.value)}
                  placeholder="输入新密码"
                />
              </div>
              {authMsg && (
                <p className={`text-xs ${authMsg.ok ? "text-emerald-500" : "text-destructive"}`}>
                  {authMsg.msg}
                </p>
              )}
              <Button type="submit" variant="emerald" className="w-full min-h-11" disabled={authBusy}>
                <KeyRound className="h-4 w-4" />
                {authBusy ? "处理中..." : "确认重置密码"}
              </Button>
            </form>
          ) : (
          <form onSubmit={handleAuth} className="space-y-4">
            <div className="space-y-1.5">
              <label className="text-xs font-medium text-muted-foreground">
                用户名
              </label>
              <Input
                required
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                placeholder="输入用户名"
              />
            </div>

            {authMode === "register" && (
              <>
                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-muted-foreground">
                    邮箱（可选，用于找回密码与通知）
                  </label>
                  <Input
                    type="email"
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    placeholder="you@example.com"
                  />
                </div>
                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-muted-foreground">
                    邀请码（可选，通过推荐链接进入会自动填充）
                  </label>
                  <Input
                    value={inviteCode}
                    onChange={(e) => setInviteCode(e.target.value)}
                    placeholder="如 L42XXXX（选填）"
                  />
                </div>
              </>
            )}

            <div className="space-y-1.5">
              <label className="text-xs font-medium text-muted-foreground">
                密码
              </label>
              <Input
                required
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="输入密码"
              />
            </div>

            {authMsg && (
              <p
                className={`text-xs ${
                  authMsg.ok ? "text-emerald-500" : "text-destructive"
                }`}
              >
                {authMsg.msg}
              </p>
            )}

            <Button
              type="submit"
              variant="emerald"
              className="w-full"
              disabled={authBusy}
            >
              <KeyRound className="h-4 w-4" />
              {authBusy
                ? "处理中..."
                : authMode === "login"
                ? "立即登录"
                : "注册并登录"}
            </Button>
          </form>
          )}
        </Card>
      ) : (
        <>
          {/* Dual Wallet Summary */}
          <div className="grid gap-4 sm:grid-cols-3">
            <Card className="p-4 space-y-1">
              <div className="flex items-center justify-between text-xs text-muted-foreground">
                <span>当前账号</span>
                <ShieldCheck className="h-4 w-4 text-emerald-500" />
              </div>
              <div className="text-xl font-bold">{me.username}</div>
              <div className="text-xs text-muted-foreground">
                {me.email || "未绑定邮箱"}
              </div>
            </Card>

            <Card className="p-4 space-y-1 border-emerald-500/30">
              <div className="flex items-center justify-between text-xs text-muted-foreground">
                <span>付费积分（可购代理/软件）</span>
                <Wallet className="h-4 w-4 text-emerald-500" />
              </div>
              <div className="text-2xl font-bold font-mono text-emerald-600 dark:text-emerald-400">
                {me.points.paid_balance}
              </div>
              <div className="text-xs text-muted-foreground">
                10 积分 = ¥1.00，支持专线月/季/年卡
              </div>
            </Card>

            <Card className="p-4 space-y-1">
              <div className="flex items-center justify-between text-xs text-muted-foreground">
                <span>赠送积分（可购软件/工具）</span>
                <Badge variant="secondary">总计 {me.points.balance}</Badge>
              </div>
              <div className="text-2xl font-bold font-mono">
                {me.points.bonus_balance}
              </div>
              <div className="text-xs text-muted-foreground">
                活动与注册赠送，限非代理类软件使用
              </div>
            </Card>
          </div>

          {/* 邮箱绑定与通知验证 */}
          <Card className="p-4 sm:p-5 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="font-semibold text-sm">邮箱绑定与付款 / 优惠通知</div>
                <div className="text-xs text-muted-foreground">
                  绑定邮箱后可接收付款回执、密码重置验证码与会员专属优惠通知（当前：{me.email || "未绑定"}）
                </div>
              </div>
            </div>
            <form onSubmit={handleVerifyBindEmail} className="grid grid-cols-1 sm:grid-cols-3 gap-2">
              <Input
                type="email"
                value={bindEmail}
                onChange={(e) => setBindEmail(e.target.value)}
                placeholder={me.email || "输入要绑定的邮箱"}
                className="min-h-11"
              />
              <div className="flex gap-2">
                <Button
                  type="button"
                  variant="outline"
                  className="min-h-11 shrink-0"
                  disabled={bindEmailBusy}
                  onClick={handleSendBindEmail}
                >
                  发送验证码
                </Button>
                <Input
                  value={bindEmailCode}
                  onChange={(e) => setBindEmailCode(e.target.value)}
                  placeholder="8位验证码"
                  className="min-h-11"
                />
              </div>
              <Button
                type="submit"
                variant="emerald"
                className="min-h-11"
                disabled={bindEmailBusy}
              >
                {bindEmailBusy ? "验证中..." : "验证并绑定邮箱"}
              </Button>
            </form>
            {bindEmailMsg && (
              <p className={`text-xs ${bindEmailMsg.ok ? "text-emerald-500" : "text-destructive"}`}>
                {bindEmailMsg.msg}
              </p>
            )}
          </Card>

          {/* Active Entitlements / Subscriptions */}
          <Card className="p-5 space-y-4">
            <div className="flex items-center justify-between">
              <h2 className="text-base font-semibold flex items-center gap-2">
                <Package className="h-4 w-4 text-emerald-500" />
                已开通服务与订阅链接 ({me.entitlements.length})
              </h2>
            </div>

            {me.entitlements.length === 0 ? (
              <p className="text-sm text-muted-foreground py-4">
                暂无已开通的订阅或软件授权，前往「积分商城」即可自助兑换。
              </p>
            ) : (
              <div className="grid gap-5 lg:grid-cols-2">
                {me.entitlements.map((ent, idx) => {
                  const rawSub = ent.meta?.sub_url || "";
                  const expiresRaw = ent.expires_at || ent.meta?.expires_at || "";
                  const expiresText = expiresRaw
                    ? new Date(expiresRaw).toLocaleDateString("zh-CN", {
                        year: "numeric",
                        month: "2-digit",
                        day: "2-digit",
                      })
                    : "PERMANENT";
                  const trafficGb = ent.meta?.traffic_gb;
                  const tier = inferCardTier(ent.product);
                  const cardTitle = productDisplayTitle(ent.product);

                  return (
                    <FlippablePassCard
                      key={`${ent.product}-${idx}`}
                      tier={tier}
                      title={cardTitle}
                      holder={me.username.toUpperCase()}
                      licenseKey={ent.license_key}
                      expiresText={expiresText}
                      quotaText={trafficGb ? `${trafficGb} GB/月` : undefined}
                      status={ent.status}
                      rawSubUrl={rawSub}
                    />
                  );
                })}
              </div>
            )}
          </Card>

          {/* Order History */}
          <Card className="p-5 space-y-4">
            <h2 className="text-base font-semibold flex items-center gap-2">
              <Receipt className="h-4 w-4 text-emerald-500" />
              历史订单记录 ({orders.length})
            </h2>
            {orders.length === 0 ? (
              <p className="text-sm text-muted-foreground">暂无历史订单记录。</p>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-sm">
                  <thead className="border-b text-xs text-muted-foreground">
                    <tr>
                      <th className="py-2 text-left font-medium">订单号</th>
                      <th className="py-2 text-left font-medium">商品</th>
                      <th className="py-2 text-left font-medium">方式</th>
                      <th className="py-2 text-right font-medium">积分变动</th>
                      <th className="py-2 text-right font-medium">时间</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y">
                    {orders.map((o) => {
                      const delta = o.points_delta ?? o.points_amount ?? 0;
                      const ts =
                        typeof o.created_at === "number"
                          ? new Date(o.created_at * 1000).toLocaleString("zh-CN")
                          : o.created_at;
                      return (
                        <tr key={o.order_no}>
                          <td className="py-2.5 font-mono text-xs">{o.order_no}</td>
                          <td className="py-2.5 text-xs">{o.product}</td>
                          <td className="py-2.5">
                            <Badge variant="outline">
                              {o.payment_method || o.status || "积分"}
                            </Badge>
                          </td>
                          <td className="py-2.5 text-right font-mono text-xs">
                            {delta > 0 ? `+${delta}` : delta}
                          </td>
                          <td className="py-2.5 text-right text-xs text-muted-foreground">
                            {ts}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </Card>
        </>
      )}

      {/* Support / Contact Ticket Form (available to both guests and logged-in users) */}
      <Card className="p-5 space-y-4">
        <div>
          <h2 className="text-base font-semibold flex items-center gap-2">
            <MessageSquare className="h-4 w-4 text-emerald-500" />
            工单反馈 / 联系团队
          </h2>
          <p className="text-xs text-muted-foreground mt-1">
            节点异常、充值掉单、大客户定制或软件建议，均可直接提交工单，记录将持久化保存。
          </p>
        </div>

        <form onSubmit={handleContact} className="space-y-3">
          <div className="grid gap-3 sm:grid-cols-3">
            <Input
              value={contactName}
              onChange={(e) => setContactName(e.target.value)}
              placeholder="称呼 / 用户名"
            />
            <Input
              value={contactInfo}
              onChange={(e) => setContactInfo(e.target.value)}
              placeholder="联系方式（邮箱 / Telegram / 微信）"
            />
            <Input
              value={contactSubject}
              onChange={(e) => setContactSubject(e.target.value)}
              placeholder="主题（如：节点测速 / 充值核对）"
            />
          </div>
          <textarea
            rows={4}
            value={contactBody}
            onChange={(e) => setContactBody(e.target.value)}
            placeholder="请详细描述您遇到的问题、订单号或需求..."
            className="flex w-full rounded-md border border-input bg-background px-3 py-2 text-sm shadow-xs placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          />
          <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
            {contactMsg ? (
              <span
                className={`text-xs ${
                  contactMsg.ok ? "text-emerald-500" : "text-destructive"
                }`}
              >
                {contactMsg.msg}
              </span>
            ) : (
              <span className="text-xs text-muted-foreground">
                支持游客直接留言，登录后自动预填账号信息
              </span>
            )}
            <Button type="submit" variant="emerald" disabled={contactBusy}>
              <Send className="h-4 w-4" />
              {contactBusy ? "提交中..." : "提交工单"}
            </Button>
          </div>
        </form>
      </Card>
    </div>
  );
}
