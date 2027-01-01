#!/bin/bash
# Installs the gate on this server and connects the web server. Run as root; running it again
# updates. Used by the DirectAdmin plugin and the Plesk extension, and works without a panel:
#
#   ./setup.sh --web apache                 Apache of the distribution
#   ./setup.sh --web nginx                  nginx (builds the module for the installed version)
#   ./setup.sh --web none                   only the gate
#   ./setup.sh --panel directadmin|plesk    what the panels use
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
ETC=/etc/bogtrap LIB=/usr/local/lib/bogtrap DATA=/var/lib/bogtrap

say() { printf 'bogtrap: %s\n' "$*"; }
die() { printf 'bogtrap: %s\n' "$*" >&2; exit 1; }

web='' panel=none
while [ $# -gt 0 ]; do
  case "$1" in
    --web) web="${2:-}"; shift 2 ;;
    --panel) panel="${2:-}"; shift 2 ;;
    *) die "unknown option $1; read the top of $0" ;;
  esac
done
[ "$(id -u)" = 0 ] || die "run this as root"
command -v systemctl >/dev/null || die "this needs systemd"
case "$panel" in none|directadmin|plesk) ;; *) die "unknown panel $panel" ;; esac
[ "$panel" = none ] || web=apache
case "$web" in apache|nginx|none) ;; *) die "choose --web apache, nginx or none" ;; esac

if [ "$panel" = directadmin ]; then
  kind="$(sed -n 's/^webserver=//p' /usr/local/directadmin/custombuild/options.conf 2>/dev/null || true)"
  case "$kind" in
    apache|nginx_apache) ;;
    openlitespeed)
      web=openlitespeed
      [ -d /etc/openlitespeed/conf.d ] || die "update DirectAdmin and OpenLiteSpeed first: this needs DirectAdmin 1.690 or newer"
      ;;
    nginx) web=nginx_list ;;
    *) die "the web server is '${kind:-unknown}'; this works with apache, nginx, nginx_apache and openlitespeed" ;;
  esac
fi

packages() {
  if command -v apt-get >/dev/null; then
    apt-get update -q >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y -q "$@" >/dev/null
  else
    "$(command -v dnf || command -v yum)" install -y -q "$@" >/dev/null
  fi
}

# ---- the gate ----
gate="$here/bin/bogtrap-gate-$(uname -m)"
[ -f "$gate" ] || die "no gate for $(uname -m) in this package"
id bogtrap >/dev/null 2>&1 || useradd --system --home-dir "$DATA" --no-create-home --shell /usr/sbin/nologin bogtrap
install -d -m 0755 "$ETC" "$LIB"
install -d -m 0700 -o bogtrap -g bogtrap "$DATA"
install -m 0755 "$gate" "$LIB/bogtrap-gate.new" && mv "$LIB/bogtrap-gate.new" "$LIB/bogtrap-gate"
install -m 0755 "$here/bogtrap-apply" "$LIB/bogtrap-apply"
install -m 0755 "$here/remove.sh" "$LIB/remove.sh"

if [ "$panel" != none ] && [ ! -s "$DATA/policy.json" ]; then
  # Many websites of others at once: watch first. Blocking is a choice in the panel.
  printf '{\n  "prefix": "ops-archive",\n  "block": false\n}\n' > "$DATA/policy.json"
  chown bogtrap:bogtrap "$DATA/policy.json"; chmod 0600 "$DATA/policy.json"
  say "only watches for now; turn on blocking in the panel"
fi

secret() { head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'; }
if [ ! -s "$ETC/gate.env" ]; then
  (umask 077; cat > "$ETC/gate.env" <<ENV
BT_GATE_TOKEN=$(secret)
BT_PROXY_KEY=$(secret)
BT_LISTEN=127.0.0.1:7000
BT_ADMIN_LISTEN=127.0.0.1:7001
BT_DATA=$DATA
ENV
  )
  say "new keys in $ETC/gate.env"
fi
# What the page in the panel needs to talk to the gate, readable for the panel alone.
(umask 077; sed -n 's/^BT_GATE_TOKEN=//p' "$ETC/gate.env" > "$ETC/panel.token")
case "$panel" in
  directadmin) reader="admin" ;;
  plesk) reader=psaadm ;;
  *) reader='' ;;
esac
if [ -n "$reader" ] && getent group "$reader" >/dev/null; then
  chgrp "$reader" "$ETC/panel.token"; chmod 0640 "$ETC/panel.token"
fi

