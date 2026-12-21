#!/usr/bin/env bash
# Builds the GBA ROM (macOS/Linux counterpart of build-rom.ps1).
#  1. Host: node tools/fontconv, palgen, strgen -> rom/gen/ (missing tool = warning)
#  2. Docker: make inside devkitpro/devkitarm:latest (no Node in the image)
# Usage: scripts/build-rom.sh [--test] [--skip-assets] [make args, e.g. clean | TEST=1]
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
make_args=(); skip=0; test=0
for a in "$@"; do
  case "$a" in
    --test|-Test) test=1 ;;
    --skip-assets|-SkipAssets) skip=1 ;;
    TEST=1) test=1 ;;
    *) make_args+=("$a") ;;
  esac
done
[ $test = 1 ] && make_args+=("TEST=1")
clean=0; for a in "${make_args[@]+"${make_args[@]}"}"; do [ "$a" = clean ] && clean=1; done

if [ $clean = 0 ] && [ $skip = 0 ]; then
  for tool in fontconv palgen strgen musgen tinyllm; do
    if [ ! -d "$repo/tools/$tool" ]; then echo "warning: tools/$tool not found - skipping" >&2; continue; fi
    echo "== node tools/$tool"
    (cd "$repo" && node "tools/$tool")
  done
fi

cmd="make ${make_args[*]+"${make_args[*]}"}"
# Local devkitPro first (macOS/Linux install at /opt/devkitpro), Docker as fallback.
dkp="${DEVKITPRO:-/opt/devkitpro}"
if [ -x "$dkp/devkitARM/bin/arm-none-eabi-gcc" ] && [ -d "$dkp/libtonc" ]; then
  echo "== $cmd (local $dkp)"
  (cd "$repo/rom" && DEVKITPRO="$dkp" DEVKITARM="$dkp/devkitARM" PATH="$dkp/tools/bin:$dkp/devkitARM/bin:$PATH" $cmd)
else
  echo "== $cmd (devkitpro/devkitarm via Docker)"
  docker run --rm -v "$repo:/work" -w /work/rom devkitpro/devkitarm:latest bash -lc "$cmd"
fi

if [ $clean = 0 ]; then
  name=llm-boy-advance.gba; [ $test = 1 ] && name=llm-boy-advance-test.gba
  # EWRAM 0x0203F000.. holds the fixed-address result structs (ui/linktest.c, ui/chat.c):
  # static EWRAM data must end below it, or they overwrite each other every frame.
  end=$(awk '/__sbss_end__ = ABSOLUTE/{print $1}' "$repo/rom/${name%.gba}.map")
  if [ -n "$end" ] && [ $((end)) -ge $((0x0203F000)) ]; then
    echo "error: EWRAM data ends at $end, past the result structs at 0x0203F000" >&2; exit 1
  fi
  ls -l "$repo/rom/$name" | awk '{print $NF, $5" bytes"}'
fi
