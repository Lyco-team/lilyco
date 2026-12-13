/**
 * mail-gw —— 全站共享发信网关（Cloudflare Email Sending）
 *
 * 为什么存在：lain42 / lycobrain / moji 等站点散落在不同机器上（其中 lain42 是
 * 自建 Rust 服务，跑在 8.153.102.122），不可能每个站点都持有发信凭据。
 * 这里用 Cloudflare 的 send_email 绑定把「发信」封成一个内部 HTTP 接口，
 * 各站点只拿一个 HMAC 共享密钥，不需要 Resend key、不需要 SMTP 口令。
 *
 * 鉴权：HMAC-SHA256(GW_SECRET, `${ts}.${rawBody}`) → hex，放在
 *   x-lilyco-ts / x-lilyco-sig 两个头里；时间窗 ±300s，防重放。
 *
 * 接口：
 *   GET  /health          → { ok, from, domain }
 *   POST /send            → { id } | { error }
 *     body: { to, subject, text?, html?, from?, from_name?, reply_to? }
 *     to 可以是字符串或字符串数组（最多 20 个）
 */
const MAX_RECIPIENTS = 20;
const SKEW_SECS = 300;

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    // 挂在 /mailgw/* 路径下时把前缀剥掉，本地 workers.dev 与自定义路由同一套逻辑
    const path = url.pathname.replace(/^\/mailgw(?=\/|$)/, "") || "/";
    if (path === "/health") {
      return json({
        ok: true,
        from: env.DEFAULT_FROM,
        domain: env.ALLOWED_FROM_DOMAIN,
        provider: "cloudflare-email-sending",
      });
    }
    if (path !== "/send") return json({ error: "not found" }, 404, path);
    if (request.method !== "POST") return json({ error: "method not allowed" }, 405);

    const raw = await request.text();
    const maxBytes = Number(env.MAX_BODY_BYTES || 262144);
    if (raw.length > maxBytes) return json({ error: "payload too large" }, 413);

    const authErr = await verify(request, raw, env);
    if (authErr) return json({ error: authErr }, 401);

    let body;
    try {
      body = JSON.parse(raw);
    } catch {
      return json({ error: "invalid json" }, 400);
    }

    const to = (Array.isArray(body.to) ? body.to : [body.to])
      .map((s) => String(s || "").trim())
      .filter(Boolean);
    if (!to.length) return json({ error: "missing to" }, 400);
    if (to.length > MAX_RECIPIENTS) return json({ error: "too many recipients" }, 400);
    for (const addr of to) {
      if (!/^[^@\s]+@[^@\s]+\.[a-z]{2,}$/i.test(addr)) {
        return json({ error: `invalid recipient: ${addr}` }, 400);
      }
    }
    const subject = String(body.subject || "").replace(/[\r\n]+/g, " ").slice(0, 200);
    if (!subject) return json({ error: "missing subject" }, 400);
    const text = body.text ? String(body.text) : undefined;
    const html = body.html ? String(body.html) : undefined;
    if (!text && !html) return json({ error: "missing body" }, 400);

    // 发件人只允许用已启用 Email Sending 的域，防止被当成任意域的中继
    // 允许 `Name <addr@domain>` 或裸地址
    const fromRaw = String(body.from || env.DEFAULT_FROM).trim();
    const angle = fromRaw.match(/<([^>]+)>/);
    const fromAddr = (angle ? angle[1] : fromRaw).trim();
    const fromName = String(
      body.from_name || (angle ? fromRaw.slice(0, fromRaw.indexOf("<")).trim() : "") || env.DEFAULT_FROM_NAME || "",
    ).slice(0, 80);
    const domain = env.ALLOWED_FROM_DOMAIN;
    if (!fromAddr.toLowerCase().endsWith("@" + domain.toLowerCase())) {
      return json({ error: `from must be *@${domain}` }, 400);
    }
    const from = fromName ? `${fromName} <${fromAddr}>` : fromAddr;
    const replyTo = String(body.reply_to || env.DEFAULT_REPLY_TO || "").trim() || undefined;

    try {
      const res = await env.EMAIL.send({
        from,
        to,
        subject,
        text,
        html,
        replyTo,
      });
      return json({ ok: true, id: res?.messageId || null, to, from });
    } catch (e) {
      return json({ error: String(e?.message || e) }, 502);
    }
  },
};

async function verify(request, raw, env) {
  const secret = env.GW_SECRET;
  if (!secret) return "gateway secret not configured";
  const ts = request.headers.get("x-lilyco-ts") || "";
  const sig = request.headers.get("x-lilyco-sig") || "";
  if (!ts || !sig) return "missing signature";
  const now = Math.floor(Date.now() / 1000);
  const t = Number(ts);
  if (!Number.isFinite(t) || Math.abs(now - t) > SKEW_SECS) return "stale timestamp";
  const want = await hmacHex(secret, `${ts}.${raw}`);
  if (!timingSafeEqual(want, sig.toLowerCase())) return "bad signature";
  return null;
}

async function hmacHex(secret, msg) {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const buf = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(msg));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function timingSafeEqual(a, b) {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

function json(obj, status = 200) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: { "content-type": "application/json; charset=utf-8" },
  });
}
