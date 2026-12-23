import { test } from "node:test";
import assert from "node:assert/strict";
import { SignJWT, generateKeyPair } from "jose";
import { identity } from "./access.mjs";

test("Access requires a valid team, signature, expiration, audience and subject", async () => {
  const env = { ACCESS_TEAM: "rapid-test", ACCESS_AUD: "application" };
  const issuer = "https://rapid-test.cloudflareaccess.com";
  const { privateKey, publicKey } = await generateKeyPair("RS256");
  const keys = (url) => {
    assert.equal(url.href, issuer + "/cdn-cgi/access/certs");
    return publicKey;
  };
  async function check(payload, signingKey = privateKey) {
    const jwt = await new SignJWT({
      iss: issuer,
      aud: "application",
      sub: "123",
      exp: Math.floor(Date.now() / 1000) + 60,
      ...payload,
    })
      .setIssuedAt()
      .setProtectedHeader({ alg: "RS256" })
      .sign(signingKey);
    return identity(
      new Request("https://example.org", {
        headers: { "cf-access-jwt-assertion": jwt },
      }),
      env,
      keys,
    );
  }
  assert.equal(
    await identity(new Request("https://example.org"), env, keys),
    null,
  );
  assert.equal(await check({}), issuer + "/123");
  for (const payload of [
    { iss: "https://example.org" },
    { aud: "wrong" },
    { exp: 0 },
    { sub: "" },
  ])
    assert.equal(await check(payload), null);
  assert.equal(
    await check({}, (await generateKeyPair("RS256")).privateKey),
    null,
  );
});

test("Lilyco shared cookie mode verifies ls2.* HMAC tokens and falls back to session introspection", async () => {
  const { createHmac } = await import("node:crypto");
  const secret = "lilyco-worker-test-secret-0123456789abcdef";
  const now = Math.floor(Date.now() / 1000);
  const body = Buffer.from(JSON.stringify({ uid: 42, u: "alice", iat: now, exp: now + 300 })).toString("base64url");
  const sig = createHmac("sha256", secret).update(`ls2.${body}`).digest("base64url");
  const validLs2 = `ls2.${body}.${sig}`;

  const env = {
    LILYCO_ACCOUNT_ORIGIN: "https://lilyco42.top",
    LILYCO_SESSION_SECRET: secret,
  };

  // Duplicate stale cookie MUST NOT shadow valid ls2.* cookie.
  const ls2Sub = await identity(
    new Request("https://app.lilyco42.top", {
      headers: { Cookie: `lilyco_session=stale; lilyco_session=${validLs2}` },
    }),
    env,
  );
  assert.equal(ls2Sub, "https://lilyco42.top/42");

  // Tampered ls2.* is rejected.
  assert.equal(
    await identity(
      new Request("https://app.lilyco42.top", {
        headers: { Cookie: `lilyco_session=${validLs2}x` },
      }),
      env,
    ),
    null,
  );

  // Opaque token introspects against /api/v1/account/session.
  const opaqueSub = await identity(
    new Request("https://app.lilyco42.top", {
      headers: { Authorization: "Bearer opaque-session-token" },
    }),
    { LILYCO_ACCOUNT_ORIGIN: "https://lilyco42.top" },
    undefined,
    async (url, init) => {
      assert.equal(url, "https://lilyco42.top/api/v1/account/session");
      assert.equal(init.headers.Authorization, "Bearer opaque-session-token");
      return new Response(JSON.stringify({ ok: true, id: "77", user: { id: 77, username: "bob" } }), { status: 200 });
    },
  );
  assert.equal(opaqueSub, "https://lilyco42.top/77");
});
