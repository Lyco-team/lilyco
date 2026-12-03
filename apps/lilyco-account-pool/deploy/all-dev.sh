#!/usr/bin/env bash
set -euo pipefail
# Build and deploy the account pool plus portal (binary + web assets) to dev.
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
"$ROOT/apps/lilyco-account-pool/deploy/build-dev.sh"
"$ROOT/apps/lilyco-account-pool/deploy/deploy-dev.sh"
(cd "$ROOT/apps/lain42-portal/web" && pnpm build)
"$ROOT/apps/lilyco-account-pool/deploy/deploy-portal-dev.sh"
