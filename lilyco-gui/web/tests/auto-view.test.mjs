import assert from "node:assert/strict";
import test from "node:test";
import { extractStructuredView } from "../src/auto-view.ts";

test("extracts table from array of objects", () => {
  const view = extractStructuredView([
    { DeviceID: 101, Name: "网关A", IsOnline: true },
    { DeviceID: 102, Name: "网关B", IsOnline: false },
  ]);
  assert.equal(view?.kind, "table");
  assert.deepEqual(view?.columns, ["DeviceID", "Name", "IsOnline"]);
  assert.equal(view?.rows.length, 2);
  assert.deepEqual(view?.rows[0], ["101", "网关A", "true"]);
});

test("extracts table and summary from paginated PageSet object", () => {
  const view = extractStructuredView({
    PageIndex: 1,
    RecordCount: 2,
    PageSet: [
      { ProjectID: 1472244, Name: "智慧市政" },
    ],
  });
  assert.equal(view?.kind, "table");
  assert.deepEqual(view?.columns, ["ProjectID", "Name"]);
  assert.deepEqual(view?.summary, [
    { key: "PageIndex", value: "1" },
    { key: "RecordCount", value: "2" },
  ]);
});

test("extracts key-value view from single object", () => {
  const view = extractStructuredView({ ApiTag: "temp", HttpIp: "172.18.1.13", HttpPort: 80 });
  assert.equal(view?.kind, "kv");
  assert.equal(view?.entries.length, 3);
});

test("returns null for primitive values", () => {
  assert.equal(extractStructuredView("ok"), null);
  assert.equal(extractStructuredView(42), null);
});
