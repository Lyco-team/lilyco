import { createRemoteJWKSet, jwtVerify } from "jose";

const enc = new TextEncoder();
const dec = new TextDecoder();

let cached;

function b64urlDecode(str) {
  const pad = str.length % 4 === 0 ? "" : "=".repeat(4 - (str.length % 4));
  const bin = atob(str.replace(/-/g, "+").replace(/_/g, "/") + pad);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

function b64urlEncode(bytes) {
  let bin = "";
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function constantTimeEqual(a, b) {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

function extractLilycoTokens(request, cookieName = "lilyco_session") {
  const tokens = [];
  const seen = new Set();
  const push = (val) => {
    const t = String(val ?? "").trim();
    if (t && !seen.has(t)) {
      seen.add(t);
      tokens.push(t);
    }
  };
  const cookie = request.headers.get("Cookie") ?? "";
  for (const part of cookie.split(";")) {
    const [k, ...rest] = part.trim().split("=");
    if (k === cookieName) push(rest.join("="));
  }
  const bearer = (request.headers.get("Authorization") ?? "").replace(/^Bearer\s+/i, "").trim();
  if (bearer) push(bearer);
  return tokens;
}

async function verifyLs2(secret, token) {
  const parts = token.split(".");
  if (parts.length !== 3 || parts[0] !== "ls2" || !parts[1] || !parts[2]) return null;
  const key = await crypto.subtle.importKey(
    "raw",
    enc.encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = new Uint8Array(await crypto.subtle.sign("HMAC", key, enc.encode(`ls2.${parts[1]}`)));
  if (!constantTimeEqual(b64urlEncode(sig), parts[2])) return null;
  try {
    const parsed = JSON.parse(dec.decode(b64urlDecode(parts[1])));
    if (!parsed || typeof parsed !== "object") return null;
    if (typeof parsed.exp === "number" && parsed.exp < Math.floor(Date.now() / 1000)) return null;
    const uid = parsed.uid;
    if (typeof uid === "number") return String(uid);
    if (typeof uid === "string" && uid.trim()) return uid.trim();
    return null;
  } catch {
    return null;
  }
}

async function lilycoIdentity(request, env, fetcher = fetch) {
  const origin = String(env.LILYCO_ACCOUNT_ORIGIN ?? "").replace(/\/+$/, "");
  if (!/^https:\/\/[a-z0-9.-]+$/i.test(origin) && !/^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/i.test(origin)) {
    return null;
  }
  const tokens = extractLilycoTokens(request, env.LILYCO_COOKIE_NAME || "lilyco_session");
  if (!tokens.length) return null;
  const secret = String(env.LILYCO_SESSION_SECRET ?? "").trim();
  for (const token of tokens) {
    if (token.startsWith("ls2.") && secret) {
      const sub = await verifyLs2(secret, token);
      if (sub) return origin + "/" + sub;
      continue;
    }
    try {
      const res = await fetcher(origin + "/api/v1/account/session", {
        headers: { Authorization: "Bearer " + token },
        signal: AbortSignal.timeout(3000),
      });
      if (!res.ok) continue;
      const body = await res.json();
      const id = body?.user?.id ?? body?.id;
      if (body?.ok && id != null && String(id).trim()) {
        return origin + "/" + String(id).trim();
      }
    } catch {
      // Try next token candidate or degrade cleanly.
    }
  }
  return null;
}

export async function identity(request, env, resolveKeys = createRemoteJWKSet, fetcher = fetch) {
  if (env.LILYCO_ACCOUNT_ORIGIN && !env.ACCESS_TEAM) {
    return lilycoIdentity(request, env, fetcher);
  }
  const token = request.headers.get("Cf-Access-Jwt-Assertion");
  const { ACCESS_TEAM: team, ACCESS_AUD: audience } = env;
  if (!token || !team || !/^[a-z0-9-]+$/.test(team) || !audience) return null;
  const issuer = "https://" + team + ".cloudflareaccess.com";
  if (cached?.issuer !== issuer) {
    cached = {
      issuer,
      keys: resolveKeys(new URL(issuer + "/cdn-cgi/access/certs")),
    };
  }
  try {
    const { payload } = await jwtVerify(token, cached.keys, {
      algorithms: ["RS256"],
      issuer,
      audience,
      requiredClaims: ["exp", "sub", "iat"],
    });
    return typeof payload.sub === "string" && payload.sub
      ? issuer + "/" + payload.sub
      : null;
  } catch {
    return null;
  }
}
