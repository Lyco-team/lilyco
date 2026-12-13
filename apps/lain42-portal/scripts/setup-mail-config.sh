#!/usr/bin/env bash
# 生成/校验「多站点共享发信配置」。
#
# 设计前提（本机实测）：
#   * mail.lilyco42.top 已在 Resend 完成验证
#       - MX 10 feedback-smtp.ap-northeast-1.amazonses.com
#       - TXT "v=spf1 include:amazonses.com ~all"
#       - TXT resend._domainkey.mail.lilyco42.top = p=MIGf...
#     所以任何站点都可以用 xxx@mail.lilyco42.top 当发件人，不必各自加 DNS。
#   * lilyco42.top 另有 Cloudflare Email Routing（MX route1/2/3.mx.cloudflare.net，
#     SPF include:_spf.mx.cloudflare.net）与 Cloudflare Email Sending DKIM
#     （cf2024-1._domainkey.lilyco42.top），收信走 moji-mail Worker → R2 + 转发 163。
#
# 两条通道：
#   provider=resend     → 直连 Resend（需 re_ key，发件域 mail.lilyco42.top）
#   provider=cloudflare → 走自建网关 mail-gw（Cloudflare Email Sending）
#                         base_url=https://dl.lilyco42.top/mailgw/send
#                         凭据是 HMAC 共享密钥，不是第三方 key
#
# 用法：
#   scripts/setup-mail-config.sh                     # 生成 resend 骨架（不含真实 key）
#   RESEND_API_KEY=re_xxx scripts/setup-mail-config.sh --with-key
#   MAIL_GW_SECRET=xxx scripts/setup-mail-config.sh --cloudflare
#   scripts/setup-mail-config.sh --check             # 只看当前解析结果
set -euo pipefail

CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/lilyco-mail"
CONFIG="$CONFIG_DIR/mail.json"
SITE="${MAIL_SITE:-lain42.top}"

red() { printf '\033[31m%s\033[0m\n' "$*"; }
green() { printf '\033[32m%s\033[0m\n' "$*"; }

check() {
  echo "共享配置路径：$CONFIG"
  if [[ ! -f $CONFIG ]]; then
    red "  (不存在)"
    return 1
  fi
  local key
  key=$(sed -n 's/.*"api_key"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$CONFIG" | head -1)
  if [[ ${#key} -lt 16 || $key == *PLACEHOLDER* ]]; then
    red "  api_key 仍是占位符（长度 ${#key}），发信会降级为只打日志"
    return 1
  fi
  green "  api_key 长度 ${#key}，前缀 ${key:0:3}…"
  python3 - "$CONFIG" "$SITE" <<'PY'
import json, sys
cfg = json.load(open(sys.argv[1]))
site = sys.argv[2]
entry = (cfg.get("sites") or {}).get(site) or (cfg.get("sites") or {}).get("*") or {}
addr = entry.get("from") or cfg.get("default_from") or "no-reply@mail.lilyco42.top"
name = entry.get("from_name") or ""
print(f"  站点 {site}: from = {name + ' <' + addr + '>' if name else addr}")
print(f"  reply_to = {entry.get('reply_to') or cfg.get('default_reply_to') or '(空)'}")
PY
}

if [[ ${1:-} == "--check" ]]; then
  check || exit 1
  if curl -s -m 4 http://127.0.0.1:18099/studio/api/email/status >/dev/null 2>&1; then
    echo "服务端视角："
    curl -s -m 4 http://127.0.0.1:18099/studio/api/email/status | python3 -m json.tool
  fi
  exit 0
fi

mkdir -p "$CONFIG_DIR"
chmod 700 "$CONFIG_DIR"

KEY=""
PROVIDER="resend"
BASE_URL="https://api.resend.com/emails"
FROM_DOMAIN="mail.lilyco42.top"
if [[ ${1:-} == "--cloudflare" ]]; then
  PROVIDER="cloudflare"
  BASE_URL="${MAIL_GW_URL:-https://dl.lilyco42.top/mailgw/send}"
  FROM_DOMAIN="send.lilyco42.top"
  KEY="${MAIL_GW_SECRET:-}"
  if [[ -z $KEY ]]; then
    red "给了 --cloudflare 但没有 MAIL_GW_SECRET（网关共享密钥）"
    exit 2
  fi
fi
if [[ ${1:-} == "--with-key" ]]; then
  KEY="${RESEND_API_KEY:-}"
  if [[ -z $KEY ]]; then
    red "给了 --with-key 但没有 RESEND_API_KEY 环境变量"
    exit 2
  fi
else
  KEY="re_PLACEHOLDER"
fi

if [[ -f $CONFIG && ${1:-} != "--force" ]]; then
  green "已存在，不覆盖：$CONFIG（要重建加 --force）"
  check || true
  exit 0
fi

umask 077
cat > "$CONFIG" <<JSON
{
  "provider": "$PROVIDER",
  "api_key": "$KEY",
  "base_url": "$BASE_URL",
  "default_from": "no-reply@$FROM_DOMAIN",
  "default_reply_to": "support@lilyco42.top",
  "sites": {
    "lain42.top":     { "from_name": "lain42",   "from": "no-reply@$FROM_DOMAIN", "reply_to": "support@lilyco42.top" },
    "lilyco42.top":   { "from_name": "lilyco42", "from": "no-reply@$FROM_DOMAIN", "reply_to": "support@lilyco42.top" },
    "lycobrain.top":  { "from_name": "lycobrain","from": "no-reply@$FROM_DOMAIN" },
    "moji":           { "from_name": "墨页",     "from": "no-reply@$FROM_DOMAIN" },
    "game":           { "from_name": "lilyco-game", "from": "no-reply@$FROM_DOMAIN" },
    "cutout":         { "from_name": "cutout",   "from": "no-reply@$FROM_DOMAIN" },
    "*":              { "from_name": "lilyco42", "from": "no-reply@$FROM_DOMAIN" }
  }
}
JSON
chmod 600 "$CONFIG"
green "已写入 $CONFIG"
check || true
cat <<'TIP'

下一步：
  1) 真凭据二选一：
       RESEND_API_KEY=re_xxx scripts/setup-mail-config.sh --with-key --force
       MAIL_GW_SECRET=xxx   scripts/setup-mail-config.sh --cloudflare --force
     （密钥不要进 git；该文件 600 权限，只在磁盘上）
  2) 各站点用 MAIL_SITE=<site 键> 启动即可换署名，共用同一把密钥与发件域名
  3) 自检：curl -s localhost:18099/studio/api/email/status
TIP
