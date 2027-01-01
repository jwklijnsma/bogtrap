#!/bin/bash
# Installs the host package on this machine, with Apache, nginx, and OpenLiteSpeed as DirectAdmin
# sets it up, tries it and removes it. Changes the machine: only for a machine that is thrown away, as in CI.
#
#   sudo tests/modules/install.sh bogtrap-host-X.Y.Z.tar.gz
set -euo pipefail
[ "${BOGTRAP_THROWAWAY:-}" = yes ] || {
  echo "This changes the whole machine. Set BOGTRAP_THROWAWAY=yes if it may." >&2; exit 1; }
package="$(realpath "$1")"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
tar -xzf "$package" -C "$T" --strip-components=1
step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAILED: %s\n' "$*" >&2; journalctl -n 40 --no-pager -u bogtrap-gate -u bogtrap-apply -u apache2 -u nginx -u openlitespeed >&2; tail -n 30 /usr/local/lsws/logs/error.log >&2 || true; exit 1; }
# Every client has an address of its own: this machine has all of 127.0.0.0/8.
code() { curl -s -o /dev/null -w '%{http_code}' --interface "127.0.0.$1" "${@:2}"; }

try() {
  step "$1: installed"
  [ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "the site is down"
  [ "$(code 10 -A artex/1 http://127.0.0.1/)" = 403 ] || fail "ARTEX is let in"
  [ "$(code 10 http://127.0.0.1/)" = 403 ] || fail "it is not blocked"
  curl -s --interface 127.0.0.11 http://127.0.0.1/.env | grep -q INTERNAL_API_KEY=sk_int_ || fail "no decoy .env"

  step "$1: a new path in the settings reaches the web server by itself"
  token="$(cat /etc/bogtrap/panel.token)"
  [ "$(curl -s -o /dev/null -w '%{http_code}' -X PUT -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
    -d "{\"prefix\": \"$2\"}" http://127.0.0.1:7001/admin/v1/policy)" = 200 ] || fail "cannot save"
  for _ in $(seq 30); do
    curl -s --interface 127.0.0.12 "http://127.0.0.1/$2/" | grep -q "current copy: /$2/a/" && break
    sleep 1
  done
  curl -s --interface 127.0.0.12 "http://127.0.0.1/$2/" | grep -q "current copy: /$2/a/" || fail "the new path does not work"

  step "$1: secrets are not readable for customers"
  for f in gate.env panel.token host.env; do
    if [ "$f" != host.env ] && sudo -u nobody cat "/etc/bogtrap/$f" >/dev/null 2>&1; then fail "$f is readable"; fi
  done
  key="$(sed -n 's/^BT_PROXY_KEY=//p' /etc/bogtrap/gate.env)"
  if sudo -u nobody grep -rqs "$key" /etc/apache2 /etc/nginx /etc/bogtrap; then fail "the key is readable"; fi

  step "$1: installing again keeps the keys and the blocks"
  before="$(sha256sum /etc/bogtrap/gate.env)"
  sleep 6
  "$T/setup.sh" --web "$1"
  [ "$(sha256sum /etc/bogtrap/gate.env)" = "$before" ] || fail "new keys"
  [ "$(code 10 http://127.0.0.1/)" = 403 ] || fail "the blocks are gone"

  step "$1: the site stays up without the gate, and after removing everything"
  systemctl stop bogtrap-gate
  [ "$(code 10 http://127.0.0.1/)" = 200 ] || fail "down without the gate"
  /usr/local/lib/bogtrap/remove.sh --purge
  sleep 1
  [ "$(code 10 http://127.0.0.1/)" = 200 ] || fail "down after removing"
}

systemctl start apache2
"$T/setup.sh" --web apache
try apache finance-export
systemctl disable -q --now apache2

DEBIAN_FRONTEND=noninteractive apt-get install -y -q nginx >/dev/null
systemctl start nginx
"$T/setup.sh" --web nginx
sed -i '0,/server_name/s##include /etc/bogtrap/nginx-locations.conf;\n\tserver_name#' /etc/nginx/sites-enabled/default
nginx -t && systemctl reload nginx
sleep 1 # the old workers can take one more visitor
try nginx old-exports

systemctl disable -q --now nginx

# ---- nginx alone, in the places where DirectAdmin has it ----
step "nginx of DirectAdmin: installed, and only watches"
DA=/usr/local/directadmin
mkdir -p "$DA/custombuild" "$DA/data/templates" "$DA/data/users/admin" /srv/customer /etc/nginx
echo webserver=nginx > "$DA/custombuild/options.conf"
echo '<h1>customer</h1>' > /srv/customer/index.html; echo REAL=1 > /srv/customer/.env
getent group admin >/dev/null || groupadd admin
cp -a /etc/nginx "$T/nginx.before"
: > /etc/nginx/nginx-includes.conf
cat > /etc/nginx/nginx.conf <<'CONF'
worker_processes 2;
pid /run/nginx.pid;
events { worker_connections 1024; }
http {
  include /etc/nginx/mime.types;
  include /etc/nginx/nginx-includes.conf;
  access_log off;
  include /usr/local/directadmin/data/users/admin/nginx.conf;
}
CONF
# "directadmin build rewrite_confs": the template of a website, with the hook for every website.
cat > "$DA/directadmin" <<'SCRIPT'
#!/bin/bash
[ "$*" = "build rewrite_confs" ] || exit 2
{
  echo 'server { listen 80; server_name customer.example.net; root /srv/customer; index index.html;'
  echo 'location ~ /(\.htaccess|\.env|\.git) { deny all; }'
  cat /usr/local/directadmin/data/templates/custom/cust_nginx.CUSTOM.4.post 2>/dev/null
  echo '}'
} > /usr/local/directadmin/data/users/admin/nginx.conf
systemctl reload nginx
SCRIPT
chmod 755 "$DA/directadmin"; touch "$DA/data/users/admin/nginx.conf"; systemctl start nginx; "$DA/directadmin" build rewrite_confs; sleep 1
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "this test server does not work"
"$T/setup.sh" --panel directadmin
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "the site is down"
curl -s --interface 127.0.0.11 http://127.0.0.1/.env | grep -q INTERNAL_API_KEY=sk_int_ || fail "no decoy .env"
curl -s --interface 127.0.0.11 http://127.0.0.1/ops-archive/ | grep -q 'current copy' || fail "no decoys"
curl -si --interface 127.0.0.9 http://127.0.0.1/ | grep -qi '^link: </ops-archive/>; rel="archives"' || fail "no Link header"
token="$(cat /etc/bogtrap/panel.token)"
curl -s -H "Authorization: Bearer $token" http://127.0.0.1:7001/admin/v1/visitors | grep -q '127.0.0.11' || fail "it does not see who opens a decoy"
blocked() { for _ in $(seq 60); do [ "$(code 20 http://127.0.0.1/)" = "$1" ] && return; sleep 1; done; return 1; }
block() { curl -fsS -o /dev/null -X POST -H "Authorization: Bearer $token" -H 'Content-Type: application/json' -d '{"address": "127.0.0.20", "hours": 1, "note": "test"}' http://127.0.0.1:7001/admin/v1/blocks; }
if block; then sleep 40; fi
[ "$(code 20 http://127.0.0.1/)" = 200 ] || fail "it blocks without being asked"

step "nginx of DirectAdmin: blocking and another path, from the panel"
curl -fsS -o /dev/null -X PUT -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
  -d '{"prefix": "finance-export", "block": true}' http://127.0.0.1:7001/admin/v1/policy
block
blocked 403 || fail "not blocked"
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "a visitor is refused"
curl -s --interface 127.0.0.12 http://127.0.0.1/finance-export/ | grep -q 'current copy' || fail "the new path does not work"
id="$(curl -fsS -H "Authorization: Bearer $token" http://127.0.0.1:7001/admin/v1/visitors | jq -r 'first(.. | objects | select(.address? == "127.0.0.20")) | .id')"
curl -fsS -o /dev/null -X DELETE -H "Authorization: Bearer $token" "http://127.0.0.1:7001/admin/v1/visitors/$id"
blocked 200 || fail "forgiven, but still blocked"
key="$(sed -n 's/^BT_PROXY_KEY=//p' /etc/bogtrap/gate.env)"
if sudo -u nobody grep -rqs "$key" /etc/nginx /etc/bogtrap "$DA"; then fail "the key is readable"; fi

step "nginx of DirectAdmin: installing again, a configuration that does not work, and removing"
"$T/setup.sh" --panel directadmin
[ "$(grep -c bogtrap /etc/nginx/nginx-includes.conf)" = 1 ] || fail "the line is there twice"
[ "$(grep -c bogtrap "$DA/data/templates/custom/cust_nginx.CUSTOM.4.post")" = 1 ] || fail "the hook is there twice"
systemctl stop bogtrap-gate
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "down without the gate"
systemctl restart nginx
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "nginx does not start without the gate"
/usr/local/lib/bogtrap/remove.sh --purge
sleep 1
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "down after removing"
if grep -rs bogtrap /etc/nginx/nginx-includes.conf "$DA/data"; then fail "something was left behind"; fi
# A website that already has such a location: refuse, and leave everything as it was.
sed -i "s#echo '}'#echo 'location ^~ /.env { deny all; }' '}'#" "$DA/directadmin"; "$DA/directadmin" build rewrite_confs
if "$T/setup.sh" --panel directadmin; then fail "installed with a configuration that does not work"; fi
nginx -t 2>/dev/null || fail "left nginx with a broken configuration"
systemctl restart nginx
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "down after a refused installation"
/usr/local/lib/bogtrap/remove.sh --purge
systemctl stop nginx; rm -rf /etc/nginx "$DA"; mv "$T/nginx.before" /etc/nginx; rm -f /srv/customer/.env

# ---- OpenLiteSpeed, in the places where CustomBuild of DirectAdmin has it ----
version="${OLS_VERSION:-1.9.1}" R=/usr/local/lsws custom=/usr/local/directadmin/custombuild
mkdir -p "$T/ols" "$R"/{bin,modules,logs,tmp,admin/conf,admin/tmp,share/autoindex} /etc/openlitespeed/conf.d "$custom" /srv/customer
curl -fsSL --retry 3 "https://github.com/litespeedtech/openlitespeed/releases/download/v$version/openlitespeed-$version-x86_64-linux.tgz" | tar -xz -C "$T/ols" --strip-components=1
cp "$T/ols/bin/"* "$R/bin/"; ln -sf openlitespeed "$R/bin/lshttpd"; ln -sf openlitespeed "$R/bin/litespeed"; mkdir -p /tmp/lshttpd
cp "$T/ols/conf/mime.properties" /etc/openlitespeed/
cp -r "$T/ols/admin/misc" "$R/admin/"
ln -sfn /etc/openlitespeed "$R/conf"
echo webserver=openlitespeed > "$custom/options.conf"
id lsadm >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin lsadm
getent group admin >/dev/null || groupadd admin
echo '<h1>customer</h1>' > /srv/customer/index.html
cat > /etc/openlitespeed/httpd_config.conf <<CONF
serverName test
user nobody
group nogroup
mime conf/mime.properties
indexFiles index.html
disableWebAdmin 1
errorlog logs/error.log {
  logLevel NOTICE
}
accessLog logs/access.log {
}
fileAccessControl {
  followSymbolLink 1
  requiredPermissionMask 000
  restrictedPermissionMask 000
}
perClientConnLimit {
  staticReqPerSec 0
  dynReqPerSec 0
  softLimit 10000
  hardLimit 10000
}
accessControl {
  allow ALL
}
virtualHost customer {
  vhRoot /srv/customer
  configFile /etc/openlitespeed/customer.conf
}
listener plain {
  address *:80
  secure 0
  map customer *
}
include /etc/openlitespeed/conf.d/*.conf
CONF
# shellcheck disable=SC2016 # a variable of OpenLiteSpeed
printf 'docRoot $VH_ROOT/\n' > /etc/openlitespeed/customer.conf
cat > /etc/systemd/system/openlitespeed.service <<UNIT
[Service]
Type=forking
PIDFile=/var/run/openlitespeed.pid
ExecStart=$R/bin/lswsctrl start
ExecReload=$R/bin/lswsctrl restart
ExecStop=$R/bin/lswsctrl delay-stop
KillMode=none
PrivateTmp=false
Restart=on-failure
RestartSec=5
UNIT
echo PIDFILE=/var/run/openlitespeed.pid > "$R/bin/lsws_env"
systemctl daemon-reload
systemctl start openlitespeed || fail "OpenLiteSpeed does not start"
sleep 3
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "this test server does not work"

step "openlitespeed: installed, and only watches"
"$T/setup.sh" --panel directadmin
settled() { for _ in $(seq 30); do [ "$(code "$1" "${@:3}" http://127.0.0.1/)" = "$2" ] && return; sleep 1; done; return 1; }
settled 9 200 || fail "the site is down"
curl -s --interface 127.0.0.11 http://127.0.0.1/.env | grep -q INTERNAL_API_KEY=sk_int_ || fail "no decoy .env"
[ "$(code 10 -A artex/1 http://127.0.0.1/)" = 200 ] || fail "it blocks without being asked"
token="$(cat /etc/bogtrap/panel.token)"
curl -s -H "Authorization: Bearer $token" http://127.0.0.1:7001/admin/v1/visitors | grep -q '127.0.0.10' || fail "it does not see ARTEX"

step "openlitespeed: blocking and another path, from the panel"
curl -fsS -o /dev/null -X PUT -H "Authorization: Bearer $token" -H 'Content-Type: application/json' \
  -d '{"prefix": "finance-export", "block": true}' http://127.0.0.1:7001/admin/v1/policy
settled 10 403 -A artex/1 || fail "ARTEX is let in"
for _ in $(seq 30); do curl -s --interface 127.0.0.12 http://127.0.0.1/finance-export/ | grep -q 'current copy' && break; sleep 1; done
curl -s --interface 127.0.0.12 http://127.0.0.1/finance-export/ | grep -q 'current copy' || fail "the new path does not work"
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "a visitor is refused"
key="$(sed -n 's/^BT_PROXY_KEY=//p' /etc/bogtrap/gate.env)"
if sudo -u nobody grep -rqs "$key" /etc/openlitespeed /etc/bogtrap "$custom"; then fail "the key is readable"; fi

# A repair that is asked for while another one runs does not run again.
quiet() { for _ in $(seq 60); do [ "$(systemctl show -p ActiveState --value bogtrap-apply)" = inactive ] && return; sleep 1; done; fail "bogtrap-apply does not finish"; }
quiet

step "openlitespeed: CustomBuild removed the module; it comes back"
rm "$R/modules/bogtrap.so"; systemctl reload openlitespeed || true
settled 10 200 -A artex/1 || fail "down without the module"
systemctl start bogtrap-apply
settled 10 403 -A artex/1 || fail "the module did not come back"

step "openlitespeed: a module that does not load is refused, the site stays up"
cp /usr/local/lib/bogtrap/bogtrap-openlitespeed.so "$T/good.so"
echo broken > /usr/local/lib/bogtrap/bogtrap-openlitespeed.so
if /usr/local/lib/bogtrap/bogtrap-apply; then fail "a broken module was accepted"; fi
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "down with a broken module"
cmp -s "$T/good.so" "$R/modules/bogtrap.so" || fail "the working module was not put back"
"$T/setup.sh" --panel directadmin; quiet
settled 10 403 -A artex/1 || fail "not repaired by installing again"

step "openlitespeed: without the gate, and removed"
systemctl stop bogtrap-gate
[ "$(code 9 http://127.0.0.1/)" = 200 ] || fail "down without the gate"
/usr/local/lib/bogtrap/remove.sh --purge
settled 10 200 -A artex/1 || fail "down after removing"
if find /etc/openlitespeed "$custom" "$R/modules" -name '*bogtrap*' | grep .; then fail "something was left behind"; fi
if grep -E 'received signal=(4|6|7|8|11)' "$R/logs/error.log"; then fail "a crash"; fi

printf '\nAll installation checks passed.\n'
