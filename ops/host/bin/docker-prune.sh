#!/usr/bin/env bash
# Weekly Docker housekeeping. Deliberately conservative: removes only DANGLING
# images and build cache older than 7 days. Tagged images (the previous release
# each deploy.sh keeps for rollback) are never touched.
set -Euo pipefail
command -v docker >/dev/null 2>&1 || { echo "docker not installed"; exit 0; }
before=$(df --output=used -B1M / | tail -n 1 | tr -d ' ')
docker image prune -f
docker builder prune -f --filter until=168h || true
after=$(df --output=used -B1M / | tail -n 1 | tr -d ' ')
echo "docker-prune freed $((before - after)) MB"
