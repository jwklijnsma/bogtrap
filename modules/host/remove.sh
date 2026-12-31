#!/bin/bash
# Removes the gate and its configuration. With --purge also the keys and who was caught.
set -euo pipefail
ETC=/etc/bogtrap LIB=/usr/local/lib/bogtrap DATA=/var/lib/bogtrap
[ "$(id -u)" = 0 ] || { echo "bogtrap: run this as root" >&2; exit 1; }

WEB=none CONF='' RELOAD=true MODULE=''
# shellcheck source=/dev/null
[ ! -f "$ETC/host.env" ] || . "$ETC/host.env"

systemctl disable -q --now bogtrap-apply.path 2>/dev/null || true
if [ "$WEB" != none ] && [ -n "$CONF" ]; then
  includes=/etc/httpd/conf/extra/httpd-includes.conf
  if [ -f "$includes" ]; then sed -i "\#^Include $CONF\$#d" "$includes"; fi
  if [ "$WEB" = nginx ]; then
    rm -f /etc/nginx/modules-enabled/90-bogtrap.conf
    sed -i "\#^load_module $MODULE;\$#d" /etc/nginx/nginx.conf
    # Server blocks may still include this file.
    : > "$ETC/nginx-locations.conf"
  fi
  rm -f "$CONF"
  eval "$RELOAD" || true
fi
systemctl disable -q --now bogtrap-gate.service 2>/dev/null || true
rm -f /etc/systemd/system/bogtrap-{gate.service,apply.service,apply.path}
systemctl daemon-reload
rm -rf "$LIB"
if [ "${1:-}" = --purge ]; then
  rm -rf "$DATA"
  find "$ETC" -mindepth 1 ! -name nginx-locations.conf -delete
  userdel bogtrap 2>/dev/null || true
fi
echo "bogtrap: removed"
