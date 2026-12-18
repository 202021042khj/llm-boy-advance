#!/usr/bin/env bash
# Golden screenshot harness (counterpart of test-golden.ps1; logic in scripts/lib/golden.mjs).
# Usage: scripts/test-golden.sh [--update] [--no-build] [--scene 'chat_*'] [--timeout 60]
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
build=1; for a in "$@"; do [ "$a" = --no-build ] && build=0; done
[ $build = 1 ] && "$repo/scripts/build-rom.sh" --test
. "$repo/scripts/lib/mgba-path.sh"; find_mgba "$repo"
MGBA="$MGBA" exec node "$repo/scripts/lib/golden.mjs" "$@"
