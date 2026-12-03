#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build --release
BIN="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')/release/lilyco-account-pool"
mkdir -p "$ROOT/target/release-compat"
cp "$BIN" "$ROOT/target/release-compat/lilyco-account-pool"
objcopy --remove-section .note.gnu.property "$ROOT/target/release-compat/lilyco-account-pool" 2>/dev/null || true
printf '%s\n' "$ROOT/target/release-compat/lilyco-account-pool"
