#!/usr/bin/env bash
# Downloads one release file and checks its SHA-256 before anything uses it.
# Usage: scripts/fetch-tool.sh URL SHA256 FILE
set -euo pipefail
curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location --retry 3 -o "$3" "$1"
echo "$2  $3" | sha256sum --check --strict
