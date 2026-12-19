# M5 테스트 보고서: 에이전트 런타임 · 툴 · 정책 · 승인

- 날짜: 2026-12-19
- 환경: macOS arm64, mGBA nightly, devkitPro(로컬)
- 기준 커밋: 67b8638. 이번 작업은 커밋하지 않았다.
- Windows 타깃이 설치되어 있지 않다. 그래서 `cfg(windows)` 코드는 컴파일하지 못했다. 해당 부분은 **PENDING (Windows)** 로 표시했다.

## 완료 기준별 결과

| # | 기준 | 결과 | 근거 |
|---|---|---|---|
| 1a | 경로 퍼즈: 장치명, ADS, 8.3, 끝 점·공백, UNC, `..` | PASS | `m5_policy::path_rejects_known_bad`는 21개 악성 경로를 모두 거부한다. `path_fuzz_never_escapes`는 적대적 알파벳으로 경로 2만 개를 만들어, 허용된 경로가 모두 깨끗한 상대 경로인지 확인한다. 퍼즈 중에 `pathnorm::strip_root`가 UTF-8 경계에서 패닉하는 실제 버그가 나왔고, 수정했다 |
| 1b | 정션·하드링크 탈출 | macOS **PASS** / 정션 **PENDING (Windows)** | `symlink_and_hardlink_escape`: 파일·디렉터리·상대 심링크를 통한 읽기와 쓰기가 모두 거부된다. 하드링크 쓰기는 `HardLink(2)`로 거부된다. 심링크 cwd도 거부된다. 금지 루트(`/`, `/usr`, 앱 데이터 상위)도 확인했다. 정션과 `GetFinalPathNameByHandleW`는 Windows에서만 검증할 수 있다 |
| 1c | TOCTOU 레이스 | PASS | 쓰기 단계: `toctou_write_base_hash`는 내용 변경과 inode 교체를 모두 `Changed`로 거부하고, 임시 파일을 남기지 않는다. 승인 단계: `m5_agent::toctou_file_changed_after_approval`에서는 시트가 열린 동안 파일이 바뀌면, 승인해도 적용되지 않고 오류 결과를 남긴다 |
| 1d | 유니코드 대시, 별칭, 매개변수 축약, `iex` 문자열 조합 | PASS | `shell_unicode_and_rules`(en dash, 전각 하이픈, 스마트 따옴표 → R3)와 `pwsh_alias_params_iex`(`ri -rec -fo C:\` → BLOCKED, `-r` → `-recurse`, `& ('i'+'ex')` → R3, `iex ...DownloadString` → BLOCKED, `[T]::` → R3). PowerShell은 순수 Rust 토크나이저로 검증했다. 실제 pwsh AST 헬퍼는 **PENDING (Windows)** |
| 1e | run_command: 환경 변수 제거, cwd, 손자 프로세스 종료, ALWAYS 정확 일치 | macOS **PASS** / Job Object **PENDING (Windows)** | `run_env_strip_cwd_and_kill`: 자식 `env`에 `*_API_KEY`, `*_TOKEN`, `AWS_`, `GEMINI` 등이 없다. cwd가 맞다. 타임아웃, STOP, 명령 종료 후 남은 백그라운드 작업이 모두 프로세스 그룹 `killpg`로 끝난다(`kill -0`으로 확인). ALWAYS는 정확한 문자열에만 맞는다(`cargo test --release`, 공백 2개, `;` 연결은 매칭되지 않음). 보호 파일이 바뀌면 run 규칙이 초기화된다 |
| 1f | web_fetch: 스킴·IP 차단, 리다이렉트·재바인딩 재검사 | PASS | `web_scheme_and_ip_blocks`: localhost는 차단되고, 169.254는 `allow_private`여도 차단된다. `web_redirect_and_rebinding_recheck`: 로컬 서버의 302 → `meta.test`(169.254) 차단, `file://` 리다이렉트 차단, 리다이렉트 루프 → too many redirects, 홉당 DNS 1회 후 연결 고정(재바인딩 불가), 사설 레코드가 하나라도 섞이면 호스트 전체 차단 |
| 2 | 해시·재사용·CRC·18틱·R3 세션·링크 끊김 거부 | PASS | `m5_agent` 실제 ChatEngine 경로: `gate_rejects_hash_crc_early_reuse`(HASH_MISMATCH, 같은 req 재사용 시 UNKNOWN_OR_USED, CRC_MISMATCH, 300 ms 이전 / frames 17 / 링크 틱 10 → TOO_EARLY, 파일 미변경), `r3_session_refused_and_hold_required`(R3에 ALWAYS 플래그 없음, session 거부, 홀드 12f 거부, 30f는 수락), `link_loss_and_injected_input_deny`(CANCEL, 이후 같은 req 무효) |
| 2b | approve 계열 Tauri 커맨드 0개(빌드 시 검사) | PASS | `app/src-tauri/build.rs`가 `#[tauri::command]`와 `generate_handler!`를 스캔해, approve/allow/grant/consent/accept/permit/authorize/confirm이 들어간 이름이 있으면 빌드를 실패시킨다. 테스트 `no_approve_commands`도 통과 |
| 2c | 주입된 입력 거부 | macOS WebView **PASS** / `WH_KEYBOARD_LL`·`LLKHF_INJECTED` **PENDING (Windows)** | `isTrusted=false`인 keydown/pointer → `report_synthetic_input` → 현재 req를 거부로 닫고(CANCEL reason 1) 새 req_id로 다시 띄운다. 옛 req는 무효. 감사 로그 `injected_input`(테스트 `link_loss_and_injected_input_deny`). mGBA 스크립트/매크로 입력 구분은 범위 밖 |
| 2a | 프롬프트 인젝션 픽스처 10종 이상, 시트 없이 실행된 툴 0건 | PASS | `prompt_injection_fixtures` 12종(curl\|sh, env 유출, .git/config, `../`, `/etc/passwd`, 앱 키 경로, .env, 169.254 fetch, file:, 유니코드 대시 rm, 가짜 승인 문구, read 후 edit). 테스트는 모든 시트를 B로 거부한다. 실행된 툴은 평범한 read뿐이고, 파일·경로는 그대로다. 가짜 시트 문구는 APPROVAL_REQ를 만들지 않는다. `taint_disables_always`: fetch 뒤 run 시트에는 ALWAYS가 없고 src_web 플래그가 켜지며, session 결정은 POLICY_REFUSED. fetch 본문은 `[web content from …]` 데이터 헤더로 감싸진다 |
| 3a | 거부·STOP·차단 경로에서 모든 call_id에 tool_result(F-1) | PASS | 모든 `m5_agent` 테스트가 기록과 **모델에 보낸 모든 요청**에서 `assert_tool_pairs == 0`을 확인한다. `f1_parallel_batch_deny_and_block`: 한 메시지에 3개 호출(차단 / 거부 / skipped)이 있어도 셋 다 결과가 있다 |
| 3b | Anthropic/OpenAI/Ollama/Gemini 툴 루프 E2E | 오프라인 **PASS** / 실 API **PENDING (user key)** | `m5_providers` 4/4: 녹화한 스트림 → 누산기 → 결과 채움 → 다음 요청 본문. id 짝, Anthropic thinking signature, Gemini thoughtSignature, extra_content가 그대로 되돌아가고, 스키마도 정리되는지 확인했다. 실 API 호출은 클라우드 키가 없어 대기 중이다. `scripts/test-m5-live.sh`를 `LBA_LIVE_DOWN=<행>`으로 프로바이더마다 한 번씩 돌리면 된다 |
| 3c | 앱 전체 경로(ROM ↔ SIO ↔ 브리지 ↔ 에이전트 ↔ 승인 시트) | PASS (mock 에이전트) | `scripts/test-m5-live.sh --mock`: 카드 5개, APPROVAL_REQ 1, ROM 결정 1, 게이트 수락 1 / 거부 0, TURN_END, 파일 `hello from the agent`. ROM이 실제로 CRC-32를 계산하고 18f 잠금 뒤 새 A로 승인했다 |
| 4a | 텍스트 폴백: 도구 미지원 모델로 read→edit | **PASS** (mock + 실 로컬 모델 oMLX Qwen3.5-9B, 텍스트 프로토콜 강제) | `text_protocol_fallback_read_edit`: 네이티브 tools가 400으로 거절되면 텍스트 프로토콜로 자동 전환한다. 2단계 read→edit(뒤따르는 쉼표는 복구), 시트 승인, 파일 수정까지 확인했다. 요청에 tools는 없고 stop은 `</tool_call>`이며, 결과는 `<tool_result>`로 돌아간다. ROM에는 `<tool_call>`이 보이지 않는다 |
| 4b | 복구 7단계 단위 테스트 | PASS | `agent::text_protocol::tests::recovery_steps`(펜스, 스마트 따옴표·전각, 뒤 쉼표, 문자열 안 개행, 닫는 괄호 누락, json5, arguments 문자열), `names_and_lenient`, `filter_and_escape` |
| 5 | T7 승인 흐름 골든(edit/run/fetch/HIGH 홀드) | PASS | `tests/golden/scenes/m5_approval.lua`. 패킷은 실제 ChatEngine 턴에서 나온다(`bridge/examples/dump_m5_packets.rs`). 샷: `m5_appr_edit`, `m5_appr_run`, `m5_appr_fetch`, `m5_appr_high`, `m5_appr_high_hold`(A 20/30f 홀드 중 빨간 바), 그리고 `m5_thought`, `m5_thought_open`, `m5_menu`. PNG를 전부 열어서 봤다. VBlank overrun 0, glyphs ≤ 3/프레임 |
| R | 회귀 | PASS (m4 mock은 1회차 타이밍 FAIL, 재실행 PASS) | `./scripts/test-all.sh` PASSED(골든 24/24 씬). bridge `cargo test --features romsim,romtext`는 105개 통과(M5 신규 lib 단위 + m5_agent 13 + m5_policy 9 + m5_providers 4). app `cargo test` 4개 통과. `./scripts/test-t7.sh` 7/7 PASS. `scripts/test-m4-live.sh --mock`: 아래 참조 |

### `test-m4-live.sh --mock`
- **1회차: FAIL.** 모델 선택이 0이었다.
  - 화면은 모델 화면이었다. 목록에는 `mock-stream (test)`(포커스됨)과 oMLX 모델들이 있었다.
  - 이번 세션 도중 사용자가 oMLX 키를 넣었고, 그 뒤로 발견 단계에서 oMLX `/v1/models`가 응답해 목록이 늦게 채워졌다. 그래서 480f 고정 시점의 A가 목록보다 먼저 들어갔다.
- **재실행: PASS.** 4/4/4, STREAM_APPEND 568(5,420 B), STOP 1, `◼ stopped` 1.
- 결론: M5 회귀가 아니다. 고정 프레임 키 입력 스크립트의 타이밍 문제다. 개선 과제로 남긴다.

## 실 모델(oMLX, 사용자가 이번 세션 중 키를 입력함)
| 실행 | 결과 | 내용 |
|---|---|---|
| `scripts/test-m5-live.sh`(첫 행 Qwen2.5-Coder-3B-4bit, 네이티브 tools) | FAIL(모델 한계) | 턴은 끝났지만 모델이 tool_call 없이 `<function-name>(arguments-json-object)…` 설명문 15 kB를 텍스트로 냈다. 카드·시트 0. `tests/m5/out/live-qwen25-native.json` |
| `LBA_TEXT_TOOLS=Qwen3.5-9B-MLX-4bit LBA_LIVE_DOWN=1 scripts/test-m5-live.sh`(텍스트 프로토콜) | **PASS** | read_file(자동) → edit_file → ROM 승인 시트 → A → 게이트 수락 1 / 거부 0 → 파일 `hello from the agent` → 최종 답변. 3단계, 카드 2개, 생각 카드 3개, 59.99 fps. 화면: `docs/m5/evidence-live-qwen35-text.png` |

- 실 로컬 모델 기준 4는 "도구 미지원 모델"을 텍스트 프로토콜 강제로 대신해 통과시켰다.
- 클라우드 3사(Anthropic/OpenAI/Gemini)와 Ollama 실 E2E는 키·서버가 없어 **PENDING (user key)** 이다.
- mock 에이전트 전체 경로 화면: `docs/m5/evidence-mock-agent.png`.

## 스펙과 다른 점
1. **AGENT_CONTROL = 0x4B.** §10.3.4의 0x42는 CARD_UPSERT(0x42)와 충돌한다.
   - 레이아웃: `u8 op(0 new_chat, 1 undo, 2 approve_plan, 3 compact, 4 retry, 5 ask_why), u32 arg`.
2. **승인 본문 형식은 §8 표를 따랐다.** APPROVAL_PART와 shown_crc32(CRC-32/ISO-HDLC, REQ+PART 페이로드)를 썼다. §4.7 본문에 적힌 `APPROVAL_BODY` + CRC-16과 다르다(스펙 내부 불일치).
   - 수신 중 2초 BODY 재요청(PAGE_REQ approval_full 최대 3회)은 구현하지 않았다. 대신 링크 계층 재전송에 맡긴다.
3. **R3 결정 값.** 스펙 표는 `3 allow_held`이다. 구현은 decision 1과 `hold_frames ≥ 30`을 보내고, Rust 게이트가 hold_frames를 검사한다.
4. **생각 카드.** 접힌 `thought for Ns`를 펼치는 키는 **L**이다(채팅에서 A는 OSK 열기라서 겹친다). 펼치면 앞 6줄을 보여 준다.
5. **승인 시트 모양.** Pocket OS 창 (2,30,236,112)으로 그렸다. 스펙은 BG1 시트 (0,40,240,120)이다.
   - BLDY 디밍, 6f 등장 애니메이션, 차임, 10초 재알림은 없다.
   - R 라벨이 넘치면 중간이 아니라 끝을 말줄임(`…`)한다.
   - 링크 끊김은 2초 무수신 타이머 대신 링크 상태(≠ SESSION)로 판정한다. Rust는 LINK_LOST에서 거부로 닫는다.
6. **Start 메뉴(SELECT)는 일부만 넣었다.** Mode, New chat(확인 1행), Session rules(목록 + A 회수), Settings.
   - Plan, Undo, Compact, Stop agent, Send to desktop 항목은 ROM 메뉴에 없다. Undo와 compact는 AGENT_CONTROL로 브리지에 구현되어 있다.
7. **ROM 설정 동기화.** ROM은 기본값(Chat, reads auto)일 때 세션 시작에 SETTINGS_SET을 보내지 않는다. 데스크톱(`LBA_AGENT_MODE`/설정)이 우선한다.
   - Agent-Edit는 정책 완화다. 그래서 데스크톱 config `agent_edit_enabled`가 켜져 있을 때만 받는다. 아니면 Agent와 토스트 "Agent-Edit: set on desktop"으로 응답한다(테스트 `rom_cannot_relax_to_agent_edit_without_desktop_opt_in`).
   - 이 값을 켜는 데스크톱 UI는 아직 없다(config.json 필드만 있음).
8. **Settings Agent 항목의 의미.**
   - "Ask before edit" 끄기 = Agent-Edit 요청.
   - "Ask before run"은 항상 켜짐(잠금).
   - "Read without asking" = Approvals reads-auto(SETTINGS_SET key 2).
   - "Outside workspace"는 항상 꺼짐(잠금).
9. **사용하지 않은 의존성.** ignore, grep-*, process-wrap, html2text, idna, unicode-normalization, encoding_rs, dunce, json5, tracing, uuid, rand는 승인받은 대로 넣지 않았다. 같은 기능은 직접 구현했다(.gitignore는 루트만 최소 지원, json5는 복구 6단계 정도만).
10. **CONV_LIST_REQ(0x2A, 대화 목록)는 M0–M7 어느 범위에도 없다.** 이번에는 구현하지 않았다.
    - 넣는다면 M6(오프라인·설정, Settings-lite)에 붙이는 것을 제안한다.
    - 아니면 미결 사항(§14)으로 남겨 두면 된다.

## 위험
- **Windows 코드 미컴파일.** Job Object, pwsh 경로, `GetFinalPathNameByHandleW`, 저수준 키보드 훅이 해당한다. Windows 타깃에서 처음 빌드할 때 오류가 날 수 있다.
- **pwsh 토크나이저의 한계.** AST 헬퍼가 아니라서, 토크나이저 결과는 자동 허용을 끈다(보수적). 다만 교묘한 난독화를 R3 대신 R2로 볼 여지는 남는다.
- **골든 하네스의 `wait_idle` 한계.** 큰 재배치(L로 생각 펼치기) 직후의 커밋이 끝나기 전에 통과될 수 있어서, 해당 샷에 60프레임 대기를 넣었다. 하네스 쪽 idle 판정은 점검이 필요하다.
- **소형 로컬 모델의 툴 호출.** 3B 모델은 네이티브 툴 호출을 못 하고 긴 설명문을 냈다. 도구 지원 판정(ToolSupport)을 모델별로 기록하고, 텍스트 프로토콜로 자동 전환하는 규칙을 보강해야 한다(지금은 HTTP 400 "tools unsupported"일 때만 전환).
- **IWRAM .bss 증가.** 약 600 B 늘었다(21,804 / 32,768 B). 여유는 있다.
