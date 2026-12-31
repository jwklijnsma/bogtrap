#!/bin/bash
# The pages of the DirectAdmin plugin and the Plesk extension against a real gate. The panels
# themselves are not here: DirectAdmin is imitated with its environment variables, Plesk with a few
# small classes (plesk_stubs.php).
#
#   cargo build -p bogtrap-gate && tests/modules/panels.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
T="$(mktemp -d)"
GATE="${GATE:-target/debug/bogtrap-gate}"
pid=''
TOKEN=token-for-the-tests-0123456789
trap 'kill "$pid" 2>/dev/null; wait 2>/dev/null; rm -rf "$T"' EXIT
step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAILED: %s\n' "$*" >&2; exit 1; }

step "Every PHP file is valid"
{ find modules -name '*.php' -o -name '*.phtml'; echo modules/directadmin/admin/index.html; } | while read -r f; do php -n -l "$f" >/dev/null || fail "$f"; done

echo "$TOKEN" > "$T/token"
BT_GATE_TOKEN=$TOKEN BT_DATA="$T/gate" BT_LISTEN=127.0.0.1:17000 BT_ADMIN_LISTEN=127.0.0.1:17001 "$GATE" > "$T/gate.log" 2>&1 &
pid=$!
for _ in $(seq 50); do curl -fsS http://127.0.0.1:17001/healthz >/dev/null 2>&1 && break; sleep 0.1; done
attack() { curl -s -o /dev/null -H "X-Forwarded-For: $1" -H 'X-Forwarded-Host: "><img src=x>' -A 'artex/1' http://127.0.0.1:17001/check; }
state() { curl -s -o /dev/null -w '%{http_code}' -H "X-Forwarded-For: $1" http://127.0.0.1:17001/check; }

# directadmin [POST DATA]
directadmin() {
  env -i PATH="$PATH" BOGTRAP_LIB=modules/shared BOGTRAP_URL=http://127.0.0.1:17001 BOGTRAP_TOKEN_FILE="${token:-$T/token}" \
    USERNAME=admin SESSION_ID=abc REQUEST_METHOD="$([ $# = 0 ] && echo GET || echo POST)" POST="${1:-}" \
    php -n modules/directadmin/admin/index.html
}
# says TEXT [POST DATA]: whether the page has this text
says() { local text=$1 page; shift; page="$(directadmin "$@")"; [[ "$page" == *"$text"* ]]; }

step "DirectAdmin: shows who was caught, and what they sent is only text"
attack 203.0.113.7
page="$(directadmin)"
grep -q '203.0.113.7' <<<"$page" || fail "not on the page"
grep -q '<img' <<<"$page" && fail "HTML of an attacker on the page"
csrf="$(grep -o 'name="csrf" value="[0-9a-f]*"' <<<"$page" | head -n1 | cut -d'"' -f4)"

step "DirectAdmin: forms from elsewhere are refused"
says 'too old' 'do=release&address=203.0.113.7' || fail "no token needed"
says 'too old' 'csrf=0&do=release&address=203.0.113.7' || fail "a wrong token is accepted"
says 'too old' 'csrf[]=0&do=release&address=203.0.113.7' || fail "an array is accepted"
[ "$(state 203.0.113.7)" = 403 ] || fail "it was let in"

step "DirectAdmin: unblock, block, never block, settings"
directadmin "csrf=$csrf&do=release&address=203.0.113.7" >/dev/null; [ "$(state 203.0.113.7)" = 200 ] || fail "release"
directadmin "csrf=$csrf&do=block&address=203.0.113.8" >/dev/null; [ "$(state 203.0.113.8)" = 403 ] || fail "block"
directadmin "csrf=$csrf&do=allow&address=203.0.113.8" >/dev/null; attack 203.0.113.8; [ "$(state 203.0.113.8)" = 200 ] || fail "allow"
says 'refused' "csrf=$csrf&do=block&address=nonsense" || fail "nonsense is blocked"
says 'Saved' "csrf=$csrf&do=settings&prefix=finance-export&block=1&block_hours=48&folders=1&allow=192.168.1.0/24%0A203.0.113.8" || fail "settings"
grep -q '"prefix": "finance-export"' "$T/gate/policy.json" || fail "the path was not saved"
grep -q '"login": false' "$T/gate/policy.json" || fail "a trap that is off is on"
says 'lower case' "csrf=$csrf&do=settings&prefix=../x&block_hours=48" || fail "a strange path is accepted"
says 'not an IP' "csrf=$csrf&do=settings&prefix=abc&block_hours=1&allow=1.2.3.4/99" || fail "a strange network is accepted"

step "DirectAdmin: says what to do when the installation is not finished"
token=/nonexistent says 'setup.sh --panel directadmin' || fail "no help"

step "Plesk: the same through its controller"
BOGTRAP_TOKEN_FILE="$T/token" php -n tests/modules/plesk_test.php || fail "Plesk"

printf '\nAll panel checks passed.\n'
