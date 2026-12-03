#!/usr/bin/env bash
set -euo pipefail
HOST="${POOL_HOST:-lain42.top}"
BIN="${1:-/home/lilyco/code/lilyco/apps/lilyco-account-pool/target/release-compat/lilyco-account-pool}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

echo "Installing account pool binary on $HOST"
scp -o BatchMode=yes "$BIN" "$HOST:/tmp/lilyco-account-pool.new"
ssh -o BatchMode=yes "$HOST" bash -s <<'SH'
set -euo pipefail
install -d -m 0700 /etc/lilyco-account-pool /var/lib/lilyco-account-pool
if [ ! -f /etc/lilyco-account-pool/env ]; then
  ENC="$(python3 - <<'PY'
import base64, os
print(base64.b64encode(os.urandom(32)).decode())
PY
)"
  ADMIN="$(python3 - <<'PY'
import secrets
print(secrets.token_urlsafe(32))
PY
)"
  AUTH="$(python3 - <<'PY'
from pathlib import Path
value = ""
for raw in Path("/opt/studio-billing/.env").read_text(encoding="utf-8").splitlines():
    line = raw.strip()
    if not line or line.startswith("#") or "=" not in line:
        continue
    key, val = line.split("=", 1)
    if key.strip() == "BILLING_SECRET":
        value = val.strip().strip('"').strip("'")
        break
if not value:
    raise SystemExit("BILLING_SECRET missing in /opt/studio-billing/.env")
print(value)
PY
)"
  test -n "$AUTH"
AUTH_SALT="$(python3 - <<'PY'
import secrets
print(secrets.token_urlsafe(48))
PY
)"
  cat > /etc/lilyco-account-pool/env <<EOF
LILYCO_POOL_BIND=127.0.0.1:8793
LILYCO_POOL_DB=/var/lib/lilyco-account-pool/pool.db
LILYCO_POOL_ENV=production
LILYCO_POOL_AUTH_SECRET=$AUTH_SALT
LILYCO_POOL_JWT_SECRET=$AUTH
LILYCO_POOL_ENCRYPTION_KEY=$ENC
LILYCO_POOL_ADMIN_SECRET=$ADMIN
LILYCO_POOL_BUDDY_BASE_URL=http://127.0.0.1:57890
EOF
  chmod 0600 /etc/lilyco-account-pool/env
fi
install -m 0755 /tmp/lilyco-account-pool.new /usr/local/bin/lilyco-account-pool
cat > /etc/systemd/system/lilyco-account-pool.service <<'UNIT'
[Unit]
Description=Lilyco BYO Private Account Pool
After=network-online.target

[Service]
Type=simple
EnvironmentFile=/etc/lilyco-account-pool/env
ExecStart=/usr/local/bin/lilyco-account-pool
Restart=always
RestartSec=5
UMask=0077

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable lilyco-account-pool.service
systemctl restart lilyco-account-pool.service
for i in $(seq 1 20); do
  if curl -fsS http://127.0.0.1:8793/health >/dev/null; then break; fi
  sleep 1
done
curl -fsS http://127.0.0.1:8793/health
echo
systemctl is-active lilyco-account-pool.service
SH

echo "Pingap/public routing is intentionally not modified."
echo "Pool API is available on 127.0.0.1:8793; publish routes only after offline validation and an approved maintenance window."
