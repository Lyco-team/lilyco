#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
export TMPDIR="${TMPDIR:-$HOME/.buildtmp/tmp}" WRANGLER_SEND_METRICS=false
if [[ "$TMPDIR" == /tmp* ]]; then export TMPDIR="$HOME/.buildtmp/tmp"; fi
mkdir -p "$TMPDIR"
work=$(mktemp -d "$TMPDIR/rapid-worker.XXXXXXXX")
cleanup() {
  for pid in "${local_pid:-}" "${production_pid:-}"; do
    if [[ -n "$pid" ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" || true; fi
  done
  rm -rf -- "$work"
}
trap cleanup EXIT
if [[ -z "${RAPID_BIN:-}" ]]; then
  cargo build --locked -p lilyco-rapid
  RAPID_BIN="${CARGO_TARGET_DIR:-$root/target}/debug/lilyco-rapid"
fi
"$RAPID_BIN" new edge-demo --serverless --dir "$work"
project="$work/edge-demo"
"$RAPID_BIN" generate resource books --field name:string --field rating:i32 --dir "$project"
sed -i 's/page_size = 40/page_size = 2/' "$project/Rapid.toml"
"$RAPID_BIN" deploy --dir "$project" --target cloudflare
cd "$project/worker"
node --test access.test.mjs
if node build.mjs publish 2>/dev/null; then echo "Empty production settings accepted" >&2; exit 1; fi
wrangler=node_modules/.bin/wrangler
"$wrangler" d1 migrations apply DB --local --config wrangler.local.json
"$wrangler" d1 execute DB --local --config wrangler.local.json --command="INSERT INTO rapid_records(owner,collection,data) VALUES ('another','books','{}')"
"$wrangler" dev --local --ip 127.0.0.1 --port 48914 --config wrangler.local.json >"$work/local.log" 2>&1 &
local_pid=$!
curl --noproxy '*' --retry 30 --retry-delay 1 --retry-connrefused -fs http://127.0.0.1:48914/healthz || { tail "$work/local.log"; exit 1; }
"$wrangler" dev --local --ip 127.0.0.1 --port 48915 >"$work/production.log" 2>&1 &
production_pid=$!
curl --noproxy '*' --retry 30 --retry-delay 1 --retry-connrefused -fs http://127.0.0.1:48915/healthz || { tail "$work/production.log"; exit 1; }
kill -0 "$local_pid" "$production_pid"
node "$root/scripts/verify-rapid-worker.mjs"
