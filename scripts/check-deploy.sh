#!/usr/bin/env bash
# Checks exported Kubernetes files with kubeconform and Compose files with
# `docker compose config`. No container is started.
# Usage: scripts/check-deploy.sh OUTDIR
set -euo pipefail
mapfile -t kube < <(find "$1" -name '*.kubernetes.yaml' | sort)
mapfile -t compose < <(find "$1" -name '*.compose.yaml' | sort)
[ "${#kube[@]}" -gt 0 ] && [ "${#compose[@]}" -gt 0 ] || { echo "nothing to check"; exit 1; }
kubeconform -strict -summary -verbose "${kube[@]}"
for file in "${compose[@]}"; do
  echo "$file"
  docker compose -f "$file" config --quiet
done
