#!/usr/bin/env bash
set -euo pipefail
# Prepare (but do not publish) the production pool UI bundle locally.
# The separate /pool-app entry never overwrites the classic /var/www/studio UI.
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
WEB_DIR="$ROOT/apps/lain42-portal/web"
OUT="${1:-/tmp/lain42-pool-app-dist}"

cd "$WEB_DIR"
pnpm build:pool

rm -rf "$OUT"
mkdir -p "$OUT"
tar -C dist-pool -cf - . | tar -C "$OUT" -xf -
python3 - "$OUT" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1]) / "index.html"
s = p.read_text(encoding="utf-8")
s = s.replace('src="/assets/', 'src="/pool-app/assets/').replace('href="/assets/', 'href="/pool-app/assets/')
p.write_text(s, encoding="utf-8")
PY

echo "prepared_pool_ui=$OUT"
find "$OUT" -maxdepth 2 -type f -printf '%p %s\n' | sort
