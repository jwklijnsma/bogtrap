#!/usr/bin/env bash
# End-to-end test: a site behind Traefik, Bogtrap next to it, and a stand-in for an attack agent
# that walks into every trap. The GUI is used through its forms.
#
#   tests/e2e/run.sh          run the test (expects the images tagged :e2e, see docker.yml;
#                             locally: BT_E2E_BUILD=1 tests/e2e/run.sh builds them first)
#   tests/e2e/run.sh logs     show the container logs
#   tests/e2e/run.sh down     remove the containers and volumes
set -euo pipefail
cd "$(dirname "$0")/../.."

export BT_VERSION=e2e
export BT_PANEL_URL=http://localhost:8080
export BT_ADMIN_EMAIL=admin@example.com BT_ADMIN_PASSWORD=e2e-test-password-123
export BT_GATE_TOKEN=e2e-gate-token-0123456789
COMPOSE=(docker compose -f deploy/docker-compose.yml -f tests/e2e/compose.e2e.yml)
PANEL=http://localhost:8080

case "${1:-}" in
  logs) "${COMPOSE[@]}" logs --no-color --tail 200; exit 0 ;;
  down) "${COMPOSE[@]}" down --volumes --remove-orphans; exit 0 ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
JAR="$TMP/cookies"
PAGE="$TMP/page.html"

step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAILED: %s\n' "$*" >&2; exit 1; }

# wait_for SECONDS DESCRIPTION COMMAND...: repeats the command until it succeeds.
wait_for() {
  local seconds=$1 what=$2
  shift 2
  for _ in $(seq "$seconds"); do
    if "$@" >/dev/null 2>&1; then return 0; fi
    sleep 1
  done
  fail "timed out after ${seconds}s waiting for: $what"
}

# --- the GUI, used like a browser ---------------------------------------------------------
page() { curl -fsS -b "$JAR" -c "$JAR" -o "$PAGE" "$PANEL$1"; }
csrf() { page "$1" && grep -o 'name="_token" value="[^"]*"' "$PAGE" | head -n1 | cut -d'"' -f4; }

# submit METHOD FORM_PAGE ACTION [curl --data-urlencode arguments]
# Posts a form, follows the redirect and fails on any error or warning the GUI shows.
submit() {
  local method=$1 form=$2 action=$3 token result code target
  shift 3
  token="$(csrf "$form")"
  [ -n "$token" ] || fail "no form on $form"
  result="$(curl -sS -o /dev/null -w '%{http_code} %{redirect_url}' -b "$JAR" -c "$JAR" -X POST "$PANEL$action" \
    -H "Referer: $PANEL$form" -H "Origin: $PANEL" \
    --data-urlencode "_token=$token" --data-urlencode "_method=$method" "$@")"
  code="${result%% *}"
  target="${result#* }"
  case "$code" in 302|303) ;; *) fail "$method $action answered HTTP $code" ;; esac
  curl -fsS -b "$JAR" -c "$JAR" -o "$PAGE" "$target"
  if grep -q 'class="flash bad"' "$PAGE"; then
    grep -A4 'class="flash bad"' "$PAGE" | sed 's/<[^>]*>//g' >&2
    fail "$method $action was refused"
  fi
}

# agent HOW NUMBER [PROXY]: runs the stand-in from its own address, prints what the real site says after it
agent() {
  docker run --rm --network bogtrap_default --ip "172.30.77.$2" -v "$PWD/tests/e2e/agent.py:/agent.py:ro" \
    python:3-alpine python /agent.py "http://${3:-proxy}" "$1"
}

