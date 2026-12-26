#!/bin/sh
# Builds the core of Tegas into dist/ and copies the sample documents there.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$here/../.." && pwd)
rm -rf "$here/dist"
mkdir -p "$here/dist/core" "$here/dist/samples"
sh "$root/web/scripts/build-wasm.sh" node "$here/dist/core"
python3 "$root/scripts/third-party-notices.py" "$here/THIRD-PARTY-NOTICES.txt"
cp "$root"/conformance/samples/*.tegas "$root/conformance/samples/samples.json" "$here/dist/samples/"
