export type AutoTableView = {
  kind: "table";
  columns: string[];
  rows: string[][];
  summary: { key: string; value: string }[];
};

export type AutoKvView = {
  kind: "kv";
  entries: { key: string; value: string }[];
};

export type AutoView = AutoTableView | AutoKvView;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function formatCell(value: unknown): string {
  if (value === null || value === undefined) return "—";
  if (typeof value === "string") return value === "" ? "—" : value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) return `[${value.length}]`;
  const json = JSON.stringify(value);
  return json.length > 80 ? `${json.slice(0, 77)}…` : json;
}

function buildTable(items: Record<string, unknown>[], summary: { key: string; value: string }[] = []): AutoTableView {
  const columns: string[] = [];
  const seen = new Set<string>();
  for (const item of items) {
    for (const key of Object.keys(item)) {
      if (!seen.has(key)) {
        seen.add(key);
        columns.push(key);
      }
    }
  }
  const rows = items.map(item => columns.map(col => formatCell(item[col])));
  return { kind: "table", columns, rows, summary };
}

const ARRAY_KEYS = ["PageSet", "items", "rows", "data", "list", "Datas", "DataPoints", "devices", "sensors"];

/**
 * Automatically infer a structured visual representation (table or key-value list)
 * from any command's JSON return value so `--gui` is readable without custom view code.
 */
export function extractStructuredView(value: unknown): AutoView | null {
  if (Array.isArray(value)) {
    const records = value.filter(isRecord);
    if (records.length > 0 && records.length === value.length) {
      return buildTable(records);
    }
    return null;
  }

  if (!isRecord(value)) return null;

  for (const key of ARRAY_KEYS) {
    const candidate = value[key];
    if (Array.isArray(candidate) && candidate.length > 0 && candidate.every(isRecord)) {
      const summary = Object.entries(value)
        .filter(([k, v]) => k !== key && !Array.isArray(v) && !isRecord(v))
        .map(([k, v]) => ({ key: k, value: formatCell(v) }));
      return buildTable(candidate, summary);
    }
  }

  const entries = Object.entries(value).map(([k, v]) => ({ key: k, value: formatCell(v) }));
  return entries.length > 0 ? { kind: "kv", entries } : null;
}
