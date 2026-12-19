# M4 test report: chat, OSK, providers, discovery

Date 2026-12-19, macOS arm64 (Mac screen unlocked throughout), mGBA nightly, devkitPro local.
Not committed. Step (a) is 8c2fd63.

| # | criterion | result | evidence |
|---|---|---|---|
| 1a | one **local runtime**: ko/en/ja question → ROM streaming → TURN_END; STOP (B held 30 f) → `◼ stopped` | **PENDING (user key)** for oMLX; full app path **PASS with the mock model** | oMLX runs at 127.0.0.1:8000 but `/v1/*` needs its API key, which only the user can enter. `scripts/test-m4-live.sh` printed the steps and exited 3. The same flow on `--mock` passed, see §1 |
| 1b | one **cloud provider**, same flow | **PENDING (user key)** | no key on this machine (by design). Recorded-SSE fixtures for Anthropic/OpenAI/Gemini pass (criterion 3). Steps: `headless.md` |
| 2 | all T4 fixtures equal, kinsoku included | PASS | `cargo test --features romtext --test wrap_t4`: 4/4. 75 fixture×cut×width cases, 1,929 lines, all equal to the ROM's `text_fit_line`. Streaming (random chunking) also equals the ROM batch wrap |
| 3 | accumulator tests over recorded SSE/NDJSON fixtures | PASS | `providers_fixtures` 11/11 (step a) |
| 4a | discovery fingerprints running local servers; closed ports fail < 300 ms | PASS | live on this Mac: oMLX found (needs_key), 13 closed targets, 9 ms total. Test `closed_ports_fail_fast_and_lan_is_never_probed` (about 0.2–0.3 ms per closed port) |
| 4b | loopback only, 0 LAN scans | PASS | same test (LAN targets probed: 0). `key_never_sent_over_plain_http_to_non_loopback` |
| 4c | keys never in logs / webview / ROM (redact tests) | PASS | `redact::whole_string_patterns`, `redact::streaming_split_everywhere`, `chat_engine::keys_never_reach_rom_packets`. Also `provider_streams_and_key_only_in_header` |
| 4d | webview sets a key once; no command returns keys (masked last 4 only) | PASS | Tauri `settings::tests::no_command_returns_keys`, `keyring_round_trip_masked` (real macOS Keychain), `memory_store_returns_only_mask`. `set_key` returns only `{key_set, last4, persistent}` |
| 5a | OSK goldens, 4 layers × shift | PASS | `osk_layers` (8 shots) + `osk_typing` (4 shots); every PNG viewed, see §5 |
| 5b | no Hangul double commit | PASS (ROM automaton); WebView2 manual check **PENDING (needs Windows)** | `rom_ime::hangul_no_double_commit`, `hangul_dubeolsik` (15 cases incl. 닭이/달가/앉/광/의사/backspace). macOS WKWebView path: composition → `ime_compose`, commit → `ime_commit` |
| R | regressions: `./scripts/test-all.sh`, cargo tests, `./scripts/test-t7.sh` | PASS | test-all PASSED (21/21 golden scenes). bridge 65 tests + app 3 tests pass. T7 7/7 PASS, run twice (before and after the link fix) |

## §1 Criterion 1 on the real app (mock model)
`scripts/test-m4-live.sh --mock`:
- `pnpm tauri dev` with `LBA_MOCK_MODEL=1`
- the real ROM and llm-sio link
- the real ChatEngine/HostLink
- a scripted provider that streams 6-character chunks every 60 ms

| check | value |
|---|---|
| model selected through MODEL_LIST/SELECT | 1 ("mock-stream (test)") |
| messages sent / accepted / TURN_END | 4 / 4 / 4 (ko, en, ja, long) |
| STREAM_APPEND sent by bridge / received by ROM | 543 / 543 (5,434 B) |
| STOP sent / last TURN_END reason / `◼ stopped` shown | 1 / 2 (stopped) / 1 |
| PC input (ime_commit) reaching the ROM | 4 |
| link: sessions / LINK_LOST / host abandoned packets | 1 / 0 / 0 |
| fps | 59.99 |

