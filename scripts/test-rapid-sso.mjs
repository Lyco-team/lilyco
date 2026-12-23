// Run in a disposable "lilyco-rapid new ... --sso" project with the server binary as argv[2].
// Generates a fresh key pair and credentials. No external identity service or npm dependencies.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, createHmac, generateKeyPairSync, randomUUID, sign } from "node:crypto";
import { once } from "node:events";
import { rmSync } from "node:fs";
import { createServer } from "node:http";
import { setTimeout as delay } from "node:timers/promises";

const { publicKey, privateKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
const untrusted = generateKeyPairSync("rsa", { modulusLength: 2048 }).privateKey;
const jwk = { ...publicKey.export({ format: "jwk" }), kid: "local", use: "sig", alg: "RS256" };
const encode = value => Buffer.from(JSON.stringify(value)).toString("base64url");
const client = "rapid-test";
const secret = randomUUID();
const codes = new Map();
let exchanges = 0;
let advertiseUserinfo = false;
let userinfoProfile = {
  sub: "member",
  preferred_username: "member-v1",
  email: "member@lilyco42.top",
  plan: "starter",
  roles: ["member"],
};

function signJwt(claims, useUntrusted = false) {
  const data = encode({ alg: "RS256", kid: jwk.kid }) + "." + encode(claims);
  return data + "." + sign("sha256", Buffer.from(data), useUntrusted ? untrusted : privateKey).toString("base64url");
}

function token(params, { invalidSignature, ...overrides }) {
  const now = Math.floor(Date.now() / 1000);
  const claims = { iss: issuer, sub: "member", aud: client, iat: now, exp: now + 120,
    nonce: params.get("nonce"), ...overrides };
  return signJwt(claims, invalidSignature);
}

async function listen(server) {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  return "http://127.0.0.1:" + server.address().port;
}

const provider = createServer(async (req, res) => {
  const json = value => {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(JSON.stringify(value));
  };
  if (req.url === "/.well-known/openid-configuration") return json({
    issuer, authorization_endpoint: issuer + "/authorize", token_endpoint: issuer + "/token",
    jwks_uri: issuer + "/keys",
    ...(advertiseUserinfo ? { userinfo_endpoint: issuer + "/userinfo" } : {}),
    response_types_supported: ["code"],
    subject_types_supported: ["public"], id_token_signing_alg_values_supported: ["RS256"],
  });
  if (req.url === "/keys") return json({ keys: [jwk] });
  if (req.url === "/userinfo") {
    if (!req.headers.authorization?.startsWith("Bearer ")) {
      res.writeHead(401).end();
      return;
    }
    return json(userinfoProfile);
  }
  if (req.url === "/token") {
    exchanges++;
    assert.equal(req.headers.authorization, "Basic " + Buffer.from(client + ":" + secret).toString("base64"));
    let raw = "";
    for await (const chunk of req) raw += chunk;
    const form = new URLSearchParams(raw);
    const code = form.get("code");
    const { params, overrides } = codes.get(code);
    codes.delete(code);
    assert.equal(form.get("redirect_uri"), params.get("redirect_uri"));
    assert.equal(createHash("sha256").update(form.get("code_verifier")).digest("base64url"),
      params.get("code_challenge"));
    return json({ token_type: "Bearer", access_token: randomUUID(), id_token: token(params, overrides) });
  }
  res.writeHead(404).end();
});
const issuer = await listen(provider);

async function freeOrigin() {
  const probe = createServer();
  const origin = await listen(probe);
  probe.close();
  return origin;
}

async function waitReady(server, origin) {
  for (let i = 0; i < 100; i++) {
    if (server.exitCode !== null) throw Error("Rapid did not start");
    if (await fetch(origin + "/healthz").then(r => r.status === 204, () => false)) return;
    await delay(100);
  }
  throw Error("Rapid did not become ready");
}

function cookie(response, key) {
  const header = response.headers.getSetCookie().find(value => value.startsWith(key + "="));
  assert.ok(header?.includes("HttpOnly") && header.includes("SameSite=Lax"));
  return header.split(";")[0];
}

let activeServer = null;
const syncDb = "rapid-sync-test.sqlite3";

try {
  // Phase 1: Backwards-compatible minimal OIDC flow.
  const origin = await freeOrigin();
  const request = (path, headers = {}, method = "GET", body = undefined) =>
    fetch(origin + path, { headers, method, body, redirect: "manual", signal: AbortSignal.timeout(5000) });

  activeServer = spawn(process.argv[2], [], { stdio: "inherit", env: {
    ...process.env, RAPID_BIND: new URL(origin).host, RAPID_PUBLIC_ORIGIN: origin,
    RAPID_OIDC_CLIENT_ID: client, RAPID_OIDC_CLIENT_SECRET: secret,
    RAPID_OIDC_ISSUER: issuer, RAPID_OIDC_SUBJECTS: JSON.stringify(["member"]),
  } });
  await waitReady(activeServer, origin);

  async function flow(targetOrigin, overrides = {}) {
    const login = await fetch(targetOrigin + "/auth/sso/login", { redirect: "manual" });
    assert.equal(login.status, 303);
    const target = new URL(login.headers.get("location"));
    assert.equal(target.origin, issuer);
    const params = target.searchParams;
    assert.equal(params.get("redirect_uri"), targetOrigin + "/auth/sso/callback");
    assert.equal(params.get("code_challenge_method"), "S256");
    assert.ok(params.get("nonce") && params.get("state"));
    const code = randomUUID();
    codes.set(code, { params, overrides });
    const path = "/auth/sso/callback?" + new URLSearchParams({ code, state: params.get("state"), iss: issuer });
    return { path, headers: { cookie: cookie(login, "rapid-flow") } };
  }

  for (const path of ["/api/tasks", "/api/hello?name=x", "/auth/me", "/docs", "/openapi.json"]) {
    assert.equal((await request(path)).status, 401, path);
  }
  assert.match(await (await request("/robots.txt")).text(), /Disallow: \/\n/);
  const invalid = await flow(origin);
  assert.equal((await request(invalid.path)).status, 400);
  assert.equal((await request(invalid.path.replace("state=", "state=bad"), invalid.headers)).status, 400);
  assert.equal((await request(invalid.path, invalid.headers)).status, 400);
  assert.equal(exchanges, 0);
  for (const overrides of [{ invalidSignature: true }, { nonce: "wrong" }, { aud: "other" }, { exp: 1 }, { iss: "https://example.org" }, { sub: "other" }]) {
    const { path, headers } = await flow(origin, overrides);
    assert.equal((await request(path, headers)).status, overrides.sub ? 403 : 401);
  }
  const valid = await flow(origin);
  const callback = await request(valid.path, valid.headers);
  assert.equal(callback.status, 303);
  assert.equal(callback.headers.get("location"), "/");
  assert.equal(callback.headers.get("cache-control"), "no-store");
  assert.equal((await request(valid.path, valid.headers)).status, 400);
  const session = { cookie: cookie(callback, "rapid-session") };
  assert.equal((await request("/", session)).headers.get("location"), "/auth/me");
  assert.deepEqual(await (await request("/auth/me", session)).json(), { issuer, subject: "member" });
  assert.equal((await request("/api/tasks", session)).status, 200);
  assert.equal((await request("/auth/logout", { ...session, origin: "https://example.org" }, "POST")).status, 403);
  assert.equal((await request("/auth/logout", { ...session, origin }, "POST")).status, 204);
  assert.equal((await request("/api/tasks", session)).status, 401);
  activeServer.kill();
  await once(activeServer, "exit");

  // Phase 2: Full account sync (UserInfo + /auth/sync + restart-safe rs1.* + SQLite + Back-Channel Logout + Webhook).
  advertiseUserinfo = true;
  const sessionSecret = "rapid-e2e-session-secret-0123456789abcdef";
  const webhookSecret = "rapid-e2e-webhook-secret-0123456789abcdef";
  const syncOrigin = await freeOrigin();
  const syncEnv = {
    ...process.env,
    RAPID_BIND: new URL(syncOrigin).host,
    RAPID_PUBLIC_ORIGIN: syncOrigin,
    RAPID_OIDC_CLIENT_ID: client,
    RAPID_OIDC_CLIENT_SECRET: secret,
    RAPID_OIDC_ISSUER: issuer,
    RAPID_AUTH_POLICY: "authenticated",
    RAPID_SESSION_SECRET: sessionSecret,
    RAPID_SYNC_WEBHOOK_SECRET: webhookSecret,
    RAPID_ACCOUNT_SYNC_DB: syncDb,
  };
  const req2 = (path, headers = {}, method = "GET", body = undefined) =>
    fetch(syncOrigin + path, { headers, method, body, redirect: "manual", signal: AbortSignal.timeout(5000) });

  activeServer = spawn(process.argv[2], [], { stdio: "inherit", env: syncEnv });
  await waitReady(activeServer, syncOrigin);

  const login2 = await flow(syncOrigin);
  const cb2 = await req2(login2.path, login2.headers);
  assert.equal(cb2.status, 303);
  const rs1Cookie = cookie(cb2, "rapid-session");
  assert.ok(rs1Cookie.startsWith("rapid-session=rs1."), "expected stateless rs1.* cookie");

  const me1 = await (await req2("/auth/me", { cookie: rs1Cookie })).json();
  assert.equal(me1.username, "member-v1");
  assert.equal(me1.plan, "starter");

  // Update profile at IdP -> POST /auth/sync refreshes immediately.
  userinfoProfile = { ...userinfoProfile, preferred_username: "member-v2", plan: "pro" };
  const syncedRes = await req2("/auth/sync", { cookie: rs1Cookie, origin: syncOrigin }, "POST");
  assert.equal(syncedRes.status, 200);
  const syncedMe = await syncedRes.json();
  assert.equal(syncedMe.username, "member-v2");
  assert.equal(syncedMe.plan, "pro");

  // Restart server completely: stateless rs1.* cookie + SQLite projection MUST survive restart!
  activeServer.kill();
  await once(activeServer, "exit");
  activeServer = spawn(process.argv[2], [], { stdio: "inherit", env: syncEnv });
  await waitReady(activeServer, syncOrigin);

  const meAfterRestart = await (await req2("/auth/me", { cookie: rs1Cookie })).json();
  assert.equal(meAfterRestart.username, "member-v2");
  assert.equal(meAfterRestart.plan, "pro");

  // Push HMAC-signed webhook profile update -> reflected on next request without re-login.
  const hookBody = JSON.stringify({
    event: "account.updated",
    issuer,
    subject: "member",
    username: "member-webhook",
    plan: "max",
  });
  const hookSig = "sha256=" + createHmac("sha256", webhookSecret).update(hookBody).digest("hex");
  const hookRes = await req2("/auth/sso/sync", { "content-type": "application/json", "x-rapid-signature": hookSig }, "POST", hookBody);
  assert.equal(hookRes.status, 204);
  const meAfterHook = await (await req2("/auth/me", { cookie: rs1Cookie })).json();
  assert.equal(meAfterHook.username, "member-webhook");
  assert.equal(meAfterHook.plan, "max");

  // OIDC Back-Channel Logout 1.0 immediately invalidates rs1.* session.
  const now = Math.floor(Date.now() / 1000);
  const logoutToken = signJwt({
    iss: issuer,
    sub: "member",
    aud: client,
    iat: now,
    exp: now + 120,
    jti: randomUUID(),
    events: { "http://schemas.openid.net/event/backchannel-logout": {} },
  });
  const bclRes = await req2(
    "/auth/sso/backchannel-logout",
    { "content-type": "application/x-www-form-urlencoded" },
    "POST",
    new URLSearchParams({ logout_token: logoutToken }).toString(),
  );
  assert.equal(bclRes.status, 200);
  assert.equal((await req2("/api/tasks", { cookie: rs1Cookie })).status, 401);

  // Brand-new login immediately after revocation (same second!) MUST succeed.
  const relogin = await flow(syncOrigin);
  const reloginCb = await req2(relogin.path, relogin.headers);
  assert.equal(reloginCb.status, 303);
  const freshCookie = cookie(reloginCb, "rapid-session");
  assert.equal((await req2("/api/tasks", { cookie: freshCookie })).status, 200);

  console.log("OIDC discovery, PKCE, claims, subject policy, UserInfo sync, restart-safe rs1.*, webhook sync, Back-Channel Logout, CSRF and logout passed.");
} finally {
  activeServer?.kill();
  provider.close();
  provider.closeAllConnections();
  rmSync(syncDb, { force: true });
  rmSync(syncDb + "-wal", { force: true });
  rmSync(syncDb + "-shm", { force: true });
}
