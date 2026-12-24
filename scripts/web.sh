#!/usr/bin/env bash
# Builds and tests the web pages, once web/ is there.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ ! -f web/package.json ]; then
  echo "no web/ folder yet: nothing to build or test"
  exit 0
fi
cd web
npm ci
npm run build
npm test
