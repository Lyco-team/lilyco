import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const html = await readFile(process.argv[2], "utf8");
const payload = html.match(/<script id="wasm" type="text\/plain">([^<]+)<\/script>/);
assert.ok(payload, "Missing packaged WebAssembly");
const { instance } = await WebAssembly.instantiate(Buffer.from(payload[1], "base64"));
const engine = instance.exports;
const input = engine.image_allocate(2, 2);
assert.notEqual(input, 0);
new Uint8Array(engine.memory.buffer, input, 16).set([
  1, 2, 3, 4, 5, 6, 7, 8,
  9, 10, 11, 12, 13, 14, 15, 16,
]);
const result = engine.image_crop(9, 2, 1, -4);
assert.notEqual(result, 0);
assert.deepEqual([engine.crop_width(), engine.crop_height()], [1, 2]);
assert.deepEqual(
  Array.from(new Uint8Array(engine.memory.buffer, result, 8)),
  [5, 6, 7, 8, 13, 14, 15, 16],
);
assert.equal(engine.image_crop(2, 2, 2, 2), 0);
assert.equal(engine.image_allocate(8192, 8192), 0);
console.log("Lilyco Vision WebAssembly PASS");
