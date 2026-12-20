#!/usr/bin/env bash
# M1 full test run (spec 13 M1, docs/m1/contracts.md). Stops at the first failing step.
#   1 asset generators   2 build (normal)   3 build --test   4 VRAM-write grep check (contracts 2)
#   4b ROM header byte check (M7, open item #28)
#   5 fontconv --selftest   6 pngdiff test   7 smoke   8 golden   9 budget report
# Usage: scripts/test-all.sh [--update-goldens] [--skip-build]
set -uo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
update=0; skip_build=0
for a in "$@"; do
  case "$a" in
    --update-goldens) update=1 ;;
    --skip-build) skip_build=1 ;;
    *) echo "unknown argument: $a" >&2; exit 2 ;;
  esac
done

done_steps=()
summary() {
  echo; echo "== test-all summary"
  for s in "${done_steps[@]+"${done_steps[@]}"}"; do echo "  PASS  $s"; done
}
step() { # step <name> <cmd...>
  local name="$1"; shift
  echo; echo "==== [$name]"
  if ( cd "$repo" && "$@" ); then done_steps+=("$name")
  else
    local rc=$?; summary; echo "  FAIL  $name (exit $rc)"; echo "== test-all FAILED at: $name"; exit 1
  fi
}

vram_grep() {
  local hits
  hits=$(grep -rnE '\b(MEM_VRAM|MEM_PAL|MEM_OAM|vid_mem|m3_mem|m4_mem|tile_mem|tile8_mem|tile_mem_obj|se_mem|pal_bg_mem|pal_obj_mem|pal_bg_bank|pal_obj_bank|oam_mem|obj_mem|obj_aff_mem|tte_[a-z_]+)\b|0x0[567]0[0-9A-Fa-f]{5}|REG_(DISPCNT|BG[0-3](CNT|HOFS|VOFS)|WIN[01][HV]|WININ|WINOUT|BLDCNT|BLDALPHA|BLDY|MOSAIC)\b' rom/src rom/test 2>/dev/null | grep -v '^rom/src/gfx/commit.c:')
  if [ -n "$hits" ]; then echo "VRAM/OAM/PAL/display-IO writes outside rom/src/gfx/commit.c:"; echo "$hits"; return 1; fi
  echo "ok: only rom/src/gfx/commit.c touches VRAM/OAM/PAL/display IO"
}

gen_assets() { for t in fontconv palgen strgen musgen; do echo "== node tools/$t"; node "tools/$t" || return 1; done; }

if [ $skip_build = 0 ]; then
  step "asset generators" gen_assets
  step "build (normal)" scripts/build-rom.sh --skip-assets
  step "build (--test)" scripts/build-rom.sh --test --skip-assets
fi
step "VRAM write grep check" vram_grep
step "ROM header check (#28)" node scripts/lib/rom-header-check.mjs
step "fontconv --selftest" node tools/fontconv --selftest
step "pngdiff test" node tools/pngdiff/test.js
step "smoke" scripts/smoke-rom.sh
golden_args=(--no-build); [ $update = 1 ] && golden_args+=(--update)
step "golden" scripts/test-golden.sh "${golden_args[@]}"
step "budget report" node scripts/lib/budget-report.mjs
summary; echo "== test-all PASSED"
