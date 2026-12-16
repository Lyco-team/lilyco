// Requires Miniflare (v5 with convertV4MiniflareOptions, or v4).
const mf = require("miniflare");
const { readFileSync } = require("node:fs");
const { resolve } = require("node:path");
const assert = require("node:assert/strict");

async function main() {
  const dir = resolve(process.argv[2] || "target/worker-smoke");
  const wasm = readFileSync(resolve(dir, "worker_smoke_bg.wasm"));
  const options = {
    compatibilityDate: "2026-12-01",
    modulesRoot: dir,
    modules: [
      { type: "ESModule", path: resolve(dir, "entry.mjs"), contents: `
        import * as compiled from "./worker_smoke_bg.wasm";
        import * as glue from "./worker_smoke_bg.js";
        const instance = new WebAssembly.Instance(compiled.default, {"./worker_smoke_bg.js": glue});
        glue.__wbg_set_wasm(instance.exports);
        export default {fetch() {
          const {verify_sample} = instance.exports;
          return Response.json({
            query: verify_sample(0), notify: verify_sample(1), mismatch: verify_sample(2)
          });
        }};
      ` },
      { type: "ESModule", path: resolve(dir, "worker_smoke_bg.js") },
      { type: "CompiledWasm", path: resolve(dir, "worker_smoke_bg.wasm") },
    ],
  };
  const runtime = new mf.Miniflare(mf.convertV4MiniflareOptions?.(options) ?? options);
  try {
    const result = await runtime.dispatchFetch("https://local.test/");
    assert.equal(result.status, 200, await result.clone().text());
    const checks = await result.json();
    assert.deepEqual(checks, { query: 1000, notify: 1000, mismatch: 0 });
    console.log({ wasmBytes: wasm.length, ...checks });
  } finally {
    await runtime.dispose();
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
