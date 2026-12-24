// Run against disposable local Wrangler servers only. The fixture has page_size=2.
import assert from "node:assert/strict";
const local = "http://127.0.0.1:48914";
const production = "http://127.0.0.1:48915";
async function request(path, status, method = "GET", data, headers = {}) {
  const response = await fetch(local + path, {
    method,
    headers: { "Content-Type": "application/json", ...headers },
    body: JSON.stringify(data),
  });
  assert.equal(response.status, status, method + " " + path);
  assert.match(response.headers.get("cache-control"), /no-store/);
  if (status !== 204) return response.json();
}

for (const path of ["/auth/me", "/readyz", "/api/tasks", "/openapi.json"]) {
  const res = await fetch(production + path, {
    headers: { "Cf-Access-Jwt-Assertion": "invalid" },
  });
  assert.equal(res.status, 401);
}
assert.equal((await fetch(local + "/")).status, 200);
await request("/readyz", 204);
const api = await request("/openapi.json", 200);
assert.equal(api["x-rapid-storage"], "d1");
assert.equal(
  api.paths["/api/books"].post.requestBody.content["application/json"].schema
    .properties.rating.type,
  "integer",
);
await request("/api/unknown", 404);
await request("/api/books?after=-1", 400);
await request(
  "/api/books",
  403,
  "POST",
  {},
  { Origin: "https://other.invalid" },
);
await request("/api/books", 415, "POST", {}, { "Content-Type": "text/plain" });
await request("/api/books", 413, "POST", {
  name: "x".repeat(20000),
  rating: 1,
});
for (const bad of [
  { name: " ", rating: 1 },
  { name: "猫".repeat(67), rating: 1 },
  { name: "a", rating: 2147483648 },
  { name: "a", rating: 1, extra: 1 },
]) {
  await request("/api/books", 422, "POST", bad);
}
await request("/api/books/1", 404);
await request("/api/books/1", 404, "PUT", { name: "protected", rating: 1 });
await request("/api/books/1", 404, "DELETE");
const ids = [];
try {
  for (let rating = 1; rating <= 3; rating++) {
    const saved = await request("/api/books", 201, "POST", {
      name: "测试",
      rating,
    });
    ids.push(saved.id);
    assert.equal(saved.data.rating, rating);
  }
  const page = await request("/api/books", 200);
  assert.deepEqual(
    page.items.map((row) => row.id),
    ids.slice(0, 2),
  );
  assert.equal(page.next, ids[1]);
  const rest = await request("/api/books?after=" + page.next, 200);
  assert.equal(rest.next, null);
  assert.equal(rest.items[0].id, ids[2]);
  const path = "/api/books/" + ids[0];
  await request("/api/tasks/" + ids[0], 404);
  const data = { name: "修改", rating: -1 };
  await request(path, 200, "PUT", data);
  assert.deepEqual((await request(path, 200)).data, data);
} finally {
  for (const id of ids) await request("/api/books/" + id, 204, "DELETE");
}
await request("/api/books/" + ids[0], 404);
console.log(
  "Verified Wasm models, D1 CRUD, pagination, validation and production denial",
);
