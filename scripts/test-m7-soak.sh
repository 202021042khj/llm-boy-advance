#!/usr/bin/env bash
# M7 criterion 1: soak test. The packaged app (default: the built .app binary) runs the main
# ROM with the `noisy` llm-sio profile, Agent mode and the scripted soak model
# (LBA_MOCK_SOAK=1: read_file → edit_file approval → long streamed reply, forever). The
# frontend soak driver (LBA_SOAK=1, app/src/main.ts runSoak) keeps turns going and prints an
# LBA_SOAK sample every 60 s; this script samples RSS of the app process and its WebKit
# processes every 30 s. No network, no key: an isolated config dir is used.
#   scripts/test-m7-soak.sh [secs=7200] [app binary]
# Output: tests/m7/out/soak.log (app stdout), soak-rss.tsv, soak.json (final LBA_STATUS),
#         then scripts/lib/m7-soak-check.mjs prints the verdict.
set -uo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
secs="${1:-7200}"
bin="${2:-$repo/app/src-tauri/target/release/bundle/macos/LLM Boy Advance.app/Contents/MacOS/llm-boy-advance}"
out="$repo/tests/m7/out"; mkdir -p "$out"
cfgdir="$out/soak-appdata"; rm -rf "$cfgdir"; mkdir -p "$cfgdir"
ws="$out/soak-ws"; rm -rf "$ws"; mkdir -p "$ws"; printf 'hello\n' > "$ws/hello.txt"
before=$(pgrep -f com.apple.WebKit | tr '\n' ' ')
echo "== M7 soak ${secs}s  bin=$bin"
LBA_CONFIG="$cfgdir/config.json" LBA_MOCK_SOAK=1 LBA_SOAK=1 LBA_WORKSPACE="$ws" LBA_AGENT_MODE=agent \
  LBA_SIO_PROFILE="noisy:11@0" LBA_KEYS="300:A;480:A" LBA_REPORT_SECS="$secs" \
  "$bin" > "$out/soak.log" 2>&1 &
pid=$!
caffeinate -dimsu -w $pid &   # keep the display awake (no throttling of the webview)
printf 't\tapp_kb\twebkit_kb\tnwebkit\n' > "$out/soak-rss.tsv"
t0=$(date +%s)
while kill -0 $pid 2>/dev/null; do
  now=$(( $(date +%s) - t0 ))
  app=$(ps -o rss= -p $pid 2>/dev/null | tr -d ' ')
  wk=0; n=0
  for p in $(pgrep -f com.apple.WebKit); do
    case " $before " in *" $p "*) continue ;; esac
    r=$(ps -o rss= -p $p 2>/dev/null | tr -d ' '); [ -n "$r" ] && { wk=$(( wk + r )); n=$(( n + 1 )); }
  done
  printf '%s\t%s\t%s\t%s\n' "$now" "${app:-0}" "$wk" "$n" >> "$out/soak-rss.tsv"
  sleep 30
done
grep -m1 '^LBA_STATUS ' "$out/soak.log" | sed 's/^LBA_STATUS //' > "$out/soak.json"
[ -s "$out/soak.json" ] || { echo "no LBA_STATUS (see $out/soak.log)"; exit 1; }
node "$repo/scripts/lib/m7-soak-check.mjs" "$out"
