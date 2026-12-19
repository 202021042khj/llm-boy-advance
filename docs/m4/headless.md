# M4 headless route and key entry

## Test hooks (app, `pnpm tauri dev`)
| env | meaning |
|---|---|
| `LBA_KEYS="frame:KEY[*n][~hold];…"` | joypad presses by emulated frame. `~hold` (new in M4) holds the key n frames, e.g. `5400:B~45` |
| `LBA_INPUT="frame:text\|frame:text"` | PC keyboard path: `ime_commit` (forwarded only while the ROM focus is a text field) |
| `LBA_REPORT_SECS=n` | after n s print `LBA_STATUS {json}` and exit. The JSON has `chat` (ROM "LBAH" struct), `link.proto.chat` (engine stats) and `screenshot` (PNG data URL from the core) |
| `LBA_MOCK_MODEL=1` | adds the scripted "mock-stream (test)" model (path test only) |
| `LBA_CONFIG=path` | config.json location (default `~/Library/Application Support/llm-boy-advance/config.json`) |

## `scripts/test-m4-live.sh` (criterion 1)
- Flow:
  1. boot → A → model screen → A on row 0 (or `LBA_LIVE_DOWN=n` rows down)
  2. Korean question → START
  3. English question → START
  4. Japanese question → START
  5. long question → START, then B held 45 frames during streaming (STOP)
- Checks (`scripts/lib/m4-live-check.mjs`):
  - 4 sent, 4 accepted, 4 `TURN_END`, streamed bytes > 0
  - exactly one STOP; last `TURN_END` reason 2 (stopped); `◼ stopped` shown
  - no ERROR packets; 4 PC commits
- Output: `tests/m4/out/{live,mock}.{log,json,png}`.
- `--mock` runs the same flow on the mock model (no network).
- Without `--mock`, the script first checks `config.json` for any endpoint with `key_set: true` (it never reads a key). If none is set, it prints the steps below and exits 3 (PENDING).

## Entering a key (oMLX or cloud): once, in the app
1. `cd app && pnpm tauri dev`
2. Click **Settings** in the strip under the screen. The settings window opens.
3. oMLX: in "Local and custom endpoints" the form is pre-filled: `oMLX`, `http://127.0.0.1:8000/`, `open_ai_compat`. Click **Add endpoint**.
4. Paste the oMLX API key into that row's password field → **Save**.
   - The key goes to the macOS Keychain as `endpoint:<uuid>`.
   - The window then shows only `set ••••last4`, and the field is cleared.
   - No command returns a key.
5. Cloud: in the **Cloud** section pick the provider row (anthropic, openai or gemini), paste the key → **Save** (Keychain account `provider:<name>`).
6. Close the app and run:
   - oMLX: `scripts/test-m4-live.sh`. Row 0 is the first oMLX model; use `LBA_LIVE_DOWN=n` to pick another.
   - Cloud: `LBA_LIVE_DOWN=<row of the cloud model> scripts/test-m4-live.sh`. The rows are listed in the Settings window under "Models", in the same order as on the ROM.

oMLX's own config (`~/.omlx`) is not read or changed. Its `/health` is unauthenticated, which is how discovery
finds it. `/v1/*` needs the key (401 without it), so without a stored key the ROM shows
"(oMLX) add a key on desktop".
