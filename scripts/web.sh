#!/usr/bin/env bash
# Builds and tests the web pages, once web/ is there. The browser tests
# (`npm run e2e`) run in their own CI job.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ ! -f web/package.json ]; then
  echo "no web/ folder yet: nothing to build or test"
  exit 0
fi
cd web
npm ci
npm run wasm   # the pages load it; see web/README.md
npm run build
npm test
