#!/bin/bash
# Makes the packages of a release:
#
#   modules/package.sh VERSION GATE_DIRECTORY OUTPUT_DIRECTORY
#
# GATE_DIRECTORY has bogtrap-gate-x86_64 and bogtrap-gate-aarch64, and the OpenLiteSpeed module as
# bogtrap-openlitespeed-x86_64.so and -aarch64.so (one kind of machine is enough to try it out).
set -euo pipefail
version="${1:?version}" gates="$(cd "${2:?directory with the gate}" && pwd)"
mkdir -p "${3:?output directory}"; out="$(cd "$3" && pwd)"
cd "$(dirname "$0")"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version must look like 1.2.3" >&2; exit 1; }
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
pack() { tar --owner=0 --group=0 --numeric-owner --sort=name -czf "$@"; }

# What every server needs: the gate, the installer and the sources of the web server modules.
host="$T/bogtrap-host-$version"
mkdir -p "$host"/{bin,apache,nginx,openlitespeed}
cp host/{setup.sh,remove.sh,bogtrap-apply} "$host/"
cp apache/mod_bogtrap.c "$host/apache/"
cp nginx/{config,build.sh,ngx_http_bogtrap_module.c} "$host/nginx/"
install -m 0755 "$gates"/bogtrap-gate-* "$host/bin/"
cp openlitespeed/{bogtrap.c,build.sh,COPYING} "$host/openlitespeed/"
for so in "$gates"/bogtrap-openlitespeed-*.so; do
  install -m 0755 "$so" "$host/openlitespeed/bogtrap-${so##*/bogtrap-openlitespeed-}"
done
cp ../LICENSE "$host/"
pack "$out/bogtrap-host-$version.tar.gz" -C "$T" "bogtrap-host-$version"

# DirectAdmin: the files of the plugin at the top of the archive.
mkdir "$T/da"
cp -r directadmin/. "$T/da/"
mkdir "$T/da/lib"; cp shared/{Gate,Page}.php "$T/da/lib/"
cp -r "$host" "$T/da/host"
sed -i "s/@VERSION@/$version/" "$T/da/plugin.conf"
# DirectAdmin names the directory of the plugin after this file, up to the first dot, and the page
# only works from "bogtrap". So no version in this name.
pack "$out/bogtrap.tar.gz" -C "$T/da" .

# Plesk
mkdir "$T/plesk"
cp -r plesk/. "$T/plesk/"
mkdir "$T/plesk/plib/library"; cp shared/{Gate,Page}.php "$T/plesk/plib/library/"
cp -r "$host" "$T/plesk/plib/host"
sed -i "s/@VERSION@/$version/" "$T/plesk/meta.xml"
(cd "$T/plesk" && python3 - "$out/bogtrap-plesk-$version.zip" <<'PY'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    for folder, _, files in sorted(os.walk(".")):
        for name in sorted(files):
            path = os.path.join(folder, name)
            z.write(path, os.path.relpath(path, "."))
PY
)

# Traefik: for plugins-local/src/github.com/jwklijnsma/bogtrap/modules/traefik
pack "$out/bogtrap-traefik-$version.tar.gz" -C .. modules/traefik LICENSE
(cd "$out" && sha256sum bogtrap.tar.gz "bogtrap-"*"-$version".* > "bogtrap-$version-sha256.txt")
ls -l "$out"
