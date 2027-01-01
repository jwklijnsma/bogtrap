#!/bin/bash
# Builds the OpenLiteSpeed module: modules/openlitespeed/build.sh OUTPUT.so
# CC is the compiler, for example "zig cc -target aarch64-linux-gnu.2.17". The server itself is not
# needed, only the description of its interface. That did not change from 1.8 to 1.9.
set -euo pipefail
out="${1:?output file}"
COMMIT=5722e945eb26ca73689aaaaa56f4851f0ff405c5 # of litespeedtech/openlitespeed
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
curl -fsSL --retry 3 "https://github.com/litespeedtech/openlitespeed/archive/$COMMIT.tar.gz" \
  | tar -xz -C "$work" --strip-components=1 --wildcards '*/include'
read -ra cc <<< "${CC:-cc}"
read -ra flags <<< "${CFLAGS:-}"
"${cc[@]}" -std=gnu99 -O2 -fPIC -shared -fvisibility=hidden -Wall -Wextra -Werror -Wno-unused-parameter \
  "${flags[@]}" -isystem "$work/include" -o "$out" "$here/bogtrap.c"