The screenshot taken at the end (`evidence-mock-stop.png`) shows the streamed ko/en/ja text, then `■ stopped`.
The answers are scripted, so this proves the path (ROM ↔ SIO ↔ bridge ↔ provider stream ↔ STOP), not a model.

**PENDING (oMLX):** once the key is entered (see `headless.md`), `scripts/test-m4-live.sh` runs the same flow
against oMLX row 0 and prints the same table with PASS/FAIL.

## Bug found and fixed in the ROM link (M3 code, exposed by M4)
- Symptom: the first mock run showed 11 LINK_LOST, 12 sessions, 61 host packets abandoned, and 0 model text on the ROM. The ROM had pingsTx = 0 and probesForced = linkLost.
- Cause:
  - `link_update` read `f = g_lw.frame` before `pk_process_rx()`.
  - The M4 packet handlers can run across a VBlank. The SIO ISR then stamps `last_nonnull_frame = f+1`.
  - So `f - last_nonnull_frame` wrapped to 0xFFFFFFFF ≥ T_SILENT, giving an immediate LINK_LOST with no ping.
- Fix (`rom/src/link/session.c`): read the frame after RX dispatch, and compare these ISR-stamped deltas signed.
- After the fix: 0 LINK_LOST, 1 session, 543/543 appends. T7 7/7 again, with the same numbers (10,499 B/s, RTT 3 f).
- New sim test: `chat_link_sim` (real ChatEngine + mock provider ↔ C ROM link layer). Result: 48 appends, 1,544 B, 0 link lost, 0 abandoned.

## §5 Goldens (all viewed)
- New:
  - `osk_en`, `osk_en_shift`, `osk_ko`, `osk_ko_shift`, `osk_kana`, `osk_kana_shift` (カタカナ), `osk_num`, `osk_num_shift`
  - `osk_type_han_pre` (한 preedit underlined), `osk_type_hangul` (한글), `osk_type_kana_pre` (か+゛ → が preedit), `osk_type_kana` (committed)
  - `m4_models`, `m4_thinking` (chip "think"), `m4_streaming` (ko/en/ja, chip 18.7 t/s), `m4_stopped` (`■ stopped`)
  - `m4_engine_turn`: one real ChatEngine turn replayed into the ROM
- Updated (intended M4 look: user bubble band + avatars replace the `›` gutter): `chat_code_paper_g7`, `chat_mixed_graphite`, `chat_mixed_pocket`, `chat_stream_mid1/mid2/done`, `chat_worst_glyphs_paper_g11`.
- Text-page and boot/settings goldens are unchanged. In test builds the default title stays `qwen2.5-coder:7b`; normal builds show `no model`.
- Harness note: `wait_idle` right after a `keys` step can return before the key is processed, so the OSK scenes wait 4 frames after each key.

## Budgets (budget report, no FAIL)
| item | M3 (HEAD) | M4 | limit |
|---|---|---|---|
| ROM normal / test | 1,230,472 / 1,231,320 B | 1,242,268 / 1,243,160 B | 4 MB |
| IWRAM normal (all) | 15,316 B | 20,580 B (.iwram code 4,448, .bss 16,100) | 32,768 |
| EWRAM normal (all) | 93,908 B | 101,492 B (incl. 6 KB chat queue) | 262,144 |
| VRAM BG static | 63,488 B | 63,488 B (no new VRAM: OSK and avatars draw into the existing FIXED/LOG canvases) | 63,488 |
| OAM / OBJ VRAM | 0 | 0 | 128 / 32 KB |
| glyphs per frame (max, goldens) | ≤20 | ≤20 (checked in every M4 scene) | 20 |
| VBlank overrun | 0 | 0 | 0 |

The IWRAM .bss growth (+5.2 KB) comes from the larger offline queue (8 × 244 B), the model list
(16 rows), the input buffers and the 368 B result struct. About 12 KB is left for the stack.

## Commands
```
cd bridge && cargo test --features romsim,romtext       # 65 tests
cd app/src-tauri && cargo test                          # 3 tests
./scripts/test-all.sh                                   # 21/21 golden scenes
./scripts/test-t7.sh                                    # 7/7
./scripts/test-m4-live.sh --mock                        # PASS
./scripts/test-m4-live.sh                               # PENDING until a key is stored (exit 3)
```
