#!/bin/bash
# Real web servers with the Apache and nginx modules, a gate, and the stand-in for an attack agent.
# Needs apache2-dev, libpcre2-dev and zlib1g-dev; nginx is built here. No root needed, nothing outside a temp folder.
#
#   cargo build -p bogtrap-gate && tests/modules/run.sh [apache|nginx]...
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
  printf 'WEB=%s\nCONF=%s\nMODULE=%s\nTEST=true\nRELOAD=true\n' "$1" "$T/bogtrap.conf" "$2" > "$T/etc/host.env"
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

mkdir -p "$T/www"
echo '<h1>shop</h1>' > "$T/www/index.html"; echo 'body {}' > "$T/www/a.css"
sed 's/"X-Forwarded-For": address/"X-Test-Address": address/' tests/e2e/agent.py > "$T/agent.py"
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
SITE=http://127.0.0.1:18080

test_server() {
  local web=$1 n=10
  rm -rf "$T/gate"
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
  curl -s -o /dev/null -H 'X-Forwarded-For: 198.51.100.1' -H 'X-Test-Address: 203.0.113.50' -A artex/1 "$SITE/"
  curl -s -o /dev/null -H 'X-Forwarded-For: 198.51.100.2' -H 'X-Bogtrap-Key: x' -A artex/1 http://127.0.0.1:17001/check
  curl -s -o /dev/null -H 'X-Forwarded-For: 198.51.100.3' -A artex/1 http://127.0.0.1:17000/ops-archive/
  list="$(curl -fsS -u "x:$TOKEN" http://127.0.0.1:17001/blocklist.txt)"
  grep -q '^203.0.113.50$' <<<"$list" || fail "the real address is not blocked"
  if grep -q '^198' <<<"$list"; then fail "somebody else was blocked: $list"; fi

  if [ "$web" = apache ]; then
    step "$web: the decoys win from a site that proxies everything"
    [ "$(code -H 'Host: app.example.net' "$SITE/.env")" = 200 ] || fail "no decoy on a proxied site"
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
  for _ in 1 2 3; do [ "$(code -m 3 "$SITE/")" = 200 ] || fail "down when the gate hangs"; done
  kill -CONT "$gate_pid"; kill "$gate_pid"; wait "$gate_pid" 2>/dev/null || true
  [ "$(code -m 3 "$SITE/")" = 200 ] || fail "down without the gate"
  grep -q 'let in' "$T/$web.log" || fail "nothing in the log"
  if grep -E 'Segmentation|exited on signal|exit signal' "$T/$web.log"; then fail "a crash"; fi
  stop
}

[ $# -gt 0 ] || set -- apache nginx
for web in "$@"; do test_server "$web"; done
cd "$root"
printf '\nAll module checks passed.\n'
