#!/usr/bin/env bash
# Regression check for the direct path: runs hemingway.mjs --path direct on
# each tests/fixtures/readability/<name>.txt and compares with
# <name>.expected.json (a result confirmed against the live editor page).
# A mismatch after a Hemingway deploy means their analysis changed: confirm
# with --path browser, then refresh the expected file.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
dir="${1:-$here/../../../../tests/fixtures/readability}"
fail=0
for exp in "$dir"/*.expected.json; do
  txt="${exp%.expected.json}.txt"
  out="$(mktemp)"
  node "$here/hemingway.mjs" "$txt" --path direct > "$out" || true
  if res="$(node "$here/hemingway-compare.mjs" "$out" "$exp")"; then
    echo "ok   $(basename "$txt")"
  else
    echo "FAIL $(basename "$txt") $res"; fail=1
  fi
  rm -f "$out"
done
exit $fail
