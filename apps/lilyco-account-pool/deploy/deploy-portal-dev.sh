#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
PORTAL_DIR="$ROOT/apps/lain42-portal"
WEB_DIST="$PORTAL_DIR/web/dist"
HOST="${PORTAL_HOST:-lain42-dev}"
echo "Building portal musl binary"
mkdir -p /tmp/musl-cc-wrap
cat > /tmp/musl-cc-wrap/x86_64-linux-musl-gcc <<'WRAP'
#!/usr/bin/env bash
args=()
for a in "$@"; do
  case "$a" in
    --target=*) ;;
    *) args+=("$a") ;;
  esac
done
exec /usr/bin/zig cc -target x86_64-linux-musl "${args[@]}"
WRAP
chmod +x /tmp/musl-cc-wrap/x86_64-linux-musl-gcc
cd "$PORTAL_DIR"
PATH=/tmp/musl-cc-wrap:$PATH RUSTC_WRAPPER= SCCACHE_DISABLE=1 cargo build --profile dev-deploy --target x86_64-unknown-linux-musl
TD="$(cd "$PORTAL_DIR" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
BIN="$TD/x86_64-unknown-linux-musl/dev-deploy/lain42-portal"
scp -o BatchMode=yes "$BIN" "$HOST:/tmp/lain42-portal.new"
ssh -o BatchMode=yes "$HOST" bash -s <<'SH'
set -euo pipefail
install -m 0755 /tmp/lain42-portal.new /usr/local/bin/lain42-portal
systemctl restart lain42-portal-dev.service
for i in $(seq 1 20); do
  if curl -fsS http://127.0.0.1/api/status >/dev/null; then break; fi
  sleep 1
done
systemctl is-active lain42-portal-dev.service
curl -fsS -o /dev/null -w 'public_health=%{http_code}\n' -k https://dev.lain42.top/api/pool/health
SH
if [ -d "$WEB_DIST" ]; then
  ssh -o BatchMode=yes "$HOST" 'mkdir -p /var/www/lain42-portal-web'
  tar -C "$WEB_DIST" -cf - . | ssh -o BatchMode=yes "$HOST" 'tar -C /var/www/lain42-portal-web -xf -'
fi
