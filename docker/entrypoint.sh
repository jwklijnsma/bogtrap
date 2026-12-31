#!/bin/bash
# Starts the panel ("serve") or its scheduler ("schedule"); anything else is passed on to
# tarpit itself, for example: tarpit-entrypoint tarpit:user you@example.net
# Only "serve" migrates the database and creates the first administrator.
set -euo pipefail

if [ "${1:-serve}" = healthcheck ]; then
  exec 3<>"/dev/tcp/127.0.0.1/${SERVER_PORT:-8080}"
  printf 'GET /up HTTP/1.0\r\nHost: localhost\r\n\r\n' >&3
  read -r _ status _ <&3
  [ "$status" = 200 ]
  exit
fi

role="${1:-serve}"

if [ -z "${APP_KEY:-}" ]; then
  if [ "$role" = serve ] && [ ! -s /data/app.key ]; then
    (umask 077; tarpit key:generate --show > /data/app.key.new && mv /data/app.key.new /data/app.key)
    echo "tarpit: new app key in /data/app.key (keep it: it decrypts the two-factor secrets)"
  fi
  for _ in $(seq 60); do [ -s /data/app.key ] && break; sleep 1; done
  APP_KEY="$(cat /data/app.key)"
  export APP_KEY
fi

case "$role" in
  serve)
    tarpit migrate --force
    if [ -n "${TP_ADMIN_EMAIL:-}" ]; then
      tarpit tarpit:user "$TP_ADMIN_EMAIL" --if-no-users
    fi
    tarpit tarpit:sync --wait 20 || echo "tarpit: the gate does not answer yet; the scheduler keeps trying"
    unset TP_ADMIN_PASSWORD
    exec tarpit
    ;;
  schedule)
    # The database is ready once the panel answers its first migration.
    for _ in $(seq 60); do tarpit migrate:status >/dev/null 2>&1 && break; sleep 1; done
    exec tarpit schedule:work
    ;;
  *)
    exec tarpit "$@"
    ;;
esac
