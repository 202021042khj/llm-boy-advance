#!/usr/bin/env bash
# Builds the SIO test ROM rom/sio-test.gba (M2-6, docs/m2/sio-test-rom.md).
# Same conventions as build-rom.sh: local devkitPro first, Docker fallback. No host assets.
# Usage: scripts/build-sio-test.sh [make args, e.g. clean]
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
cmd="make $*"
dkp="${DEVKITPRO:-/opt/devkitpro}"
if [ -x "$dkp/devkitARM/bin/arm-none-eabi-gcc" ] && [ -d "$dkp/libtonc" ]; then
  echo "== $cmd (local $dkp)"
  (cd "$repo/rom/sio-test" && DEVKITPRO="$dkp" DEVKITARM="$dkp/devkitARM" PATH="$dkp/tools/bin:$dkp/devkitARM/bin:$PATH" $cmd)
else
  echo "== $cmd (devkitpro/devkitarm via Docker)"
  docker run --rm -v "$repo:/work" -w /work/rom/sio-test devkitpro/devkitarm:latest bash -lc "$cmd"
fi
[ -f "$repo/rom/sio-test.gba" ] && ls -l "$repo/rom/sio-test.gba" | awk '{print $NF, $5" bytes"}'
