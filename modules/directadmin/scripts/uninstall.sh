#!/bin/bash
# The keys and the list of who was caught stay; add --purge to remove those too.
set -euo pipefail
if [ "$(id -u)" = 0 ]; then
  [ ! -x /usr/local/lib/bogtrap/remove.sh ] || /usr/local/lib/bogtrap/remove.sh "$@"
else
  echo "Run this as root to remove the gate as well: /usr/local/lib/bogtrap/remove.sh"
fi
