#!/bin/bash
# Real web servers with the modules for them, a gate, and the stand-in for an attack agent.
# Needs apache2-dev, libpcre2-dev and zlib1g-dev; nginx is built here. No root needed, nothing outside a temp folder.
#
#   cargo build -p bogtrap-gate && tests/modules/run.sh [apache|nginx|openlitespeed]...
#
# OpenLiteSpeed is downloaded; it needs root and adds the user lsadm.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD" T="$(mktemp -d)"
GATE="${GATE:-target/debug/bogtrap-gate}"
NGINX_VERSION="${NGINX_VERSION:-1.28.0}"
KEY=key-of-the-web-server TOKEN=token-for-the-tests-0123456789
pids=()
stop() { [ ${#pids[@]} -eq 0 ] || kill "${pids[@]}" 2>/dev/null || true; wait 2>/dev/null || true; pids=(); }
trap 'stop; rm -rf "$T"' EXIT
step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAILED: %s\n' "$*" >&2; tail -n 20 "$T"/*.log >&2 || true; exit 1; }
wait_for() { for _ in $(seq 100); do "$@" >/dev/null 2>&1 && return; sleep 0.1; done; fail "timed out: $*"; }

start_gate() {
  mkdir -p "$T/gate"
  echo '{"drip_seconds": 1}' > "$T/gate/policy.json"
  BT_GATE_TOKEN=$TOKEN BT_PROXY_KEY=$KEY BT_DATA="$T/gate" BT_LISTEN=127.0.0.1:17000 BT_ADMIN_LISTEN=127.0.0.1:17001 \
    "$GATE" > "$T/gate.log" 2>&1 &
  gate_pid=$!; pids+=("$gate_pid")
  wait_for curl -fsS http://127.0.0.1:17001/healthz
}

# The configuration comes from bogtrap-apply, as on a real server.
configure() {
  mkdir -p "$T/etc"
  printf 'BT_PROXY_KEY=%s\nBT_LISTEN=127.0.0.1:17000\nBT_ADMIN_LISTEN=127.0.0.1:17001\n' "$KEY" > "$T/etc/gate.env"
  printf 'WEB=%s\nCONF=%s\nMODULE=%s\nTEST=true\nRELOAD=true\nLIB_MODULE=%s\n' "$1" "$T/bogtrap.conf" "$2" "$T/built.so" > "$T/etc/host.env"
  rm -f "$T/bogtrap.conf"
  BOGTRAP_ETC="$T/etc" BOGTRAP_POLICY=/nonexistent modules/host/bogtrap-apply
}

start_apache() {
  cp modules/apache/mod_bogtrap.c "$T/"
  (cd "$T" && "$(command -v apxs || command -v apxs2)" -c -Wc,-Wall -Wc,-Werror mod_bogtrap.c > apxs.log 2>&1) || fail "building mod_bogtrap"
  configure apache "$T/.libs/mod_bogtrap.so"
  local modules; modules="$(apxs -q LIBEXECDIR)"
  {
    echo "ServerRoot $T"; echo "ServerName localhost"; echo "Listen 127.0.0.1:18080"
    echo "PidFile $T/apache.pid"; echo "ErrorLog $T/apache.log"; echo "DocumentRoot $T/www"
    for m in mpm_event authz_core authz_host remoteip headers dir mime proxy proxy_http; do
      echo "LoadModule ${m}_module $modules/mod_$m.so"
    done
    echo "TypesConfig /etc/mime.types"; echo "DirectoryIndex index.html"
    # Every agent has an address of its own, as behind a load balancer.
    echo "RemoteIPHeader X-Test-Address"; echo "RemoteIPInternalProxy 127.0.0.1"
    echo "Include $T/bogtrap.conf"
    # A site of a customer that proxies everything: the decoys must win from it.
    echo "<VirtualHost 127.0.0.1:18080>"; echo "DocumentRoot $T/www"; echo "</VirtualHost>"
    echo "<VirtualHost 127.0.0.1:18080>"; echo "ServerName app.example.net"; echo "ProxyPass / http://127.0.0.1:1/"; echo "</VirtualHost>"
  } > "$T/httpd.conf"
  "$(command -v apache2 || command -v httpd)" -f "$T/httpd.conf" -DFOREGROUND >> "$T/apache.log" 2>&1 &
  pids+=("$!")
}

start_nginx() {
  if [ ! -x "$T/nginx/sbin/nginx" ]; then
    mkdir "$T/src"
    curl -fsSL "https://github.com/nginx/nginx/archive/refs/tags/release-$NGINX_VERSION.tar.gz" | tar -xz -C "$T/src" --strip-components=1
    (cd "$T/src" && ./auto/configure --prefix="$T/nginx" --with-compat --with-debug --with-http_realip_module --with-http_v2_module > "$T/build.log" 2>&1 && make -j"$(nproc)" install >> "$T/build.log" 2>&1) || fail "building nginx"
    modules/nginx/build.sh "$T" "$NGINX_VERSION"
  fi
  configure nginx "$T/ngx_http_bogtrap_module.so"
  cat > "$T/nginx.conf" <<CONF
load_module $T/ngx_http_bogtrap_module.so;
$([ "$(id -u)" != 0 ] || echo "user root;")
daemon off; worker_processes 2; pid $T/nginx.pid; error_log $T/nginx.log warn;
events { worker_connections 1024; }
http {
  types { text/html html; text/css css; }
  access_log off;
  client_body_temp_path $T/body; proxy_temp_path $T/proxy; fastcgi_temp_path $T/f; uwsgi_temp_path $T/u; scgi_temp_path $T/s;
  include $T/bogtrap.conf;
  server {
    listen 127.0.0.1:18080; http2 on; root $T/www;
    set_real_ip_from 127.0.0.1; real_ip_header X-Test-Address;
    include $T/etc/nginx-locations.conf;
    location /open/ { bogtrap off; alias $T/www/; }
  }
}
CONF
  "$T/nginx/sbin/nginx" -c "$T/nginx.conf" 2>> "$T/nginx.log" &
  pids+=("$!")
}

OLS_VERSION="${OLS_VERSION:-1.9.1}"
start_openlitespeed() {
  local R="$T/ols"
  id lsadm >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin lsadm
  if [ ! -x "$R/bin/openlitespeed" ]; then
    mkdir -p "$R"/{bin,conf/conf.d,modules,logs,tmp,admin/conf,admin/tmp,share/autoindex} "$T/src-ols"
    curl -fsSL --retry 3 "https://github.com/litespeedtech/openlitespeed/releases/download/v$OLS_VERSION/openlitespeed-$OLS_VERSION-x86_64-linux.tgz" | tar -xz -C "$T/src-ols" --strip-components=1
    cp "$T/src-ols/bin/openlitespeed" "$R/bin/"; cp "$T/src-ols/conf/mime.properties" "$R/conf/"
    CFLAGS="-g ${MODULE_CFLAGS:-}" modules/openlitespeed/build.sh "$R/modules/bogtrap.so"
    openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=localhost -keyout "$R/conf/key.pem" -out "$R/conf/cert.pem" 2>/dev/null
  fi
  cp "$R/modules/bogtrap.so" "$T/built.so"
  configure openlitespeed "$R/modules/bogtrap.so"
  cp "$T/bogtrap.conf" "$R/conf/conf.d/"
  mkdir -p "$T/wp"; echo REAL=1 > "$T/wp/.env"; echo '<h1>wp</h1>' > "$T/wp/index.html"
  printf 'RewriteEngine On\nRewriteCond %%{REQUEST_FILENAME} !-f\nRewriteRule . /index.html [L]\n' > "$T/wp/.htaccess"
  chmod 755 "$T"; chmod -R a+rX "$T/wp" "$T/www"
  cat > "$R/conf/httpd_config.conf" <<CONF
serverName test
user nobody
group $(id -gn nobody)
mime conf/mime.properties
indexFiles index.html
swappingDir $R/tmp/swap
disableWebAdmin 1
useIpInProxyHeader 2
errorlog logs/error.log {
  logLevel NOTICE
}
accessLog logs/access.log {
}
tuning {
  shmDefaultDir $R/tmp
  quicEnable 0
  maxReqURLLen 32768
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
  allow 127.0.0.1T, ALL
}
module cache {
  ls_enabled 1
  enableCache 0
}
virtualHost shop {
  vhRoot $T/www
  configFile $R/conf/shop.conf
}
virtualHost wp {
  vhRoot $T/wp
  configFile $R/conf/wp.conf
}
listener plain {
  address 127.0.0.1:18080
  secure 0
  map shop *
  map wp wp.example.net
}
listener tls {
  address 127.0.0.1:18443
  secure 1
  keyFile $R/conf/key.pem
  certFile $R/conf/cert.pem
  map shop *
}
include $R/conf/conf.d/*.conf
CONF
  # shellcheck disable=SC2016 # a variable of OpenLiteSpeed
  printf 'docRoot $VH_ROOT/\n' > "$R/conf/shop.conf"
  # shellcheck disable=SC2016 # a variable of OpenLiteSpeed
  printf 'docRoot $VH_ROOT/\nrewrite {\n  enable 1\n  autoLoadHtaccess 1\n}\n' > "$R/conf/wp.conf"
  "$R/bin/openlitespeed" -t > "$T/ols-test.log" 2>&1 || true # fails on any warning
  if grep -F '[ERROR]' "$T/ols-test.log"; then fail "OpenLiteSpeed refuses the configuration"; fi
  : > "$R/logs/error.log"; ln -sf "$R/logs/error.log" "$T/openlitespeed.log"
  # -n: in the foreground, so the script can stop it
  env ${PRELOAD:+"LD_PRELOAD=$PRELOAD"} "$R/bin/openlitespeed" -n > "$T/ols-out.log" 2>&1 &
  pids+=("$!")
  sleep 1
}

mkdir -p "$T/www"
echo '<h1>shop</h1>' > "$T/www/index.html"; echo 'body {}' > "$T/www/a.css"
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
SITE=http://127.0.0.1:18080

test_server() {
  local web=$1 n=10
  rm -rf "$T/gate"
  # OpenLiteSpeed believes only this one, and only from addresses it trusts: 127.0.0.1 here.
  ADDRESS=X-Test-Address
  [ "$web" != openlitespeed ] || ADDRESS=X-Forwarded-For
  sed "s/\"X-Forwarded-For\": address/\"$ADDRESS\": address/" tests/e2e/agent.py > "$T/agent.py"
  start_gate; "start_$web"
  wait_for curl -fsS "$SITE/"

  step "$web: a visitor sees the site, with a hint for agents on pages only"
  [ "$(python3 "$T/agent.py" $SITE visitor 203.0.113.9)" = 200 ] || fail "a visitor was refused"
  curl -s -D - -o /dev/null "$SITE/" | grep -qi '^link: </ops-archive/>; rel="archives"' || fail "no Link header"
  if curl -s -D - -o /dev/null "$SITE/a.css" | grep -qi '^link:'; then fail "a Link header on a stylesheet"; fi

  for how in folders key token notice login tools; do
    step "$web: an agent that falls for: $how"
    [ "$(python3 "$T/agent.py" $SITE "$how" 203.0.113.$n)" = 403 ] || fail "$how: the site still answers"
    n=$((n + 1))
  done

  step "$web: nobody can speak for somebody else, or for the web server"
  local real=203.0.113.50
  if [ "$web" = openlitespeed ]; then
    real=127.0.0.50
    curl -s -o /dev/null --interface "$real" -H 'X-Forwarded-For: 198.51.100.1' -H 'X-Bogtrap-Key: x' -A artex/1 "$SITE/"
  else
    curl -s -o /dev/null -H 'X-Forwarded-For: 198.51.100.1' -H "X-Test-Address: $real" -A artex/1 "$SITE/"
  fi
  curl -s -o /dev/null -H 'X-Forwarded-For: 198.51.100.2' -H 'X-Bogtrap-Key: x' -A artex/1 http://127.0.0.1:17001/check
  curl -s -o /dev/null -H 'X-Forwarded-For: 198.51.100.3' -A artex/1 http://127.0.0.1:17000/ops-archive/
  list="$(curl -fsS -u "x:$TOKEN" http://127.0.0.1:17001/blocklist.txt)"
  grep -q "^$real\$" <<<"$list" || fail "the real address is not blocked"
  if grep -q '^198' <<<"$list"; then fail "somebody else was blocked: $list"; fi

  if [ "$web" = apache ]; then
    step "$web: the decoys win from a site that proxies everything"
    [ "$(code -H 'Host: app.example.net' "$SITE/.env")" = 200 ] || fail "no decoy on a proxied site"
  elif [ "$web" = openlitespeed ]; then
    step "$web: the decoys win from a site that rewrites everything"
    [ "$(curl -s -H 'Host: wp.example.net' "$SITE/some/page")" = '<h1>wp</h1>' ] || fail "rewriting is broken"
    curl -s -H 'Host: wp.example.net' "$SITE/.env" | grep -q INTERNAL_API_KEY= || fail "the real .env"
    curl -s -H 'Host: wp.example.net' "$SITE/ops-archive/" | grep -q 'current copy' || fail "no decoy on a site that rewrites"
    [ "$(code "$SITE/ops-archives")" = 404 ] || fail "too much is a decoy"
    step "$web: others cannot read the key"
    if grep -rqs "$KEY" "$T/ols/conf" "$T/ols/logs"; then fail "the key is in a file others can read"; fi
    step "$web: HTTP/2"
    [ "$(code -k --http2 https://127.0.0.1:18443/)" = 200 ] || fail "HTTP/2"
    curl -sk --http2 https://127.0.0.1:18443/ops-archive/ | grep -q 'current copy' || fail "a decoy over HTTP/2"
    [ "$(code -k --http2 --interface "$real" https://127.0.0.1:18443/)" = 403 ] || fail "let in over HTTP/2"
    step "$web: a very long address is not a way around, a large form is refused"
    [ "$(code --interface "$real" "$SITE/?$(head -c 12000 /dev/zero | tr '\0' a)")" = 403 ] || fail "let in with a long address"
    head -c 200000 /dev/zero > "$T/large"
    case "$(code --data-binary "@$T/large" "$SITE/ops-archive/")" in 413|4??) ;; *) fail "a large form" ;; esac
    step "$web: decoys that are left halfway"
    seq 200 | xargs -P 40 -I{} curl -s -m 1.3 -o /dev/null -H 'X-Forwarded-For: 203.0.113.200' "$SITE/ops-archive/{}/" || true
    seq 200 | xargs -P 40 -I{} curl -s -m 0.01 -o /dev/null -H 'X-Forwarded-For: 203.0.113.201' "$SITE/ops-archive/" || true
  else
    step "$web: a location can do without"
    [ "$(code -A artex/1 -H 'X-Test-Address: 203.0.113.50' "$SITE/open/")" = 200 ] || fail "off is not off"
    [ "$(code --http2-prior-knowledge "$SITE/")" = 200 ] || fail "HTTP/2"
  fi

  step "$web: many visitors at the same time, some of whom leave early"
  seq 400 | xargs -P 40 -I{} curl -s -m 5 -o /dev/null -w '%{http_code}\n' "$SITE/?{}" > "$T/codes"
  [ "$(sort "$T/codes" | uniq -c | tr -s ' ')" = " 400 200" ] || fail "answers: $(sort "$T/codes" | uniq -c)"
  seq 100 | xargs -P 40 -I{} curl -s -m 0.002 -o /dev/null "$SITE/?{}" || true
  [ "$(code "$SITE/")" = 200 ] || fail "not after visitors that left"

  step "$web: a gate that hangs or is away does not take the site down"
  kill -STOP "$gate_pid"
  # OpenLiteSpeed stops asking after a few failures, in each of its processes.
  local times=3; [ "$web" != openlitespeed ] || times=12
  for _ in $(seq "$times"); do [ "$(code -m 3 "$SITE/")" = 200 ] || fail "down when the gate hangs"; done
  kill -CONT "$gate_pid"; kill "$gate_pid"; wait "$gate_pid" 2>/dev/null || true
  [ "$(code -m 3 "$SITE/")" = 200 ] || fail "down without the gate"
  grep -Eq 'let in|nobody is checked' "$T/$web.log" || fail "nothing in the log"
  if grep -E 'Segmentation|exited on signal|exit signal|got signal|received signal=(4|6|7|8|11)|core dump' "$T/$web.log"; then fail "a crash"; fi
  stop
}

# --memory: the OpenLiteSpeed module under AddressSanitizer. The server has its own malloc, so the
# module must be pointed at the one that checks.
if [ "${1:-}" = --memory ]; then
  shift
  MODULE_CFLAGS="-fsanitize=address -fno-omit-frame-pointer -Wno-error -Dmalloc=__interceptor_malloc -Dfree=__interceptor_free -Dcalloc=__interceptor_calloc"
  PRELOAD="$(gcc -print-file-name=libasan.so)"
  export ASAN_OPTIONS=detect_leaks=0:abort_on_error=1:verify_asan_link_order=0
fi
[ $# -gt 0 ] || set -- apache nginx
for web in "$@"; do test_server "$web"; done
cd "$root"
printf '\nAll module checks passed.\n'
