#!/usr/bin/env bash
set -euo pipefail
HOST="${POOL_HOST:-lain42-dev}"
BIN="${1:-/home/lilyco/code/lilyco/apps/lilyco-account-pool/target/release-compat/lilyco-account-pool}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
echo "Uploading account pool to $HOST"
scp -o BatchMode=yes "$BIN" "$HOST:/tmp/lilyco-account-pool.new"
ssh -o BatchMode=yes "$HOST" bash -s <<'SH'
set -euo pipefail
install -m 0755 /tmp/lilyco-account-pool.new /usr/local/bin/lilyco-account-pool
systemctl restart lilyco-account-pool.service
for i in $(seq 1 20); do
  if curl -fsS http://127.0.0.1:8793/health >/dev/null; then break; fi
  sleep 1
done
curl -fsS http://127.0.0.1:8793/health
echo
curl -fsS http://127.0.0.1/api/pool/health
echo
systemctl is-active lilyco-account-pool.service
SH
