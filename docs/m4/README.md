# M4: chat, OSK, providers, discovery

Step (a) (providers, accumulators, discovery, keychain) is in `step-a-providers.md` (commit 8c2fd63).
This page covers (b) the app-layer chat over LBA-Link and (c) the ROM side. The test results are in
`test-report.md`, and the headless/live test route and key entry are in `headless.md`.

## (b) Bridge: chat engine over LBA-Link (`bridge/src/chat`, `bridge/src/wrap`, `bridge/src/protocol/appmsg.rs`)
- `ChatEngine` (owns a 2-worker tokio runtime) is plugged into `HostApp` (`engine: Option<Arc<ChatEngine>>`).
  The Tauri app creates it with the macOS Keychain store and `config.json`.
  - Model list: `MODEL_LIST_REQ` → scan → `MODEL_ITEM…` + `MODEL_LIST_END`; `MODEL_SELECT` → `MODEL_SELECTED`.
  - Chat: `CHAT_SEND` → dedupe by msg_id → `CHAT_ACCEPT` (0 ok, 1 busy, 2 no model, 3 duplicate).
  - User block (`BLOCK_BEGIN` flags 0x04 + `LINE_PUT`), then `STATUS` thinking.
  - The provider stream becomes the model block: `BLOCK_BEGIN` (typewriter), then `STREAM_APPEND`.
    Appends are merged and flushed every 50 ms or on line complete, and split at 200 B.
  - Then `HEARTBEAT` and `STATUS` once per second, then `BLOCK_END`, `TURN_END`, `STATUS` idle.
  - `STOP` cancels the provider stream: `BLOCK_END` stopped=1 and `TURN_END` reason 2. The history keeps the partial reply plus ` [interrupted]`.
  - `HIST_REQ` replays stored blocks (history flag) and sends `HIST_DONE`. `CAPS_UPDATE` → `CAPS_ACK`.
  - PC typing (`ime_commit`, `ime_compose`, `ime_key`) is forwarded only while the ROM's FOCUS is a text field.
- Display pipeline: redact → substitute → neutralize → wrap (`wrap::DisplayStream`).
  - The line breaker is an exact port of the ROM's `text_fit_line` / `can_break_between`.
  - It uses the ROM font metrics (`bridge/assets/font_metrics.bin`, written by `examples/dump_font_metrics.rs` from the ROM C code compiled for the host).
  - Streaming holds back the text after the open line's last break opportunity, so streamed lines equal the batch wrap.
- Feature `romtext`: the ROM text code (`rom/src/text/*.c` + `rom/gen` fonts + `rom/src/text/ime.c`) is compiled for the host through `rom/text-host` shims. It is used by T4 and the IME tests.

## (c) ROM
- `link`:
  - The offline-queue text max is 60 → 240 B (SRAM layout v2).
  - `CHAT_ACCEPT` status 2 (no model) also removes the queue entry.
  - `link_set_caps()` sets the font/lang for HELLO and sends `CAPS_UPDATE` while in session.
  - **Fix:** `link_update` read the frame counter before RX dispatch, so an ISR stamp from a later frame made `f - last_nonnull_frame` wrap → spurious LINK_LOST. It now reads the frame after dispatch and compares deltas signed (see test report, "bug found").
- `app.c` `link_app_on_packet`: ECHO → link test, MODEL_* → `ui/models.c`, everything else → `ui/chat.c`.
- `ui/models.c` (SCENE_MODELS = 6), Pocket OS window:
  - list of up to 16 rows (name, endpoint, ✳ = selected, dim = needs key)
  - A select, B back to chat, START rescan, SELECT settings
  - `MODEL_LIST_REQ` retry after 120 f
- Boot A/START goes to MODELS when the link is in session, otherwise to CHAT.
- `ui/chat.c` (rewritten):
  - Input field: 240 B, with a preedit shown in orange and underlined. A opens the OSK; START sends through the offline queue with a local echo. The bridge's user block for the same turn is skipped because the T4 wrap is identical.
  - Streaming: `BLOCK_BEGIN` / `LINE_PUT` / `STREAM_APPEND` (byte_off dedupe and continuity) / `BLOCK_END`.
  - Turn state: the STATUS chip in the title bar (think / t/s / ◼… / queued), `TURN_END`, and `ERROR` as a system line.
  - B held 30 frames during a turn sends `STOP`; the screen then shows `◼ stopped`.
  - PC typing: `INPUT_COMMIT` / `INPUT_COMPOSE` / `KEY`.
  - Session handling: `FOCUS` on enter, OSK open/close and layer change. On a new session, `HIST_REQ` when the log is empty, plus `CAPS_UPDATE`.
  - Incoming text goes through a 6 KB EWRAM queue drained into the chatlog (typewriter back-pressure).
  - Publishes the result struct "LBAH" at 0x0203F400 for `LBA_STATUS`.
- `ui/chatlog.c`:
  - Pocket OS bubbles: user lines on a sky band with a person avatar, model turns with the ✳ avatar.
  - `chatlog_set_view(y,h)` shrinks the visible band (WIN0 + scroll) when the OSK is open.
- `ui/osk.c`: 4 layers. The layer tabs and shift state sit in a top row, with 5 key rows of 12 px below.
  - Layers:
    - EN QWERTY: shift = upper case and symbols.
    - 한 두벌식: shift = ㅃㅉㄸㄲㅆ and ㅒㅖ.
    - かな 50音: 10 columns + ゛/゜/小 column; shift = カタカナ.
    - 123: shift = full-width digits and math/brackets/symbols.
  - Button grammar: A key, B ⌫ (on an empty field it closes the OSK), L ⇧ (off → one-shot → lock), R ␣ (or commit the preedit), SELECT next layer, START send.
- `text/ime.c`:
  - 두벌식 automaton: compound vowels/finals, final consonant moving to the next syllable, jamo-by-jamo backspace, flush.
  - Kana transforms: dakuten, handakuten, small kana, hira↔kata.
  - Pure logic, host-tested (`bridge/tests/rom_ime.rs`).

## Deviations from the spec text
- T4 compares the Rust wrapper with the **ROM C code compiled for the host** (`--features romtext`), not with a `-DTEST_WRAPDUMP` mGBA dump. Same code and the same font tables, no emulator in the loop.
- NFKC and variant tables in the substitute step are deferred (M6). Uncovered characters map to `?` (emoji) or `〓`.
- Kana layer: no kana→kanji conversion (spec IME sheet). Preedit kana is committed as typed.
- Model screen: no L/R grouping yet (single list, ≤16 rows).
- Mock model row: `LBA_MOCK_MODEL=1` adds a scripted "mock-stream (test)" model, used for the headless path test only. It is off unless the env var is set.
