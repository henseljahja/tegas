#!/usr/bin/env bash
# Compiles every exported .proto file with protoc and with buf. Each file is its
# own module. Usage: scripts/check-proto.sh OUTDIR
set -euo pipefail
found=0
while IFS= read -r file; do
  dir=$(dirname "$file")
  echo "$file"
  protoc --proto_path="$dir" --descriptor_set_out=/dev/null "$(basename "$file")"
  buf build "$dir"
  found=$((found + 1))
done < <(find "$1" -name '*.proto' | sort)
[ "$found" -gt 0 ] || { echo "no proto file"; exit 1; }
