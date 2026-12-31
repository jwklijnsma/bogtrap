#!/bin/bash
# DirectAdmin runs this after unpacking the plugin, and update.sh after an update.
set -euo pipefail
plugin="$(cd "$(dirname "$0")/.." && pwd)"
chmod 755 "$plugin/admin/index.html" "$plugin"/scripts/*.sh "$plugin/host/setup.sh"
sed -i 's/^installed=.*/installed=yes/; s/^active=.*/active=yes/' "$plugin/plugin.conf"
if [ "$(id -u)" = 0 ]; then
  "$plugin/host/setup.sh" --panel directadmin
else
  echo "Almost ready. Run this once as root:"
  echo "  $plugin/host/setup.sh --panel directadmin"
fi
