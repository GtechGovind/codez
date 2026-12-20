#!/usr/bin/env bash
# Frees disk: removes build outputs in target/ that no build has touched for
# DAYS days (default 3). Cargo rebuilds anything it still needs.
# Usage: scripts/sweep-target.sh [DAYS]
set -euo pipefail
days="${1:-3}"
cd "$(dirname "$0")/.."
[ -d target ] || exit 0
before=$(du -sh target | cut -f1)
# One folder per unit of a build: target/<profile>/build/<crate>/<hash>.
find target -mindepth 4 -maxdepth 4 -path '*/build/*' -type d -mtime +"$days" -exec rm -rf {} +
find target -mindepth 3 -maxdepth 3 -path '*/incremental/*' -type d -mtime +"$days" -exec rm -rf {} +
echo "target: $before -> $(du -sh target | cut -f1)"