cat > /etc/systemd/system/bogtrap-gate.service <<UNIT
[Unit]
Description=Bogtrap gate: decoys for AI attack agents
After=network.target

[Service]
User=bogtrap
EnvironmentFile=$ETC/gate.env
ExecStart=$LIB/bogtrap-gate
Restart=always
RestartSec=2
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6
CapabilityBoundingSet=
ReadWritePaths=$DATA
LimitNOFILE=8192

[Install]
WantedBy=multi-user.target
UNIT
cat > /etc/systemd/system/bogtrap-apply.service <<UNIT
[Unit]
Description=Bogtrap: bring the web server up to date with the settings

[Service]
Type=oneshot
ExecStart=$LIB/bogtrap-apply
SyslogLevel=notice
LogLevelMax=notice
UNIT
cat > /etc/systemd/system/bogtrap-apply.path <<UNIT
[Unit]
Description=Bogtrap: watch the settings

[Path]
PathChanged=$DATA/policy.json

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable -q bogtrap-gate.service
systemctl restart bogtrap-gate.service

# ---- the web server ----
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
module='' conf='' check=true reload=true keep='' source='' alive=''

if [ "$web" = apache ]; then
  if ! command -v apxs >/dev/null && ! command -v apxs2 >/dev/null; then
    [ "$panel" != directadmin ] || die "apxs is missing; build Apache again with CustomBuild"
    say "installing what is needed to build the Apache module"
    if command -v apt-get >/dev/null; then packages apache2-dev gcc; else packages httpd-devel gcc redhat-rpm-config; fi
  fi
  apxs="$(command -v apxs || command -v apxs2)"
  cp "$here/apache/mod_bogtrap.c" "$work/"
  (cd "$work" && "$apxs" -c mod_bogtrap.c >build.log 2>&1) || { cat "$work/build.log" >&2; die "cannot build the Apache module"; }
  module="$LIB/mod_bogtrap.so"
  # A new file, not new contents: a running Apache has the old one open.
  install -m 0755 "$work/.libs/mod_bogtrap.so" "$module.new" && mv "$module.new" "$module"

  if [ "$panel" = directadmin ]; then
    conf=/etc/httpd/conf/extra/bogtrap.conf
    check='httpd -t' reload='systemctl reload httpd'
    includes=/etc/httpd/conf/extra/httpd-includes.conf
    touch "$conf" "$includes"
    grep -qF "$conf" "$includes" || echo "Include $conf" >> "$includes"
  elif [ -d /etc/apache2/conf-enabled ]; then
    a2enmod -q proxy proxy_http headers >/dev/null
    conf=/etc/apache2/conf-enabled/bogtrap.conf
    check='apache2ctl -t' reload='systemctl reload apache2'
  else
    conf=/etc/httpd/conf.d/bogtrap.conf
    check='httpd -t' reload='systemctl reload httpd'
  fi
  if command -v getenforce >/dev/null && [ "$(getenforce)" = Enforcing ]; then
    setsebool -P httpd_can_network_connect 1
  fi
elif [ "$web" = nginx ]; then
  if command -v apt-get >/dev/null; then packages curl gcc make libpcre2-dev zlib1g-dev
  else packages curl gcc make pcre2-devel zlib-devel; fi
  "$here/nginx/build.sh" "$work"
  module="$LIB/ngx_http_bogtrap_module.so"
  install -m 0755 "$work/ngx_http_bogtrap_module.so" "$module.new" && mv "$module.new" "$module"
  conf=/etc/nginx/conf.d/bogtrap.conf
  check='nginx -t' reload='systemctl reload nginx'
  if ! grep -rqsF "$module" /etc/nginx/nginx.conf /etc/nginx/modules-enabled; then
    if [ -d /etc/nginx/modules-enabled ]; then
      echo "load_module $module;" > /etc/nginx/modules-enabled/90-bogtrap.conf
    else
      sed -i "1i load_module $module;" /etc/nginx/nginx.conf
    fi
  fi
fi

