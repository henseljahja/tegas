#!/usr/bin/env bash
# Looks at the public signing keys of Google and notes them in
# keys/provider-keys.json, in the key list form of spec/SEAL.md section 8.
# Old keys stay. Usage: scripts/collect-keys.sh [TEGAS]
set -euo pipefail
cd "$(dirname "$0")/.."
tegas=${1:-tegas}
list=keys/provider-keys.json
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
[ -f "$list" ] || printf '{"key-list-version":1,"keys":[]}\n' > "$list"
cp "$list" "$work/before.json"
"$tegas" --home "$work" --keys "$list" keys fetch https://accounts.google.com
python3 -I - "$work/before.json" "$list" <<'PY'
import json, sys
before, after = (json.load(open(p))["keys"] for p in sys.argv[1:])
fixed = ("issuer", "kid", "alg", "n", "e", "x", "y", "first-seen", "source")
kept = {tuple(k.get(f) for f in fixed) for k in after}
lost = [k["kid"] for k in before if tuple(k.get(f) for f in fixed) not in kept]
sys.exit(f"keys were removed or changed: {lost}" if lost else 0)
PY
