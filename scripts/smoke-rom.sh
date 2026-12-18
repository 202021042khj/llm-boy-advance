#!/usr/bin/env bash
# Boots the ROM in mGBA nightly with tests/smoke/shot.lua -> tests/smoke/out/boot.png
# (counterpart of smoke-rom.ps1). Keep the window visible: mGBA stops frames when minimized.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
. "$repo/scripts/lib/mgba-path.sh"; find_mgba "$repo"
out="$repo/tests/smoke/out"; mkdir -p "$out"; rm -f "$out"/*
export SDL_AUDIODRIVER=dummy
sed "s|__OUT_DIR__|$out|" "$repo/tests/smoke/shot.lua" > "$out/shot.generated.lua"
"$MGBA" --script "$out/shot.generated.lua" "$repo/rom/llm-boy-advance.gba" & pid=$!
for _ in $(seq 120); do [ -f "$out/DONE" ] && break; sleep 0.25; done
kill "$pid" 2>/dev/null || true
[ -f "$out/boot.png" ] || { echo "no screenshot produced within 30s" >&2; exit 1; }
ls -l "$out/boot.png"