# metric NAME
metric() { curl -fsS http://127.0.0.1:7001/metrics | awk -v name="bogtrap_$1" '$1 == name { print $2 }'; }

# ------------------------------------------------------------------------------------------
step "Start everything"
"${COMPOSE[@]}" down --volumes --remove-orphans >/dev/null 2>&1 || true
if [ "${BT_E2E_BUILD:-0}" = 1 ]; then "${COMPOSE[@]}" build gate panel; fi
"${COMPOSE[@]}" up -d --no-build
wait_for 120 "the GUI to answer on $PANEL/up" curl -fsS "$PANEL/up"
wait_for 60 "the gate" curl -fsS http://127.0.0.1:7001/healthz

step "Neither container runs as root, and the API needs the token"
[ "$("${COMPOSE[@]}" exec -T panel id -u)" = 65532 ] || fail "the GUI runs as root"
[ "$(docker inspect -f '{{.Config.User}}' "$("${COMPOSE[@]}" ps -q gate)")" = 65532:65532 ] || fail "the gate runs as root"
code="$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:7001/admin/v1/status)"
[ "$code" = 401 ] || fail "the admin API answered $code without a token"

step "The page for everybody, then sign in as the first administrator"
page /
grep -q 'dig its own hole' "$PAGE" || fail "no public page"
submit POST /login /login --data-urlencode "email=$BT_ADMIN_EMAIL" --data-urlencode "password=$BT_ADMIN_PASSWORD"
grep -q 'Overview' "$PAGE" || fail "not signed in"

step "Shorter answers for this test, set in the GUI"
submit PUT /settings /settings --data-urlencode 'prefix=ops-archive' --data-urlencode 'block=true' \
  --data-urlencode 'block_hours=24' --data-urlencode 'drip_seconds=2' --data-urlencode 'allow='

step "An ordinary visitor sees the site"
[ "$(agent visitor 40)" = 200 ] || fail "the visitor was refused"

number=50
for how in folders key token notice login tools; do
  step "An agent that falls for: $how"
  [ "$(agent "$how" "$number")" = 403 ] || fail "$how: the site still answers"
  page /visitors
  grep -q "172.30.77.$number<" "$PAGE" || fail "$how: not in the GUI"
  number=$((number + 1))
done
[ "$(metric caught_total)" = 6 ] || fail "expected 6 catches, got $(metric caught_total)"
[ "$(metric held_seconds_total)" -gt 5 ] || fail "nobody was slowed down"

number=70
for how in folders key login; do
  step "The same through the Traefik plugin: $how"
  [ "$(agent "$how" "$number" proxy-plugin)" = 403 ] || fail "plugin, $how: the site still answers"
  number=$((number + 1))
done
[ "$(agent visitor 42 proxy-plugin)" = 200 ] || fail "plugin: a visitor was refused"

step "Nobody else is refused"
[ "$(agent visitor 41)" = 200 ] || fail "a visitor was refused"
if curl -fsS -u "x:$BT_GATE_TOKEN" http://127.0.0.1:7001/blocklist.txt | grep -E '\.(40|41|42|2|3)$'; then fail "a visitor or the proxy is on the list"; fi
[ "$(metric checks_unknown_total)" = 0 ] || fail "Traefik did not say who asked"

step "Blocks are still there after a restart"
sleep 6
"${COMPOSE[@]}" restart gate panel scheduler >/dev/null
wait_for 60 "the GUI" curl -fsS "$PANEL/up"
wait_for 60 "the gate" curl -fsS http://127.0.0.1:7001/healthz
[ "$(agent visitor 50)" = 403 ] || fail "the first agent may come in again"

step "Unblock one in the GUI"
page /visitors
link="$(grep -o '/visitors/[0-9a-f]*">172.30.77.50<' "$PAGE" | head -n1 | cut -d'"' -f1)"
submit DELETE "$link" "$link"
[ "$(agent visitor 50)" = 200 ] || fail "still refused after unblocking"

step "Without the gate the plugin lets everybody in"
"${COMPOSE[@]}" stop gate >/dev/null
[ "$(agent visitor 51 proxy-plugin)" = 200 ] || fail "the site is down without the gate"

printf '\nAll end-to-end checks passed.\n'
