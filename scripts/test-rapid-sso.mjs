// Run in a disposable "lilyco-rapid new ... --sso" project with the server binary as argv[2].
// Generates a fresh key pair and credentials. No external identity service or npm dependencies.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash, generateKeyPairSync, randomUUID, sign } from "node:crypto";
import { once } from "node:events";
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
function token(params, { invalidSignature, ...overrides }) {
  const now = Math.floor(Date.now() / 1000);
  const claims = { iss: issuer, sub: "member", aud: client, iat: now, exp: now + 120,
    nonce: params.get("nonce"), ...overrides };
  const data = encode({ alg: "RS256", kid: jwk.kid }) + "." + encode(claims);
  return data + "." + sign("sha256", Buffer.from(data), invalidSignature ? untrusted : privateKey).toString("base64url");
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
    jwks_uri: issuer + "/keys", response_types_supported: ["code"],
    subject_types_supported: ["public"], id_token_signing_alg_values_supported: ["RS256"],
  });
  if (req.url === "/keys") return json({ keys: [jwk] });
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
const probe = createServer();
const origin = await listen(probe);
probe.close();
const server = spawn(process.argv[2], [], { stdio: "inherit", env: {
  ...process.env, RAPID_BIND: new URL(origin).host, RAPID_PUBLIC_ORIGIN: origin,
  RAPID_OIDC_CLIENT_ID: client, RAPID_OIDC_CLIENT_SECRET: secret,
  RAPID_OIDC_ISSUER: issuer, RAPID_OIDC_SUBJECTS: JSON.stringify(["member"]),
} });
const request = (path, headers = {}, method = "GET") =>
  fetch(origin + path, { headers, method, redirect: "manual", signal: AbortSignal.timeout(5000) });
function cookie(response, key) {
  const header = response.headers.getSetCookie().find(value => value.startsWith(key + "="));
  assert.ok(header?.includes("HttpOnly") && header.includes("SameSite=Lax"));
  return header.split(";")[0];
}
async function flow(overrides = {}) {
  const login = await request("/auth/sso/login");
  assert.equal(login.status, 303);
  const target = new URL(login.headers.get("location"));
  assert.equal(target.origin, issuer);
  const params = target.searchParams;
  assert.equal(params.get("redirect_uri"), origin + "/auth/sso/callback");
  assert.equal(params.get("code_challenge_method"), "S256");
  assert.ok(params.get("nonce") && params.get("state"));
  const code = randomUUID();
  codes.set(code, { params, overrides });
  const path = "/auth/sso/callback?" + new URLSearchParams({ code, state: params.get("state"), iss: issuer });
  return { path, headers: { cookie: cookie(login, "rapid-flow") } };
}

try {
  for (let i = 0; i < 100; i++) {
    if (server.exitCode !== null) throw Error("Rapid did not start");
    if (await request("/healthz").then(r => r.status === 204, () => false)) break;
    await delay(100);
  }
  for (const path of ["/api/tasks", "/api/hello?name=x", "/auth/me", "/docs", "/openapi.json"]) {
    assert.equal((await request(path)).status, 401, path);
  }
  assert.match(await (await request("/robots.txt")).text(), /Disallow: \/\n/);
  const invalid = await flow();
  assert.equal((await request(invalid.path)).status, 400);
  assert.equal((await request(invalid.path.replace("state=", "state=bad"), invalid.headers)).status, 400);
  assert.equal((await request(invalid.path, invalid.headers)).status, 400);
  assert.equal(exchanges, 0);
  for (const overrides of [{ invalidSignature: true }, { nonce: "wrong" }, { aud: "other" }, { exp: 1 }, { iss: "https://example.org" }, { sub: "other" }]) {
    const { path, headers } = await flow(overrides);
    assert.equal((await request(path, headers)).status, overrides.sub ? 403 : 401);
  }
  const valid = await flow();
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
  console.log("OIDC discovery, PKCE, claims, subject policy, replay, CSRF and logout passed.");
} finally {
  server.kill();
  provider.close();
  provider.closeAllConnections();
}
