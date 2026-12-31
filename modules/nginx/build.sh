#!/bin/bash
# Builds the module for the nginx on this machine, or for the version given:
#   build.sh OUTPUT_DIRECTORY [VERSION]
# The module loads into an nginx that was built with --with-compat, as the packages of nginx.org,
# Debian, Ubuntu and RHEL are.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$(cd "${1:?where should the module go?}" && pwd)"
version="${2:-$(nginx -v 2>&1 | sed -n 's#^.*nginx/\([0-9.]*\).*#\1#p')}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "cannot tell the version of nginx" >&2; exit 1; }
if [ -z "${2:-}" ] && ! nginx -V 2>&1 | grep -q -- --with-compat; then
  echo "this nginx was built without --with-compat and cannot load the module" >&2; exit 1
fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl -fsSL "https://github.com/nginx/nginx/archive/refs/tags/release-$version.tar.gz" | tar -xz -C "$work" --strip-components=1
cd "$work"
# With PCRE and zlib, like the packages: nginx compares these before it loads a module.
build() { ./auto/configure --with-compat --add-dynamic-module="$here" && make -j"$(nproc)" modules; }
if ! build >build.log 2>&1; then tail -n 40 build.log >&2; exit 1; fi
cp objs/ngx_http_bogtrap_module.so "$out/"
echo "built for nginx $version: $out/ngx_http_bogtrap_module.so"
