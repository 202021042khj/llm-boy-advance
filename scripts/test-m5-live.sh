#!/usr/bin/env bash
# M5 criterion 3 (live E2E) and the headless approval path: the real app (pnpm tauri dev),
# Agent mode on a scratch workspace, one message → read_file (auto) → edit_file → the ROM
# approval sheet → A (after the 18-frame lock) → file edited → TURN_END.
#
#   scripts/test-m5-live.sh --mock   scripted mock agent (LBA_MOCK_AGENT=1), no network, no key
#   scripts/test-m5-live.sh          live: first model on the model screen; needs a stored key
#                                    (PENDING (user key) otherwise). Run once per provider with
#                                    LBA_LIVE_DOWN=<row> (Anthropic, OpenAI, Ollama, Gemini).
#
# Keys are never read here: live mode only checks config.json for key_set / cloud_last4.
set -uo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/tests/m5/out"; mkdir -p "$out"
mode=live; [ "${1:-}" = "--mock" ] && mode=mock
cfgfile="${LBA_CONFIG:-$HOME/Library/Application Support/llm-boy-advance/config.json}"

if [ "$mode" = live ]; then
  if ! node -e '
    const c = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
    process.exit((c.endpoints || []).some((e) => e.key_set) || Object.keys(c.cloud_last4 || {}).length ? 0 : 1);' "$cfgfile" 2>/dev/null; then
    echo "PENDING (user key): no provider key is stored ($cfgfile). Add one in the desktop Settings window (see scripts/test-m4-live.sh), then rerun."
    exit 3
  fi
fi

ws="$out/ws-$mode"; rm -rf "$ws"; mkdir -p "$ws"; printf 'hello\n' > "$ws/hello.txt"
down="${LBA_LIVE_DOWN:-0}"
nav="300:A"; [ "$down" -gt 0 ] && nav="$nav;420:DOWN*$down"
sel=$(( 480 + down * 12 ))
if [ "$mode" = mock ]; then
  # message at 600 (PC input) + START; the sheet opens ~1 s later; A at 1500 (fresh edge, after the lock)
  KEYS="$nav;$sel:A;640:START;1500:A"; SECS="${LBA_LIVE_SECS:-45}"
else
  # a live model needs longer: try A a few times (A with no sheet only opens the OSK; B closes it)
  KEYS="$nav;$sel:A;640:START;2400:A;2460:B;3600:A;3660:B;4800:A;4860:B;6000:A"; SECS="${LBA_LIVE_SECS:-150}"
fi
INPUT="600:Read hello.txt, then use edit_file to replace the word hello with: hello from the agent"

cleanup() {
  pkill -f "$repo/app/src-tauri/target/debug/llm-boy-advance" 2>/dev/null
  pkill -f "tauri.js dev" 2>/dev/null
  pkill -f "$repo/app/node_modules/.bin/../vite" 2>/dev/null
  sleep 1
}
cd "$repo/app"
cleanup
echo "== M5 live ($mode, ${SECS}s) workspace=$ws"
env $( [ "$mode" = mock ] && echo LBA_MOCK_AGENT=1 ) LBA_WORKSPACE="$ws" LBA_AGENT_MODE=agent \
  LBA_KEYS="$KEYS" LBA_INPUT="$INPUT" LBA_REPORT_SECS="$SECS" \
  timeout $(( SECS + 240 )) pnpm tauri dev > "$out/$mode.log" 2>&1
grep -m1 '^LBA_STATUS ' "$out/$mode.log" | sed 's/^LBA_STATUS //' > "$out/$mode.json"
cleanup
[ -s "$out/$mode.json" ] || { echo "no LBA_STATUS (see $out/$mode.log)"; exit 1; }
node "$repo/scripts/lib/m5-live-check.mjs" "$out/$mode.json" "$out/$mode.png" "$ws/hello.txt"
