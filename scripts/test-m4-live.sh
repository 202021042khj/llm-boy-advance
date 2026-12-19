#!/usr/bin/env bash
# M4 criterion 1 (headless): ko/en/ja questions -> ROM streaming -> TURN_END, then STOP by
# holding B 45 frames on a long answer -> "◼ stopped". Drives the real app (pnpm tauri dev)
# with the M3/M4 test hooks: LBA_KEYS (joypad), LBA_INPUT (PC keyboard path = ime_commit),
# LBA_REPORT_SECS (LBA_STATUS JSON incl. the ROM chat result struct "LBAH" + screenshot).
#
#   scripts/test-m4-live.sh          live: first model on the model screen (oMLX needs a key)
#   scripts/test-m4-live.sh --mock   path test with the scripted mock model (LBA_MOCK_MODEL=1)
#   LBA_LIVE_DOWN=n                  press DOWN n times on the model screen before A
#
# Keys are never read here: the live mode only checks config.json for key_set=true.
set -uo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/tests/m4/out"; mkdir -p "$out"
mode=live; [ "${1:-}" = "--mock" ] && mode=mock
cfgfile="${LBA_CONFIG:-$HOME/Library/Application Support/llm-boy-advance/config.json}"

if [ "$mode" = live ]; then
  if ! node -e '
    const c = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
    process.exit((c.endpoints || []).some((e) => e.key_set) || Object.keys(c.cloud_last4 || {}).length ? 0 : 1);' "$cfgfile" 2>/dev/null; then
    cat <<MSG
PENDING (user key): no endpoint key is stored ($cfgfile).
  1. cd app && pnpm tauri dev
  2. Click "Settings" in the strip under the screen.
  3. "Local and custom endpoints": the form is pre-filled (oMLX, http://127.0.0.1:8000/,
     open_ai_compat) -> "Add endpoint".
  4. Paste the oMLX API key into that row's key field -> Save (stored in the macOS Keychain
     as endpoint:<uuid>; the window then shows only "set ••••last4").
  5. Close the app, then run: scripts/test-m4-live.sh
  (Cloud: same window, "Cloud" row -> paste key -> Save; then pick the cloud model with
   LBA_LIVE_DOWN=<row> scripts/test-m4-live.sh)
MSG
    exit 3
  fi
fi

down="${LBA_LIVE_DOWN:-0}"
nav="300:A"; [ "$down" -gt 0 ] && nav="$nav;420:DOWN*$down"
sel=$(( 480 + down * 12 ))
KEYS="$nav;$sel:A;640:START;2140:START;3640:START;5140:START;5400:B~45"
INPUT="600:한국어로 한 문장만: 게임보이 어드밴스는 무엇인가요?|2100:In one sentence, what is a link cable?|3600:日本語で一文だけ：ゲームボーイアドバンスとは？|5100:Write a long story about a robot, at least 400 words."
SECS="${LBA_LIVE_SECS:-125}"

cleanup() {
  pkill -f "$repo/app/src-tauri/target/debug/llm-boy-advance" 2>/dev/null
  pkill -f "tauri.js dev" 2>/dev/null
  pkill -f "$repo/app/node_modules/.bin/../vite" 2>/dev/null
  sleep 1
}
cd "$repo/app"
cleanup
echo "== M4 live ($mode, ${SECS}s)"
env $( [ "$mode" = mock ] && echo LBA_MOCK_MODEL=1 ) \
  LBA_KEYS="$KEYS" LBA_INPUT="$INPUT" LBA_REPORT_SECS="$SECS" \
  timeout $(( SECS + 240 )) pnpm tauri dev > "$out/$mode.log" 2>&1
grep -m1 '^LBA_STATUS ' "$out/$mode.log" | sed 's/^LBA_STATUS //' > "$out/$mode.json"
cleanup
[ -s "$out/$mode.json" ] || { echo "no LBA_STATUS (see $out/$mode.log)"; exit 1; }
node "$repo/scripts/lib/m4-live-check.mjs" "$out/$mode.json" "$out/$mode.png"
