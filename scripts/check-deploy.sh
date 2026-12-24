#!/usr/bin/env bash
# Checks exported Kubernetes files with kubeconform and Compose files with
# `docker compose config`. No container is started.
# Usage: scripts/check-deploy.sh OUTDIR
set -euo pipefail
mapfile -t kube < <(find "$1" -name '*.kubernetes.yaml' | sort)
mapfile -t compose < <(find "$1" -name '*.compose.yaml' | sort)
[ "${#kube[@]}" -gt 0 ] && [ "${#compose[@]}" -gt 0 ] || { echo "nothing to check"; exit 1; }
kubeconform -strict -summary -verbose "${kube[@]}"
# `export compose` writes any data tree. Only a file with `services` at the top
# claims to be a Compose project, so only those are given to Compose.
projects=0
for file in "${compose[@]}"; do
  if grep -q '^services:' "$file"; then
    echo "$file"
    docker compose -f "$file" config --quiet
    projects=$((projects + 1))
  else
    echo "not a Compose project (no services): $file"
  fi
done
[ "$projects" -gt 0 ] || { echo "no Compose project was checked"; exit 1; }
