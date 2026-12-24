#!/usr/bin/env bash
# Local / Linux CI verification. Keep generated apps and test records disposable.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
export TMPDIR="${TMPDIR:-$HOME/.buildtmp/tmp}"
if [[ "$TMPDIR" == /tmp* ]]; then export TMPDIR="$HOME/.buildtmp/tmp"; fi
mkdir -p "$TMPDIR"
work=$(mktemp -d "$TMPDIR/rapid-verify.XXXXXXXX")
cleanup() {
  if [[ -n "${server:-}" ]]; then kill "$server" 2>/dev/null || true; fi
  rm -rf -- "$work"
}
trap cleanup EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
cargo build --locked -p lilyco-rapid
rapid="$CARGO_TARGET_DIR/debug/lilyco-rapid"
cargo test --locked -p rapid-server --features sso

compile_api() {
  local dir="$work/$1"
  cp "$root/Cargo.lock" "$dir/"
  cat >> "$dir/Cargo.toml" <<EOF

[patch.crates-io]
rapid-server = { path = "$root/crates/rapid-server" }
rapid-core = { path = "$root/crates/rapid-core" }
EOF
  cargo build --manifest-path "$dir/Cargo.toml" -p app-server
  cp "$CARGO_TARGET_DIR/debug/app-server" "$dir/test-api"
}

"$rapid" new login --dir "$work" --sso
compile_api login
(cd "$work/login" && node "$root/scripts/test-rapid-sso.mjs" ./test-api)

"$rapid" new react --dir "$work"
compile_api react
port=$(node -e 'const s=require("node:net").createServer();s.listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})')
export RAPID_BIND="127.0.0.1:$port" RAPID_API_URL="http://127.0.0.1:$port"
(cd "$work/react" && exec ./test-api) &
server=$!
for ui in react vue svelte native antd; do
  case "$ui" in
    vue|svelte) "$rapid" new "$ui" --ui "$ui" --dir "$work" ;;
    native|antd) "$rapid" new "$ui" --ui-kit "$ui" --dir "$work" ;;
  esac
  (
    cd "$work/$ui/web"
    if [[ -f pnpm-lock.yaml ]]; then pnpm install --frozen-lockfile; else pnpm install; fi
    pnpm build
    if [[ "$ui" == react ]]; then node "$root/scripts/test-rapid-site.mjs"; fi
    node "$root/scripts/test-rapid-web.cjs"
  )
done
