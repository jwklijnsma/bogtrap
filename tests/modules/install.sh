#!/bin/bash
# Installs the host package on this machine, with Apache and then with nginx, tries it and removes
# it. Changes the machine: only for a machine that is thrown away, as in CI.
#
#   sudo tests/modules/install.sh bogtrap-host-X.Y.Z.tar.gz
set -euo pipefail
[ "${CI:-}" = true ] || [ -n "${GITHUB_ACTIONS:-}" ] || [ "${BOGTRAP_THROWAWAY:-}" = yes ] || {
  echo "This changes the whole machine. Set BOGTRAP_THROWAWAY=yes if it may." >&2; exit 1; }
package="$(realpath "$1")"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
tar -xzf "$package" -C "$T" --strip-components=1
step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAILED: %s\n' "$*" >&2; journalctl -n 40 --no-pager -u bogtrap-gate -u bogtrap-apply -u apache2 -u nginx >&2 || true; exit 1; }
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
try nginx old-exports

printf '\nAll installation checks passed.\n'
