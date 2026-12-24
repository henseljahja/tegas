#!/usr/bin/env bash
# Looks at the public signing keys of Google and notes them in
# keys/provider-keys.json, in the key list form of spec/SEAL.md section 8.
# Old keys stay, and check-keys.py refuses any other change. Usage: scripts/collect-keys.sh [TEGAS]
set -euo pipefail
cd "$(dirname "$0")/.."
tegas=${1:-tegas}
list=keys/provider-keys.json
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
[ -f "$list" ] || printf '{"key-list-version":1,"keys":[]}\n' > "$list"
cp "$list" "$work/before.json"
"$tegas" --home "$work" --keys "$list" keys fetch https://accounts.google.com
python3 -I scripts/check-keys.py step "$work/before.json" "$list"
