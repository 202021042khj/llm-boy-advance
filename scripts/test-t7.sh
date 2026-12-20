#!/usr/bin/env bash
# M3 T7: the six llm-sio test profiles end to end (main ROM <-> llm-sio <-> JS pump <->
# Rust LBA-Link host), plus a clean baseline for M3 criterion 3. Each run starts the
# app in dev mode, drives the ROM with LBA_KEYS (Settings > Link test), applies the
# profile with LBA_SIO_PROFILE, and reads one LBA_STATUS line (docs/m3/t7.md).
#   scripts/test-t7.sh [--bgm] [profile...]     (default: all)
#   --bgm: every profile runs with Settings > Sound > Music turned on first (DirectSound BGM
#          playing through the whole link test); results are named <profile>@bgm.
# Output: tests/t7/out/<name>.json, summary from scripts/lib/t7-check.mjs.
set -uo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/tests/t7/out"; mkdir -p "$out"
KEYS_LT="60:SELECT;90:DOWN*2;160:A;230:A"   # Settings: Model→Theme→Link tile, A items, A Link test
# M7+: Sound tile → Music on → back → Link tile → Link test (same end point as KEYS_LT, 110 f later)
KEYS_BGM="60:SELECT;90:DOWN*2;115:RIGHT;140:A;165:DOWN;190:A;215:B;240:LEFT;270:A;340:A"
cfg() { # cfg <name> -> sets P (profile), S (seconds), K (keys)
  K="$KEYS_LT"
  case "$1" in
    baseline)   P="";                 S=18 ;;
    # M7+: baseline with Settings > Sound > Music turned on first (main theme plays during the test)
    bgm)        P="";                 S=18; K="$KEYS_BGM" ;;
    rp2040)     P="rp2040:1@0";       S=18 ;;
    slow-slave) P="slow-slave:7@0";   S=22 ;;
    noisy)      P="noisy:11@0";       S=30; K="$KEYS_LT;1000:A" ;;
    stale)      P="stale:5@0";        S=22 ;;
    unplug)     P="unplug:240@800";   S=30; K="$KEYS_LT;900:SELECT" ;;
    host-stall) P="host-stall:9@100"; S=40; K="$KEYS_LT;1200:A" ;;
    *) echo "unknown profile $1" >&2; exit 2 ;;
  esac
}
bgm_all=0; names=()
for a in "$@"; do if [ "$a" = --bgm ]; then bgm_all=1; else names+=("$a"); fi; done
[ ${#names[@]} -eq 0 ] && names=(baseline bgm rp2040 slow-slave noisy stale unplug host-stall)
if [ $bgm_all = 1 ]; then t=(); for n in "${names[@]}"; do [ "$n" = bgm ] || t+=("$n@bgm"); done; names=("${t[@]}"); fi
# The app exits after LBA_STATUS, but `tauri dev` can leave vite (port 1420) behind.
cleanup() {
  pkill -f "$repo/app/src-tauri/target/debug/llm-boy-advance" 2>/dev/null
  pkill -f "tauri.js dev" 2>/dev/null
  pkill -f "$repo/app/node_modules/.bin/../vite" 2>/dev/null
  sleep 1
}
cd "$repo/app"
for n in "${names[@]}"; do
  cfg "${n%@bgm}"
  [ "$n" != "${n%@bgm}" ] && K="$KEYS_BGM${K#"$KEYS_LT"}"
  echo "== T7 $n ($S s) profile='$P'"
  cleanup
  # M7: isolated app data, so the user's saved conversations / model never change the boot flow
  cfgdir="$out/appdata-$n"; rm -rf "$cfgdir"; mkdir -p "$cfgdir"
  LBA_CONFIG="$cfgdir/config.json" LBA_SIO_PROFILE="$P" LBA_KEYS="$K" LBA_REPORT_SECS="$S" \
    timeout $(( S + 180 )) pnpm tauri dev > "$out/$n.log" 2>&1
  grep -m1 '^LBA_STATUS ' "$out/$n.log" | sed 's/^LBA_STATUS //' > "$out/$n.json"
  cleanup
  [ -s "$out/$n.json" ] || echo "   no LBA_STATUS for $n"
done
node "$repo/scripts/lib/t7-check.mjs" "$out" "${names[@]}"