if [ "$web" = openlitespeed ]; then
  root=/usr/local/lsws
  [ -x "$root/bin/openlitespeed" ] || die "no OpenLiteSpeed in $root"
  # Ready made, so a server with customers needs no compiler.
  source="$LIB/bogtrap-openlitespeed.so"
  install -m 0755 "$here/openlitespeed/bogtrap-$(uname -m).so" "$source.new" && mv "$source.new" "$source"
  module="$root/modules/bogtrap.so"
  conf=/etc/openlitespeed/conf.d/bogtrap.conf
  keep=/usr/local/directadmin/custombuild/custom/openlitespeed/conf.d/bogtrap.conf
  mkdir -p "$(dirname "$keep")"
  # Its own test fails on any warning, also about things that were there before.
  check="out=\$($root/bin/openlitespeed -t 2>&1); ! grep -i 'error.*bogtrap' <<<\"\$out\""
  reload="$root/bin/lswsctrl restart"
  for unit in openlitespeed lshttpd lsws; do
    if [ "$(systemctl show -p CanReload --value "$unit.service" 2>/dev/null)" = yes ]; then reload="systemctl reload $unit"; break; fi
  done
  for address in 127.0.0.1 $(hostname -I); do
    case "$address" in *:*) address="[$address]" ;; esac
    if curl -s -o /dev/null -m 5 "http://$address/"; then alive="http://$address/"; break; fi
  done
  [ -n "$alive" ] || die "the web server does not answer on port 80; repair that first"
  # An update by CustomBuild removes the module. Without it the websites work, but nobody is checked.
  cat > /etc/systemd/system/bogtrap-apply.timer <<UNIT
[Unit]
Description=Bogtrap: put the module back after an update of the web server

[Timer]
OnCalendar=hourly
RandomizedDelaySec=5min

[Install]
WantedBy=timers.target
UNIT
  systemctl daemon-reload
fi

if [ "$web" = nginx_list ]; then
  # DirectAdmin builds its nginx without --with-compat, and a module would keep nginx from starting
  # after an update. So no module: the decoys, and a list of blocked addresses in plain nginx.
  conf="$ETC/nginx-blocklist.conf"
  check='nginx -t' reload='systemctl reload nginx'
  (umask 077; touch "$conf" "$ETC/nginx-locations.conf")
  includes=/etc/nginx/nginx-includes.conf
  [ -f "$includes" ] || die "no $includes; is this nginx of DirectAdmin?"
  nginx -t 2>/dev/null || die "nginx -t already fails; repair that first"
  template=/usr/local/directadmin/data/templates/custom/cust_nginx.CUSTOM.4.post
  mkdir -p "$(dirname "$template")"
  line="include $ETC/nginx-locations.conf;"
  grep -qxF "include $conf;" "$includes" || echo "include $conf;" >> "$includes"
  if ! grep -qxF "$line" "$template" 2>/dev/null; then
    echo "$line" >> "$template"
    say "DirectAdmin writes the configuration of all websites again"
    if ! /usr/local/directadmin/directadmin build rewrite_confs >"$work/rewrite.log" 2>&1 || ! nginx -t 2>>"$work/rewrite.log"; then
      sed -i "\#^$line\$#d" "$template"; [ -s "$template" ] || rm -f "$template"
      sed -i "\#^include $conf;\$#d" "$includes"
      /usr/local/directadmin/directadmin build rewrite_confs >/dev/null 2>&1 || true
      tail -n 30 "$work/rewrite.log" >&2
      die "nginx does not accept the new configuration, put the old one back"
    fi
    for _ in $(seq 60); do
      grep -qsF "$line" /usr/local/directadmin/data/users/*/nginx.conf && break
      sleep 1
    done
    grep -qsF "$line" /usr/local/directadmin/data/users/*/nginx.conf || say "the websites do not have the decoys yet; run: da build rewrite_confs"
  fi
  cat > /etc/systemd/system/bogtrap-apply.timer <<UNIT
[Unit]
Description=Bogtrap: bring the list of blocked addresses to nginx

[Timer]
OnActiveSec=30
OnUnitActiveSec=30
AccuracySec=5

[Install]
WantedBy=timers.target
UNIT
  systemctl daemon-reload
fi

{
  printf 'KEEP=%q\nLIB_MODULE=%q\nALIVE=%q\n' "$keep" "$source" "$alive"
  printf 'WEB=%q\nCONF=%q\nMODULE=%q\nTEST=%q\nRELOAD=%q\nPANEL=%q\n' "$web" "$conf" "$module" "$check" "$reload" "$panel"
} > "$ETC/host.env"

for _ in $(seq 20); do [ -s "$DATA/secret" ] && break; sleep 0.5; done
systemctl is-active -q bogtrap-gate.service || die "the gate does not start: journalctl -u bogtrap-gate"
"$LIB/bogtrap-apply"
systemctl enable -q --now bogtrap-apply.path
case "$web" in openlitespeed|nginx_list) systemctl enable -q --now bogtrap-apply.timer ;; esac
if [ "$web" = nginx ]; then say "add this line to every server block: include $ETC/nginx-locations.conf;"; fi
say "ready"
