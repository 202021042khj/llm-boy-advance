# M6 테스트 보고서: 일본어 IME · 대화 목록 · 3개 언어 UI · 오프라인 · NOTICE

- 날짜: 2026-12-20
- 환경: macOS arm64, mGBA nightly, devkitPro(로컬)
- 기준 커밋: 4e9a0de. 이번 작업은 커밋하지 않았다.

## 완료 기준별 결과

| # | 기준 | 결과 | 근거 |
|---|---|---|---|
| 1a | ja_dict.bin ≤ 25 MB | PASS | 24,477,002 B(23.34 MiB). 항목 1,008,408개, 읽기 569,067개, fst 5.76 MB, 후보 blob 11.56 MB, 연접 행렬(u8, qstep 64) 7.14 MB |
| 1b | p95 < 20 ms | PASS | 릴리스 기준 `ime_eval`은 656쿼리에서 p50 0.03 ms, p95 0.11 ms, 최대 0.34 ms였다. `m6::c1_dict_size_accuracy_latency`(release)는 p95 69 µs. 사전 로드는 9.2 ms |
| 1c | 표준 50문장 top-1 기록 | 기록함: **43/50 = 86 %** | `tests/m6/ja_standard50.tsv`(Mozc evaluation.tsv의 OK 행 50개). 틀린 문장: でこめ, いがもたれる, じろっと, こっちにこい, えんこーど, よみにくいじ, ぼうせん. **제안 기준선: top-1 ≥ 80 %**. 테스트는 40/50에서 실패한다 |
| 2a | 링크가 없으면 変換 = [ひらがな, カタカナ]만 | PASS | 골든 `m6_kanji_offline`. 헤더에 「オフライン：かなのみ」, 후보 2개, 1/1 |
| 2b | 90f 타임아웃 폴백 | PASS | 골든 `m6_kanji_timeout`. PREVIEW 4로 질의를 보낸 척하고 응답을 주지 않는다. 100f 뒤 로컬 목록과 「かなのみ（応答なし）」가 뜬다 |
| 2c | 후보 시트(2×5, 페이지, SELECT+←→ 구간 조정, 연속 변환, 인라인 미리보기) | PASS | 골든 `m6_kanji_sheet` / `_focus`(입력란에 化学の 미리보기) / `_reseg`(かがく로 짧게, 科学…) / `_continue`(科学 확정 뒤 の 연속 변환) / `_done`(입력 科学の). 패킷은 실제 변환기 출력이다(`bridge/examples/dump_m6_packets.rs`). 브리지 쪽은 `m6::c1_segments_and_resegment`, `kanji_query_commit_learns`(학습 TSV), `candidates_split_into_parts`(≤480 B, ≤4파트), `skk_import`, `kana_only_without_dictionary_and_caps_ack`(CAPS_ACK [0,0,1,2]) |
| 3a | strgen 3개 언어 검사 | PASS | `node tools/strgen`: 모든 id에 ko/en/ja가 있고 fit 규칙(cut, max_px)을 통과한다. 새 id는 메뉴·확인·규칙·대화 목록·오프라인·IME·승인 시트·설정 카테고리·에이전트 라벨·모드 이름. 시스템 줄, 승인 시트의 버튼·제목·힌트, 설정 카테고리 이름이 모두 문자열 테이블로 옮겨졌다 |
| 3b | 언어별 화면 골든 | PASS | `m6_menu_ko/ja/en`, `m6_settings_lang_ja/ko`(Keyboards 행), `m6_settings_agent_ko/ja`, `m6_offline_boot_ko/ja`, `m6_offline_chat_en/ko`, `m6_chats*`(ko), `m6_kanji_*`(ja). 새 PNG 25장과 바뀐 기존 PNG 17장을 모두 열어서 확인했다 |
| 4 | NOTICE | PASS | 저장소 루트 `NOTICE`: IPAdic 전문과 오키나와 사전 안내(Mozc README 원문), Mozc BSD-3, Galmuri OFL 1.1, mGBA MPL-2.0(포크 https://github.com/thenick775/mgba.git, 커밋 86d74811c72a87ac3312b39f6ecca6c3cf97844f), gba-link-connection MIT(커밋 e4095ca), Unihan(Unicode License v3) 출처, Mozc 평가셋 출처 |
| A1 | 대화 목록(CONV_LIST_REQ 0x2A / CONV_ITEM 0x2B / CONV_OPEN 0x2C) | PASS | ROM: SELECT 메뉴 → 대화 목록. 「+ 새 대화」, 제목, 마지막 모델, 현재 대화 표시(호박색 바 + 칩). 골든 `m6_chats_loading`, `m6_chats`, `m6_chats_focus`, `m6_conv_reset`. 브리지: `m6::conversation_list_open_persist_and_model_memory`, `conv_open_during_turn_is_refused_localized` |
| A2 | 데스크톱 저장(앱 데이터 디렉터리, 키체인 아님) | PASS | `<app data>/conversations/c<id>.json`. 임시 파일에 쓴 뒤 rename으로 원자적으로 저장한다. 읽을 때 16 MB 상한을 두고, 깨진 파일은 건너뛴다. 최대 200개. `current` 파일에는 id만 적는다. 키나 토큰은 저장하지 않는다 |
| A3 | 대화별 모델 기억 | 결정: **기억함**, 대화 중 전환 허용 | 대화마다 마지막 모델(이름 + 엔드포인트)을 저장한다. 대화를 열 때 그 모델을 아직 쓸 수 있으면 MODEL_SELECTED로 다시 선택하고 「모델 복원」 토스트를 띄운다. 쓸 수 없으면 「모델 없음」 토스트만 띄우고 현재 모델을 유지한다. 대화 중 MODEL_SELECT는 그 대화의 기억을 갱신한다 |
| A4 | M5 후속: 도구를 안 부르는 모델 → 텍스트 프로토콜 자동 전환(보수적) | PASS | 첫 단계에서만, Chat 모드가 아닐 때만, 한 번만 전환한다. 조건은 둘 중 하나다. (1) 형식이 틀린 호출: 알 수 없는 도구 이름, 또는 객체가 아닌 인수. (2) 호출이 없는데 본문에 도구 호출 흉내가 강하게 보일 때: `name(`, `"name"`, `<function`, `<tool_use`, `function-name` 등. 약한 신호(사용자 메시지에 경로 + 1200자 이상 + 도구 이름)만으로는 전환하지 않는다. 테스트: `m5_agent::m6_missed_tool_call_heuristic`, `m6_prose_instead_of_tool_call_falls_back_to_text_protocol`(다음 턴도 텍스트 모드로 시작), `m6_good_native_model_is_not_switched` |
| A5 | 치환 규칙(NFKC, 이체자 표, kHangul, 〓) | PASS | `wrap::substitute`(§5.8.2 1~9단계). 반각 가나는 연속 구간을 통째로 NFKC 처리한다(ｶﾞ → ガ). 이체자 1,060행, kHangul 2,875행(`bridge/assets/unihan_subst.tsv`, 생성물). kHangul은 UI 언어가 ko일 때만 적용한다. 한 줄에 치환이 3개를 넘으면 ` ≈`를 붙인다. 스트리밍과 일괄 처리 결과가 같다(`wrap_t4`) |
| A6 | Settings-lite Language / Keyboards | PASS | Keyboards(EN/한/かな)는 OSK가 처음 열릴 때의 레이어를 정한다. 골든 `m6_osk_kana_start`. 설정은 SRAM 0x1000에 `LBAS` + 버전 + 길이 + CRC-8 형식으로 8비트 접근으로 저장한다. 첫 부팅은 en으로 시작하고, CAPS_ACK의 ui_lang_hint(데스크톱 로캘)를 한 번 적용한 뒤 저장한다. 테스트 빌드는 SRAM을 읽지 않는다(골든 결정성) |
| A7 | 오프라인 화면과 대기열 | PASS | 부팅 화면: 링크 없이 180f가 지나면 「링크 ○ 상대 없음 / 데스크톱 앱에서 실행하세요 / 재시도 중…」. 채팅 화면: 세션이 있다가 끊기면 배너, 칩 「오프라인」, 힌트 「ST 대기열」(기존 SRAM 대기열 사용). 골든 `m6_offline_*` |

## 회귀(마지막 1회 실행)

| 실행 | 결과 |
|---|---|
| `./scripts/test-all.sh` | PASSED(골든 28/28 씬, 예산 보고 FAIL 없음) |
| bridge `cargo test --features romsim,romtext` | 1회차 FAIL → 수정 → PASS(119개). 아래 참조 |
| app `cargo test` | PASS(4개). `tsc --noEmit` 깨끗함 |
| `./scripts/test-t7.sh` | 7/7 PASS |
| `scripts/test-m4-live.sh --mock` | 1회차 FAIL(모델 선택 0) → 재실행 PASS(4/4/4, STREAM_APPEND 569, STOP 1) |
| `scripts/test-m5-live.sh --mock` | PASS |

### 재실행 공개
- **bridge 1회차 FAIL은 세 건이었고, 모두 이번에 새로 짠 코드나 테스트의 버그였다.**
  1. `substitute::steps`: 문자마다 NFKC를 하면 ｶﾞ가 カ〓가 된다. 반각 가나 구간 단위로 바꿔서 고쳤다. 같은 테스트의 키릴 문자 기대값은 ROM 폰트 범위를 잘못 가정한 것이어서 `café`로 바꿨다.
  2. `m6::conversation_list…`: 테스트 디코더의 CONV_ITEM 오프셋이 1바이트 어긋나 있었다. ROM 파서에도 같은 오프셋 버그가 있었고, 골든에서 발견해 고쳤다. 또 시작할 때 "마지막으로 연 대화"가 아니라 "마지막으로 저장된 대화"를 이어 열고 있었다. 같은 초 안에 저장되면 동률이 되기 때문이다. `current` 표시 파일을 추가해서 고쳤다.
  3. `wrap_t4` 스트리밍 동등성: ` ≈` 표시를 호출마다 세고 있어서 청크로 나누면 결과가 달라졌다. 줄 단위 카운터를 `DisplayStream`에 두고, 반각 가나와 결합 자모는 다음 청크까지 보류하도록 고쳤다.
- **m4 mock 1회차 FAIL**: 모델 화면에 `mock-stream (test)`에 포커스가 간 채로 멈췄다(`tests/m4/out/mock.png`). oMLX 발견 때문에 목록이 늦게 채워지고, 480f 고정 시점의 A가 먼저 들어간다. M5 보고서에 적힌 것과 같은 타이밍 문제다. 코드를 고치지 않고 재실행해서 PASS했다(4/4/4, STREAM_APPEND 569 / 5,434 B, STOP 1, `◼ stopped` 1, PC 입력 4).

## 편차

- KANJI_QUERY 0x34 / CANDIDATES 0x35 / COMMIT 0x36 / **CANCEL 0x37**: §8 표에 CANCEL이 없어서 0x37로 정했다.
- CONV_ITEM 끝에 모델 이름 str8을 덧붙였다. 앞부분 형식은 그대로다.
- CAPS_ACK에 `[wrap_mode, rewrap, ime_ja, ui_lang_hint]` 4바이트를 쓴다.
- 후보 시트 위치는 y70–144(OSK 키 영역 위)다. 스펙의 좌표와 다르다. 입력란 미리보기와 헤더를 함께 보이기 위해서다.
- 사전 빌드 때 뺀 항목: ROM 폰트에 없는 글자를 포함한 표기 2,984개, 5자 이상의 가타카나 전용 읽기 169,660개, 17자 이상 읽기. 25 MB 예산을 맞추기 위해서다.
- 같은 페이지에 같은 표기가 겹칠 수 있다. 예: の 페이지의 「の」(사전 후보)와 끝의 히라가나 칸. 기능 문제는 없지만 다듬을 과제로 남긴다.
- 오프라인 배너가 맨 위 로그 줄 일부를 덮는다(로그 뷰 오프셋 미조정).
- `ja_dict.bin`은 Tauri 번들에 아직 넣지 않았다(M7). 브리지는 `LBA_JA_DICT` → `<앱 데이터>/ja_dict.bin` → 저장소 `bridge/assets/ja_dict.bin` 순서로 찾는다. 없으면 kana_only로 동작한다.
- 에이전트 내부 토스트 일부(텍스트 도구 전환 안내 등)는 영어로 남아 있다.
- 기존 골든 17장이 의도대로 바뀌었다: 승인 시트 제목·버튼 현지화, 메뉴 5항목, かな 하단 ".,?" → 変換, Lang 카테고리에 Keyboards 행, 설정 카테고리 이름 현지화. `osk_typing` 씬은 ".,?" 시연을 123 레이어로 옮겼다.

## 위험

- 연접 행렬을 u8로 양자화해서 미묘한 순위 차이가 생길 수 있다(top-1 86 %).
- SRAM 설정 레코드(0x1000)는 실기에서 검증하지 않았다. 에뮬레이터와 테스트 빌드는 로드를 건너뛴다.
- 대화 파일은 사용자 로컬 데이터이고, 신뢰하지 않는 입력으로 처리한다. 크기 상한을 두고, 파싱에 실패하면 건너뛴다.

## 설치 항목

| 항목 | 버전 | 출처 |
|---|---|---|
| Rust crate `fst` | 0.4.7 | crates.io |
| Rust crate `unicode-normalization` | 0.1.26(의존 `tinyvec` 1.13.3) | crates.io |
| Mozc dictionary_oss(dictionary00–09, connection_single_column, id.def, README, evaluation.tsv, LICENSE) | commit ab464869f9730206a0d79a38490f25a7bc4d727f | raw.githubusercontent.com/google/mozc |
| Unicode Unihan.zip | UCD latest(2026-12 기준) | https://www.unicode.org/Public/UCD/latest/ucd/Unihan.zip |

받은 원본은 `tools/mozc-dict/`, `tools/unihan/`에 있고, SHA-256은 `tools/unihan/SHA256SUMS.txt`에 적었다. 두 폴더는 `.gitignore`에 넣었다. 커밋 대상인 생성물은 `bridge/assets/unihan_subst.tsv`(44,645 B)와 `tests/m6/ja_standard50.tsv`뿐이다. `ja_dict.bin`은 이미 무시 목록에 있다.
