### 4.5 에이전트 로그 (LOG 패널) + 도구 호출 카드

채팅 골격(§4.0)에 블록 타입을 더한 화면이다. 카드 내용은 전부 `CARD_UPSERT{call_id, tool, verb, arg, status, summary, preview}`에서 온다. ROM은 LINE 텍스트를 카드, 시트, 버튼으로 해석하지 않는다(줄 머리의 크롬 글리프는 Rust `wrap::neutralize`가 이미 무력화해서 보낸다).

**도구 카드 (접힘, 2행 24px)**
| 요소 | 위치 | 내용 |
|---|---|---|
| 좌측 탭 | x0–3, h24 | 앰버(idx 7) = 실행·승인 대기, del(11) = 오류·차단, ink-dim(4) = 완료·거부·건너뜀 |
| 본문 바탕 | x4–239 | paper-2(1) 채움 |
| 1행 글리프 | BG 타일 x7 (본문 레이어에 그려 함께 스크롤) | 도구 글리프 8×8: `◆` read/list/search, `±` write/edit, `$` run, `↗` fetch, `☰` todo |
| 1행 동사 | x18, ink-hi | `read` `list` `search` `write` `edit` `run` `fetch` |
| 1행 인자 | x50–196, 모노 | Rust가 카드용으로 말줄임한 `arg`(경로는 **카드에서만** 중간 말줄임 `src/…/lib.rs`). 승인 시트와 Diff는 전문 |
| 1행 상태 | x200–235 | 스피너+초(`◓ 6s`) / `ok` / `err` / `denied` / `wait` / `blocked` / `skip` |
| 2행 요약 | x18–231, ink-dim | 실측값만: `142 lines · 4.1KB · 12ms`, `exit 0 · 4.2s`, `+12 −3 in 1 file`, `Denied by you`, `blocked by policy: outside workspace`, `skipped: earlier call denied` |

- **OBJ 예산(실기 규칙)**: 정적 글리프는 BG 타일에 그린다. OBJ는 움직이는 것(스피너, 포커스 `>`, 홀드 바, 링크 점, 캐럿)에만 쓰며 이 화면 합계 ≤ 24개(OAM 128 중). 스피너는 보이는 카드에만 붙이고 화면 밖 카드의 스피너는 숨긴다. OAM은 섀도 버퍼를 VBlank ISR에서 DMA로 복사하고, 카드 리플로 중 BG 타일 갱신도 EWRAM 섀도에 그린 뒤 VBlank에 프레임당 예산(≤ 4KB) 단위로 VRAM에 올린다.
- **상태 → status 바이트 매핑**: 0 pending(`wait` 아님, 스피너 없이 `·`) / 1 running / 2 awaiting_approval(`wait`) / 3 ok / 4 error / 5 denied / 6 blocked / 7 skipped / 8 stopped(`◼`).
- **관대한 파싱 표시**: `CARD_UPSERT.flags.lenient=1`이면 2행 끝에 ink-dim `(parsed from text)`를 붙인다(텍스트 폴백 프로토콜의 펜스 JSON 경로, 첫 1회는 R0여도 표시).
- **펼침**: 모노 미리보기 최대 6행(`preview`, Rust가 ≤6행으로 잘라 보냄)을 2행 아래에 추가하고 마지막 줄에 `A full`. 실행 중인 `run` 카드는 접힌 상태에서도 최근 3줄 tail을 보여 준다(OUT_TAIL 기반, 15f마다 갱신).
- **그룹 카드**: 연속된 R0 read/list/search 카드 4개 이상은 `◆ Read 6 files`(검색이 섞이면 `◆ 6 lookups`) 한 장으로 접는다. 그룹 안 카드가 오류가 되면 그룹을 풀어 그 카드를 드러낸다.
- **작업 줄**: 로그 맨 아래 고정 (10,120,222,12). 스피너 OBJ x10 + `reading src/lib.rs · 6s`(ink-dim). 유휴면 행을 비우고 BODY가 10행 전부를 쓴다.
- **사고 카드**: 추론 스트림(ThinkingDelta)은 본문에 흘리지 않고 1행 카드 `thought for 9s`(ink-dim, 탭 없음)로 접는다. A로 펼치면 Rust가 레드액션한 앞 6행만 보여 준다.

```
LOG PLAN OUT qwen2.5-coder  tool 3 ◓ ●
========================================
›테스트 깨지는 거 고쳐줘
 먼저 실패한 테스트를 확인할게.
▌◆ read  src/…/parser.rs           ok
▌        142 lines · 4.1KB
▌$ run   cargo test -p core        ◓ 6s
▌  test parse_empty ... FAILED
▌± edit  src/parser.rs   +12 −3   wait
▌        awaiting approval
◐ running cargo test · 6s
----------------------------------------
› _
↑↓ item  A open  L/R pane  hold B stop
```

**조작**
- `↑↓`: 블록 단위 아이템 커서(뷰포트보다 큰 블록은 줄 단위로 먼저 스크롤). 포커스 카드는 테두리가 ink(5)로 바뀌고 거터 x2에 앰버 `>`가 붙는다.
- `A`: 펼치기/접기(4f 리플로). 펼친 카드에서 `A`(= `A full`)는 edit/write → Diff 읽기 전용(§4.8), run → OUT 패널(§4.9), 나머지 → 도구 상세 시트. `B`로 돌아오면 스크롤 위치와 포커스를 그대로 복원한다.
- `L/R`: LOG→PLAN→OUT 순환(즉시 전환, 탭 반전 2f). 보지 않는 패널에 변화가 있으면 탭 오른쪽 위에 2×2 앰버 점.
- `START`(OSK 닫힘): 조향 메시지 입력을 위해 OSK를 연다(PC 입력 모드면 입력줄 포커스). OSK 안의 `START`는 전송이며, 전송 후 OSK는 닫힌다. **초안이 빈 상태의 `START`는 아무것도 보내지 않고 OSK를 닫는다**(OSK에는 A/B/L/R/SELECT/START가 모두 묶여 있으므로 이것이 OSK를 빠져나오는 유일한 버튼 경로다). 실행 중 보낸 메시지는 `◌`로 큐잉되고 Rust가 다음 step 경계에 주입한다.
- `SELECT`(OSK 닫힘): Start 메뉴(§4.14). OSK가 열려 있으면 SELECT는 레이어 순환이다.
- `B` 45f 홀드(OSK 닫힘): `INTERRUPT{soft}`. 현재 도구가 끝나면 멈추고 Rust가 `◼ interrupted at step 4` 시스템 줄을 보낸다. 홀드 바는 §4.10. **OSK가 열려 있는 동안 B는 백스페이스이므로, 인터럽트하려면 먼저 OSK를 닫는다**(초안을 비우거나 보낸 뒤 `START` → `B` 홀드 또는 `SELECT` → `Stop agent`). 데스크톱 PC 입력 모드에서는 Esc 45f 홀드가 B 홀드와 같다(콘솔 키 매핑).
- 카드 상태 변화는 상태 스프라이트와 요약 행만 다시 그린다. 오류/차단일 때만 탭이 del로 2f 깜빡인다.

**도구 상세 시트** (BG1 전체 화면, 공통 골격)
- STATUS: `◆ read  ok`.
- BODY: 인자 key/value 1~3행(키 ink-dim x10 w40, 값 x54–231, 줄바꿈, 자르지 않음) → 1px rule → 결과 미리보기(모노 10px 피치, `PAGE_REQ{kind=file|out, id=call_id}`로 페이징, 스크롤 가능).
- DETAIL: `step 3 · 0.4s · 1.2KB`. HINT: `B back  ↑↓ scroll  ←→ pan  SEL→desktop`.
- 잘린 줄은 x234에 `→`. `SELECT`는 데스크톱 Inspector 창에서 해당 call을 연다(ROM은 요청만 보냄). Inspector는 읽기 전용이며 허용/거부 컨트롤을 두지 않는다(승인은 콘솔에서만).
- **BG1 타일 예산**: 전체 화면 BG1 오버레이(이 시트, §4.8 Diff)는 30×20 = 600타일(4bpp 19.2KB)을 다 쓰므로 BG1 오버레이는 한 번에 하나만 존재한다. 새 오버레이가 열리면 이전 것은 닫히고(상태는 EWRAM에 보존) 닫힐 때 다시 그린다. 승인 시트(30×15 = 450타일)도 같은 규칙.

### 4.6 PLAN / Todo 패널

`PLAN_UPDATE{goal, items[id, state, text]}`를 그대로 그린다. 글리프는 Rust 상태에서 결정된다(`⏸`는 그 항목에 승인 대기가 있을 때 Rust가 보낸 state).

| 영역 | (x,y,w,h) | 내용 |
|---|---|---|
| STATUS | (0,0,240,12) | 패널 탭(PLAN 활성), 상태 칩 `3/7` |
| 진행 바 | (10,13,222,2) | rule 트랙 + 앰버 채움(done+skipped / total) |
| GOAL | (10,17,222,24) | ink-dim `goal` + 목표 2행(넘치면 말줄임, `A`로 전체 보기) |
| 목록 | (0,42,240,90) | 12px × 7행+½. 글리프 x2, 텍스트 x14–222, 진행 스피너 x226 |
| DETAIL | (0,133,240,13) | 현재 항목의 최근 도구 활동 `± edit src/parser.rs  (wait)` |
| HINT | (0,146,240,14) | `A steps  L/R pane  SEL pause  hold B stop`(Galmuri7 240px 빌드 검사 대상; 넘치면 `hold B stop`을 뺀다) |

| state | 글리프 | 텍스트 색 |
|---|---|---|
| done | `✓` ink-dim | ink-dim(취소선 없음) |
| in_progress | `▸` 앰버 + 스피너 x226 | ink-hi |
| pending | `·` ink | ink |
| failed | `✕` del | ink |
| skipped | `–` ink-dim | ink-dim |
| blocked_on_approval | `⏸` 앰버 | ink-hi |

```
LOG PLAN OUT                 3/7    ●
[██████████░░░░░░░░░░░░░░░░░░░░░░░░░░░]
goal 테스트가 전부 통과하게 parse() 수정
✓ 실패 테스트 재현 (cargo test)
✓ src/lib.rs parse() 읽기
✓ 원인: 루프 내부 Vec 할당
▸ parse() 수정                     ⏸
· cargo test 재실행
· clippy 경고 확인
----------------------------------------
± edit src/parser.rs  (wait)
A steps  L/R pane  SEL pause
```

**조작**
- `↑↓`: 포커스. 포커스 행은 아코디언으로 펼쳐 전체 텍스트와 `2 tool calls · 14s`를 보여 준다. `A`: 그 단계의 첫 블록으로 LOG를 점프.
- `SELECT`: `PAUSE{on/off}`(칩 `paused`). Rust는 다음 step 경계에서 멈추고, 실행 중인 명령은 계속 돈다. PLAN 패널에서는 SELECT가 PAUSE이므로 Start 메뉴는 `L/R`로 LOG에 돌아가서 연다.
- `PLAN_UPDATE` 수신 시 변경된 행 글리프가 앰버로 8f 1회 깜빡인다. 새로 완료된 항목은 체크가 8f on/off 2회. 재정렬 애니메이션 없음.
- 3초 동안 사용자가 포커스를 움직이지 않았으면 진행 항목이 보이도록 자동 스크롤(6f).
- 오류: 진행 항목 `✕` + 에이전트 일시정지. `A` → 1행 선택 `Retry step / Skip / Stop` → `AGENT_CONTROL{retry(err_id)}` / `AGENT_CONTROL{skip(step_id)}`(Rust가 모델에 "사용자가 이 단계를 건너뜀" 도구 결과로 전달; 자유 텍스트 조향으로 흉내 내지 않는다) / `STOP`.
- **Plan 모드**: Rust가 계획 완성(`STATE_SYNC.plan_ready`)을 알리면 DETAIL이 `Plan ready — ST run it  B keep planning`(앰버)으로 바뀐다. `START` → 확인 1행 `Run this plan in Agent mode? A yes B no`(18f 잠금 + fresh edge A) → `AGENT_CONTROL{approve_plan(plan_hash)}`(Rust는 `STATE_SYNC`로 보낸 계획 해시와 일치할 때만 수락). Rust가 Agent로 전환하고 계속한다(쓰기/실행은 여전히 개별 승인).
- Plan 모드에서 todo 없이 끝나면 Rust가 보낸 `No plan produced — A retry  B chat`을 DETAIL에 표시.
- 빈 상태: `No plan yet — the agent writes one for multi-step tasks.`

### 4.7 승인 프롬프트

`APPROVAL_REQ` 메시지 타입으로만 그려진다. 다른 어떤 경로(LINE, STREAM_APPEND, CARD_UPSERT)도 이 시트를 열지 않는다. 승인 요청은 OSK, Diff 읽기 전용, Start 메뉴, 설정보다 우선한다: ROM은 열린 오버레이를 닫고(OSK 초안 유지) 시트를 띄우며 `FOCUS_MODE{approval}`를 보낸다.

BG1 하단 시트, WIN1 바깥은 BLDY 8로 디밍.

| 영역 | (x,y,w,h) | 내용 |
|---|---|---|
| SHEET | (0,40,240,120) | paper-2. 상단 rule y40(2px)은 위험색: 앰버 = R1/R2, del = R3 또는 `kind=run` |
| TITLE | (6,42,228,12) | 태그 필 x6 w36: `[WRITE]` `[EDIT]` `[RUN]` `[FETCH]` `[READ]`(read_sensitive), R3면 필 바탕 del. 질문 x46 ink-hi: `Write this file?` / `Edit this file?` / `Run this command?` / `Fetch this URL?` / `Read this file?`. 큐 `1/3` 우측 끝 x234 |
| TARGET | (6,56,228,12×n) | **전체 경로, 명령 첫 줄, URL을 줄바꿈해서 표시하고 자르지 않는다.** 길어지면 PAYLOAD 행이 줄어들고, 3행을 넘으면 PAYLOAD는 0행 + `SEL view full`로 대체 |
| PAYLOAD | (6,69,228,42) | paper(0) 인셋, 모노 10px × 4행. run은 `$ …` 전문 줄바꿈, edit는 add-bg/del-bg 틴트 diff 4줄, write는 새 파일 첫 4줄, fetch는 정규화 URL(punycode) + `GET · no cookies`. 넘치면 `↑↓` 내부 스크롤과 우하단 `more ↓` |
| FACTS | (6,113,228,22) | 2행 ink-dim. 1행: `+12 −3 · 2 hunks · in workspace · net: no`. 2행: 위험/플래그(아래 표). 대기 승인이 더 있으면 끝에 `+1 more` |
| BUTTONS | (6,137,228,12) | `[A Allow]` x6 w64, `[B Deny]` x74 w56, `[R hold: <scope>]` x134 w100. 아래 y149–150 홀드 채움 바(2px 앰버) |
| HINT | (0,151,240,9) | Galmuri7 `SEL full  L ask why` |

- **표시 무결성(프롬프트 인젝션 대비)**: 승인 대상(TARGET/PAYLOAD/전체 보기)에는 Rust의 표시용 글리프 치환(`〓`, 가나 대체)을 적용하지 않는다. 폰트에 없는 문자, 제어 문자, 제로폭·양방향 서식 문자(U+200B–200F, U+202A–202E, U+2066–2069, U+FEFF 등), 혼동 가능한 비ASCII 문자는 Rust가 `⟨U+202E⟩` 형식의 보이는 이스케이프로 바꿔 보내고 FACTS에 `hidden chars`(del) 플래그를 켠다. 이 경우 Rust는 scope를 주지 않는다(R 비활성). `content_hash`는 이스케이프 전 원본 바이트 기준이다.

**FACTS 2행 우선순위**(한 행에 넘치면 앞에서부터 채우고 나머지는 `SEL full`에서 표시)
| 조건 | 문구 | 색 |
|---|---|---|
| risk=3 | `RISK HIGH: <reasons>` (예: `delete, outside workspace`) | del |
| flags.src_tainted | `src: web` | 앰버 |
| flags.protected | `protected file` | 앰버 |
| flags.outside_ws | `outside workspace` | del |
| flags.truncated | `truncated — SEL to view all` | 앰버 |
| flags.hidden_chars | `hidden chars` | del |
| kind=run | `runs as you · not sandboxed` | ink-dim |

```
(dimmed log)
(dimmed log)
▀▀▀▀▀▀▀▀▀▀▀▀▀▀ risk rule ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
[EDIT] Edit this file?              1/2
src/parser/lib.rs
┌──────────────────────────────────────┐
│ 41  let mut out = Vec::new();        │
│-42  for t in toks {                  │
│+42  let mut buf = Vec::with_capacity │
└──────────────────────────────────────┘
+12 −3 · 2 hunks · in workspace
[A Allow] [B Deny] [R hold: edit src/**]
SEL full  L ask why
```

**R(ALWAYS) 버튼**
- 라벨은 `APPROVAL_REQ.scope` 문자열 그대로(`edit src/**`, `run cargo test`, `fetch https://docs.rs`). ROM은 범위를 만들거나 넓히지 않는다. 100px에 넘치면 중간 말줄임하고 `SEL full`에 전문을 보인다.
- scope가 빈 문자열이면 R은 비활성: 라벨 `[R —]` ink-dim + 가운데 1px 취소선. Rust는 R3, BLOCKED, 워크스페이스 밖, 보호 경로, 오염 상태의 R2, 복합 명령에 scope를 주지 않는다.

**위험도별 결정 문법** (에이전트 런타임 §8.1과 일치)
| risk | A | R | B | 보내는 decision |
|---|---|---|---|---|
| R1 WRITE | 새로 누른 A 1회 | 45f 홀드(scope 있을 때) | 즉시 | A→1 allow, R→2 always, B→0 deny |
| R2 EXEC/NET/민감 읽기/보호 쓰기 | 1회. `truncated`면 전체 보기를 끝까지 넘긴 뒤에만 활성(그 전 라벨 `[A view first]` ink-dim) | 45f 홀드(scope 있을 때) | 즉시 | 1 / 2 / 0 |
| R3 HIGH | **30f 홀드**(A 버튼 안 채움 바, 일찍 떼면 6f에 복귀), `truncated`면 전체 보기 후에만 | 항상 비활성 | 즉시 | A홀드→3 allow_held, B→0 |

- 시트 안의 홀드 바는 해당 버튼 바로 아래 y149–150(R: x134–233, R3의 A: x6–69)에 그린다. §4.10의 공통 홀드 바 위치(88,130)는 시트가 없는 화면의 B 홀드 전용이다.
- "B 즉시"는 18f 잠금을 받지 않는다는 뜻이다. 다만 시트가 열릴 때 이미 눌려 있던 B(예: OSK에서 ⌫ 연타·홀드 중)는 A/R과 똑같이 배출되며, 시트 등장 이후의 새 B 엣지만 거부로 인정한다.

**상태기계**: `receiving → locked → armed → resolved`
1. **receiving**: `APPROVAL_REQ` 수신 직후. `body_parts`개의 `APPROVAL_BODY{req_id, part, last}`를 모두 받을 때까지 TARGET/PAYLOAD 자리에 `–` 자리표시, A/R 라벨 ink-dim. ROM은 받은 BODY 텍스트를 순서대로 이어 붙인 바이트열에 CRC-16/CCITT-FALSE를 누적한다(`body_crc`). BODY 누락으로 2초가 지나면 같은 req_id로 `PAGE_REQ{kind=approval_full, offset}`를 다시 요청한다(최대 3회, 그래도 못 받으면 B와 같은 거부 `decision 0`을 보내고 카드 `denied (incomplete)`). receiving 중에는 A/R이 어떤 경우에도 결정을 만들지 않는다.
2. **locked (18f)**: 마지막 BODY 수신 프레임부터 18f. 시트가 열릴 때 눌려 있던 버튼은 배출(그 버튼의 다음 release까지 무시). 라벨 ink-dim. 이 18f는 Rust의 300ms 최소 지연 검사와 대응한다.
3. **armed**: A/R은 **잠금 해제 이후 새로 눌린 엣지만** 인정. B는 receiving/locked 중에도 즉시 거부. `START`는 아무 동작 없음(실수 전송 방지). 타임아웃 자동 결정 없음.
4. **resolved**: `APPROVAL{req_id, content_hash, decision, viewed_full, body_crc}` 송신. A면 필 4f 반전 → 시트 4f 닫힘 → 카드가 스피너로. B면 카드 요약 `Denied by you`, 탭 ink-dim. R이면 토스트 `Auto-allow: edit in src/**`.
   - `viewed_full`은 이번 req에서 전체 페이저(§4.8 또는 명령/URL 페이저)의 마지막 행이 한 번이라도 화면에 그려졌으면 1.
   - Rust가 검증에 실패한 결정은 무시되고 같은 내용이 새 req_id로 다시 온다. ROM은 이전 req를 버리고 새 시트를 같은 규칙(receiving부터)으로 연다. 같은 도구 호출에 대한 재발행은 Rust가 2회로 제한하고, 그 뒤는 거부로 닫고 오류 카드 `approval failed verification`을 낸다(무한 재발행 금지).
   - **재전송·재생 방지(Rust 집행)**: Rust는 현재 epoch에서 현재 열려 있는 req_id 하나에 대해서만, 단 한 번 결정을 받는다. 닫힌 req_id, 이전 epoch, `content_hash`/`body_crc` 불일치, Rust가 마지막 BODY를 보낸 뒤 300ms 이전에 도착한 APPROVAL은 모두 거부로 처리한다. 세이브 스테이트로 "무장된 시트"를 되살려 A를 눌러도 req가 이미 닫혀 있으므로 효과가 없다.

**연출과 알림**
- 등장: BLDY 0→8과 시트 8px 상승을 6f(ease-out LUT 3,2,1,1,1,0). 승인 차임 1회(Sound ≥ Quiet), 10초 미응답이면 1회 더. 상태 칩 `wait`(앰버 30f 깜빡임), 데스크톱 LED 앰버(Rust 측 알림).
- 큐: 승인은 한 번에 하나, FIFO. 결정 후 다음 REQ가 오면 시트를 닫지 않고 내용만 교체(4f 크로스 디졸브 없이 즉시), 잠금 18f는 매번 새로 적용.
- `SELECT`: 전체 보기. edit/write → Diff(§4.8, 승인 모드), run/fetch/read → 명령/URL/경로 전문 페이저(BODY 13행 모노, `PAGE_REQ{kind=approval_full, id=req_id}`). 거기서 `B`로 돌아오면 재애니메이션 없이 즉시 시트를 다시 그리고 18f 잠금을 다시 건다.
- `L`: `AGENT_CONTROL{ask_why(req_id)}`. 시트 유지, 토스트 `Asked the agent why`. 답은 결정 이후 조향 메시지로 처리된다.
- **링크 끊김/epoch 변경/STOP**: 시트를 즉시 닫고 카드 `denied (link lost)` / `denied (stopped)`. 판정 기준은 양쪽이 같다: **유효 프레임(CRC 통과) 2초 무수신**이면 ROM은 시트를 거부로 닫고, Rust도 link_down 2초에 거부로 닫는다(일반 오프라인 판정 5초(§4.12)보다 짧다). 재연결 후 같은 작업이 필요하면 새 req_id로 다시 온다.
- **합성 입력 차단(Rust/Tauri 집행)**: 승인 시트가 열려 있는 동안 데스크톱 앱은 OS가 주입 표시를 붙인 키 입력(Win32 저수준 훅의 `LLKHF_INJECTED`, WebView의 `isTrusted=false`)과 mGBA 스크립트/매크로/터보 입력을 콘솔 키로 넘기지 않는다. 에이전트가 실행한 프로세스가 `SendInput`으로 자기 승인을 누르는 경로를 막기 위해서다. 이런 입력이 감지되면 Rust는 현재 req를 거부로 닫고 `TOAST: synthetic input detected`를 보낸다. ROM은 시트를 닫고 카드 `denied (synthetic input)`로 표시하며, 같은 작업은 새 req_id로만 다시 올 수 있다.
- 에뮬레이터 세이브 스테이트 로드는 RAM 안의 epoch까지 되돌리므로 ROM 쪽 epoch만으로는 감지되지 않는다. Rust는 코어의 상태 로드 콜백을 epoch 변경으로 취급해(대기 승인 거부, 일시정지, `RESYNC` → `STATE_SYNC`) 같은 경로로 처리한다.
- ROM은 정책을 판단하지 않는다. 경로 정규화, 심링크/하드링크 탈출, 해시 바인딩은 Rust가 독립적으로 집행하므로 ROM 오동작이 정책을 약화시키지 않는다.

### 4.8 Diff 미리보기 (전체 화면 스크롤)

| 영역 | (x,y,w,h) | 내용 |
|---|---|---|
| STATUS | (0,0,240,12) | `± src/parser.rs`(중간 말줄임) x2, `+12 −3`(add/del 색) x150, `hunk 1/2` 우측 |
| BODY | (0,12,240,130) | 모노 10px 피치 × 13행 |
| 줄번호 | x0–17 | Galmuri7 ink-dim 3자리(1000 이상은 마지막 3자리 + 헝크 헤더에 전체) |
| 부호 | x18–23 | `+` add(9), `−` del(11), 공백 문맥, 연속행 `↳` |
| 코드 | x24–233 | 열 수 = `floor(210 / CW)`(CW = 모노 셀 폭, Galmuri Mono7 5px → 42열, Mono9 6px → 35열; 폰트 측정 후 확정) |
| 행 바탕 | — | add 행 add-bg(10), del 행 del-bg(12), 문맥 행 글자색 code-dim(14), 헝크 헤더 `@@ -40,7 +40,9 @@ fn parse` rule(3) 바탕 |
| 잘림 표시 | x234 | `→` |
| 팬 표시 | (0,142,240,1) | 1px 트랙 + ink 세그먼트(긴 줄이 있을 때만) |
| HINT | (0,146,240,14) | 승인에서 연 경우 `A allow  B back  L/R hunk  ←→ pan`, 카드에서 연 경우 `B back  L/R hunk  ←→ pan  SEL wrap` |

```
± src/parser.rs        +12 −3  hunk 1/2
@@ -40,7 +40,9 @@ fn parse
 40  pub fn parse(toks:&[Tok]) {
 41    let mut out = Vec::new();
-42    for t in toks {
-43      let buf = Vec::new();
+42    let mut buf = Vec::with_capaci  →
+43    for t in toks {
+44      buf.clear();
 45      out.push(step(t, &mut buf));
----------------------------------------
A allow  B back  L/R hunk  ←→ pan
```

**조작**
- `↑↓`: 1행(10px를 3f, 5,3,2). 홀드 15f 후 3f 간격.
- `L/R`: 헝크 점프(6f in-out, 헤더를 맨 위에 스냅). `←→`: 8열 팬(줄번호/부호 고정, 모든 행이 같은 팬값 공유). `SELECT`: 소프트랩 토글. `SELECT+↑`: 전체 경로를 STATUS 아래 2행으로 펼침. 첫 행에서 `↑`: 여러 파일이면 파일 목록.
- 승인 모드의 `A`는 1회 허용(decision 1)이다. 진입 시 18f 잠금, R3면 30f 홀드(decision 3), `truncated`면 마지막 행 도달 전까지 `A view first`. **ALWAYS(R)는 시트에서만** 가능하다.
- 소스는 **동결된 ApprovalSubject**(승인 모드) 또는 실행 기록(카드 모드)뿐이다.
- 페이징: `PAGE_REQ{kind=diff, id, offset=(hunk<<16 | row_off), rows=26}` → `DIFF_PAGE`. 2뷰포트(26행)를 캐시하고(EWRAM, 26행 × 160B ≈ 4KB), 아직 오지 않은 행은 `–` 자리표시. 탭은 2칸으로 전개한다. **카드 모드**에서는 Rust가 한 줄을 160열로 미리 자른다(`→` 표시). **승인 모드**에서는 어떤 바이트도 숨기지 않는다: 160열을 넘는 줄은 Rust가 `↳` 연속행으로 나눠 보내고 소프트랩이 강제로 켜진다(SELECT 토글 비활성). 표시 무결성 규칙(§4.7)이 그대로 적용된다.
- 새 파일은 전부 `+`. 삭제는 `− whole file (N lines)` 한 줄. Rust가 `too_large`(512행 초과)를 표시하면 카드 모드는 `diff too large — review on desktop` + `SELECT`로 Inspector에 보내기. **승인 모드에서는 A가 `viewed_full` 이후에만 활성**이다: Rust는 전체 diff를 페이지로 보내고(상한 없음, 페이징으로만 전송), FACTS에 `truncated`, risk는 최소 R2, scope는 비운다(R 비활성). 콘솔에서 끝까지 넘겨 볼 수 없을 만큼 크다고 판단되는 변경(기본 4,096행 초과)은 Rust가 승인 요청 자체를 만들지 않고 `blocked: change too large to review on console` 카드로 끝내며 모델에게 더 작은 단위로 나누라고 돌려준다.

### 4.9 명령 출력 tail (OUT 패널)

| 영역 | (x,y,w,h) | 내용 |
|---|---|---|
| STATUS | (0,0,240,12) | 패널 탭(OUT 활성). 칩 `$ 12s ◐` / `exit 0`(ink) / `exit 101`(del + `✕`) / `killed`(del) |
| CMD | (0,12,240,10) | `$ cargo test --lib` 모노 앰버. 넘치면 2행(BODY가 10px 밀림) |
| BODY | (0,22,240,110) | 모노 10px × 11행, 텍스트 x9–231. stdout ink, stderr stderr(13). `CAPS.code_cols`(= floor(222/CW): Mono7 5px → 44열, Mono9 6px → 37열) 초과는 `↳` 하드랩. 생략 줄 `… 340 lines skipped (full log on desktop)`(Rust가 보낸 실제 개수) |
| DETAIL | (0,133,240,13) | 따라가는 중 `follow ●`(앰버), 멈춤 `paused ↓ 14 new` |
| HINT | (0,146,240,14) | `↑ pause  L/R pane  SEL cmd  hold B kill` |

- 데이터: `OUT_TAIL{cmd_id, stream, lines, exit}`. ANSI는 Rust가 `normal/dim/ok/err` 4개 스타일 태그로 바꿔 보낸다(ROM은 이스케이프를 해석하지 않음). Rust는 2Hz, 초당 최대 20–30줄로 스로틀하고 전문은 세션 파일에 둔다.
- ROM 링 버퍼 200줄(줄당 최대 160B, 줄바꿈 전 원문, EWRAM 32KB 고정 할당).
- **비밀 마스킹**: OUT_TAIL, 카드 preview, 오류 상세 등 ROM으로 가는 모든 문자열은 Rust `wrap`의 redact 단계를 거친다. 저장된 프로바이더 키 값과 환경 변수 중 이름이 `*KEY*`/`*TOKEN*`/`*SECRET*`/`*PASSWORD*`인 값은 `••••`로 바뀐다(ROM RAM은 세이브 스테이트로 디스크에 남을 수 있기 때문).

```
LOG PLAN OUT  $ 12s ◐                ●
$ cargo test --lib
   Compiling demo v0.1.0
    Finished test [unoptimized] 3.1s
running 14 tests
test parse::empty ... ok
test parse::nested ... FAILED
thread 'main' panicked at src/lib.rs:44
  left: 3, right: 4
----------------------------------------
follow ●
↑ pause  L/R pane  SEL cmd  hold B kill
```

**조작**
- 따라가는 동안 새 줄은 즉시 밀어 올린다(이징 없음). `↑`로 멈추고 `↑↓` 스크롤. 링 상단을 넘으면 `PAGE_REQ{kind=out, id=cmd_id, offset}`. 끝에서 `↓`면 다시 따라간다.
- `←→`: 6열 팬. `SELECT`: 이 세션의 명령 목록(최신순)에서 선택.
- `B` 45f 홀드: `INTERRUPT{kill}`. Rust가 Job Object를 즉시 종료(`TerminateJobObject`, 프로세스 트리 전체; Job은 `KILL_ON_JOB_CLOSE`로 만들고 `BREAKAWAY_OK`/`SILENT_BREAKAWAY_OK`는 켜지 않는다. 단, Job 밖 서비스에 위임된 작업(예: 작업 스케줄러 등록, DCOM이 띄운 COM 서버, 서비스, WMI `Win32_Process.Create`)은 잡히지 않으므로 이것은 정리 수단이지 샌드박스가 아니다)하고 결과 `stopped by user (process tree killed)`를 모델에 돌려준다. 칩 `killed`. 별도 SIGINT 단계는 두지 않는다(백그라운드 프로세스를 남기지 않는 Job 모델과 일치).
- 짧은 `B`: 패널을 LOG로 돌릴 뿐 프로세스는 건드리지 않는다.
- 종료하면 칩이 즉시 바뀌고 소리(exit 0 상승, 비0 하강), LOG 카드 요약이 `exit N · 4.2s`로 동기화된다.
- 빈 상태: `No command running. Shell output appears here.`

### 4.10 실행 / 진행 상태 (별도 화면 없음)

`STATUS{state, step k/n, elapsed_s, ctx_pct(+estimated), tok/s}`와 하트비트로만 그린다.

- **상태 칩**(x166–213): `think`(스피너+초) / `tool N`(Rust가 보낸 실제 step 번호) / `wait`(앰버 30f 깜빡임, 승인 대기) / `paused` / `done`(180f 후 사라짐) / `error`(del) / `offline`(중공 점).
- **ctx 표시**: 칩이 비어 있을 때만 칩 자리에 `ctx 62%`. `estimated` 비트가 켜져 있으면 `ctx ~62%`. 85% 이상 앰버, 95% 이상 del.
- **tok/s**: Rust가 실측값을 보낼 때만 `24t/s`. 값이 없으면 표시하지 않는다.
- **진행 스트립** (0,10,240,2): n을 알면 k/n 비율 앰버 채움. 모르면 16px 세그먼트가 2px/f로 이동, Motion=Reduced면 정적 점선(2px on/2px off).
- **thinking 행**: 첫 토큰 전에 BODY 마지막 행 `◐ thinking 4s`(ink-dim).
- **장기 대기**
  - PONG(1초 하트비트)은 오는데 토큰 없이 20초: 작업 줄에 `still waiting on model (local, 20s) · hold B stop`.
  - PONG 없이 5초: 스트림이나 도구가 진행 중이었으면 치명 시트 `Link lost mid-reply`(§4.11), 유휴였으면 세션 중 오프라인(§4.12) 배너. 링크 계층 워드는 정상 교환되는데(슬레이브 준비 신호·CRC 정상) PONG만 5초 없으면 브리지 프로세스 정지로 보고 치명 시트 `Bridge not responding`.
  - 하트비트 주체: ROM(마스터)이 1초마다 `PING`을 보내고 Rust가 `PONG`으로 답한다. 슬레이브는 클록을 낼 수 없으므로 Rust 쪽 데이터는 ROM이 폴링하는 전송에 실려서만 나간다. ROM은 유휴 중에도 최소 1회/프레임 폴링 전송을 시도하되, 각 전송은 슬레이브 준비 확인 → 시작 → 완료 IRQ 대기 순서를 지키고 완료 IRQ 없이 다음 워드를 쓰지 않는다.
- 경과 시간 텍스트는 1초에 한 번만 다시 그린다.
- **홀드 바**: OBJ 컴포넌트 하나(8×8 OBJ 8개, 64×8). 시트가 없는 화면의 B 인터럽트 45f는 (88,130), 승인 시트의 R ALWAYS 45f와 R3 A 30f는 §4.7의 버튼 아래 위치에 버튼 폭만큼(R 100px = 8×8 OBJ 13개, A 64px = 8개) 그린다. 채움 진행은 OBJ 타일 교체로만 하며 갱신은 VBlank 섀도 OAM 복사로 한다. 채움은 앰버, 일찍 떼면 6f에 0으로 복귀. 완료 프레임에 1회 클릭음.
- 실행 중 모델/모드 변경 요청은 Rust가 step 경계까지 보류한다. ROM은 Start 메뉴에서 바꾼 값을 칩 옆에 `→ chat`(ink-dim)으로 보여 주고 STATE_SYNC가 오면 지운다.

### 4.11 오류

**인라인 카드** (도구 카드와 같은 모양, del 탭, 24~36px)
- 1행: `✕` + 사람이 읽는 문장(`Model server stopped responding`), 우측 ink-dim 출처(`oMLX :8000`).
- 2행: 행동 `A retry  SEL switch model`.
- 펼치면 기술 정보 모노: `E:TIMEOUT POST /v1/chat/completions: connection refused`(Rust가 레드액션 후 전송).

| code | 조건(Rust 판정) | 1행 문장 | 행동 |
|---|---|---|---|
| `E:TIMEOUT` | 첫 토큰 없이 클라우드 30초 / 로컬 서버 120초(모델 콜드 로드 고려, 데스크톱 설정에서 조정) / 연결 실패 백오프 소진 | `Model server stopped responding` | `A retry  SEL switch model` |
| `E:STALL` | 스트림 15초 정지 | `Reply stalled` | `A retry  SEL switch model` |
| `E:CTX_FULL` | 압축 3단계 후에도 초과 | `Context is full` | `A summarize & continue` |
| `E:AUTH` | 401/403 | `Key rejected` | `check key in desktop settings`(키는 일부도 표시하지 않음) |
| `E:RATE` | 429 (`retry-after` 헤더가 있으면 그 값, 없으면 지수 백오프) | `Rate limited · retry in 12s` | `A retry now`(대기 시간이 끝나기 전에는 비활성) |
| `E:TOOL` | 툴 형식 오류 복구 예산 초과 | `Model can't call tools reliably` | `A continue without tools` |
| `E:PROVIDER` | 프로바이더 스트림 오류(Anthropic SSE `event: error`, 예: `overloaded_error`/529; OpenAI 호환 스트림의 `error` 객체; Ollama NDJSON의 `error` 필드), 5xx | `Provider error` | `A retry  SEL switch model` |
| `E:LINK` | 링크/epoch 사건 | `Link lost mid-reply` | 치명 시트로 승격 |

- `A` = `AGENT_CONTROL{retry(err_id)}`. Rust가 백오프하는 동안 카드 2행에 `retry 2/3`.
- 오류는 반드시 카드로 남긴다(토스트만 띄우지 않음). 상태 rule이 del로 2f 깜빡인다. 오류음은 최대 2초에 1회.
- 에이전트 재개는 마지막으로 커밋된 step 다음부터이며, **승인된 부수효과는 새 승인 없이 재실행하지 않는다.** `retry`는 모델 호출만 다시 하며, 실패한 도구 호출을 다시 실행해야 하면 새 req_id의 승인을 다시 받는다(R0 읽기 제외).
- CRC 오류는 UI 없이 재전송(링크 계층). 연속 3회면 `RESYNC`. 사용자에게는 보이지 않는다.

```
▌✕ Model server stopped responding
▌  oMLX :8000 · E:TIMEOUT
▌  A retry  SEL switch model
```

**치명 시트** (BG1 (8,36,224,88), del 상단 rule 2px, 바깥 BLDY 8)
- 제목 y40: `Link lost mid-reply` / `Bridge not responding` / `Bridge error` / `App update needed`.
- 본문 3행(y56/68/80): 무슨 일이 있었는지 / 무엇이 보존됐는지(`Reply kept up to the last line. Edits so far are on disk.`) / 다음에 할 일.
- 버튼 y108: `[A Reconnect] x14 w64` `[B Offline] x84 w56` `[ST Settings] x146 w72`.
- 승인 시트가 열려 있었다면 먼저 거부로 닫고(카드 `denied (link lost)`) 치명 시트를 연다.

### 4.12 오프라인

**부팅형** (브리지가 한 번도 응답하지 않음, 180f 무응답)
- 타이틀 레이아웃(§4.1)에 `link ○ no partner`, 나머지 행 `—`.
- 체크리스트 아래 (12,132,216,12): `Run inside the desktop app, or connect a link adapter.` + `retrying in 3…`.
- HINT: `A retry  ST drafts  SEL setup  B saved chats`.
- 실기 규칙: 슬레이브 준비 신호(SI low)가 타임아웃까지 한 번도 오지 않거나 전송해도 `0xFFFFFFFF`만 읽히면(풀업된 SI) `link ○ no cable`. 준비 신호와 유효 idle 워드는 오는데 PONG이 없으면 `link ● bridge ○`(어댑터/에뮬레이터 훅은 살아 있고 Rust 프로세스가 응답하지 않음). 두 판정 모두 마스터가 클록을 내기 전에 준비 신호를 확인하는 링크 계층 규칙(§1)에 따른다.

**세션 중** (끊긴 경우)
- 판정: 하트비트(PONG) 5초 없음. 상태 칩 `offline`, 링크 점 중공 `○`.
- 로그 상단 고정 배너 (0,12,240,12) ink-dim: `Bridge offline. Messages wait here until it is back.`
- 로그 스크롤과 입력은 그대로. 보낸 메시지는 거터 `◌`. START 힌트는 `queue`로 바뀐다.
- 에이전트는 계속하지 않는다: PLAN 진행 항목 DETAIL `paused: bridge offline`. 열려 있던 승인 시트는 오프라인 판정(5초)보다 먼저, 유효 프레임 2초 무수신 시점에 거부로 닫힌다(§4.7, Rust도 link_down 2초에 거부로 닫음).

```
CHAT qwen2.5-coder:7b     offline    ○
========================================
Bridge offline. Messages wait here.
›요약해줘
 ...
◌이어서 테스트 코드도
----------------------------------------
› _
A type  ST queue  SEL menu
```

**동작**
- 재시도: 처음 10초는 1초마다, 이후 5초마다 PING. 배너 끝에 카운트다운.
- 복구: MOSAIC 4→0(6f), 원래 화면 복귀, 토스트 `Reconnected`, `CAPS` 재송신 → `CAPS_ACK` → `STATE_SYNC`로 에이전트 상태 재동기화(에이전트는 일시정지 상태로 옴, 자동 재개 없음), 대기열 메시지를 순서대로 `SEND`(ACK마다 `◌` 제거), 끊겼던 스트림 블록에 `[interrupted]`.
- ROM 재부팅은 epoch가 바뀌므로 같은 경로(Rust: 대기 승인 거부, 일시정지, STATE_SYNC 재전송). 세이브 스테이트 로드는 RAM의 epoch를 되돌리므로 Rust가 코어의 상태 로드 콜백으로 감지해 같은 경로로 처리한다(§4.7). 실기에는 세이브 스테이트가 없다.
- 대기열 재전송은 중복 방지를 위해 메시지마다 ROM이 만든 `msg_id`(epoch + 순번)를 싣고, Rust는 이미 받은 `msg_id`를 무시한다(ACK 유실 후 재전송 시 이중 전송 방지).
- SRAM: 초안 최대 8개, 최근 채팅 제목 8개. 오프라인에서 읽기 전용으로 열람.

### 4.13 Settings-lite (기기)

- STATUS: `SETTINGS`.
- BODY: 12px 행. 라벨 ink x10, 값 우측 정렬 x226. 포커스 행 paper-3 채움 + 앰버 `◂ ▸`(한계값에서는 dim). 섹션 구분은 1px rule + 4px 간격.
- DETAIL: 포커스 항목 설명 1행(예: `Changes rows 10 → 12. History re-wraps.`).
- HINT: `←→ change  A open  B back`.

| 섹션 | 항목 | 값 | 링크 효과 |
|---|---|---|---|
| 표시 | Text size | `Compact 7 / Normal 9 / Large 11` | 새 `CAPS`(text_px, line_px, rows, code_cols) → Rust가 보이는 기록을 다시 줄바꿈해 재전송 |
| | UI language | `한국어 / English / 日本語` | `CAPS.ui_lang` |
| | Theme | `Graphite / Paper / Phosphor / High contrast` | — |
| | LCD gamma | `Emulator / GBA hardware` | — |
| | Typing speed | `Natural / Fast / Instant` | — |
| | Motion | `Full / Reduced` | — |
| | Sound | `Off / Quiet / All` | — |
| | Hints | `On / Off` | 새 `CAPS.rows` |
| 입력 | Key repeat | `Slow / Normal / Fast` | — |
| | Keyboard starts in | `EN / 한 / かな` | — |
| 에이전트 | Approvals | `Reads auto / Ask everything` | `CAPS.approvals_floor`. **더 엄격하게만** 바꿀 수 있다. 기기 값은 바닥값일 뿐이며 Rust는 `max(데스크톱 정책, CAPS 값)`으로 집행한다(ROM이 느슨한 값을 보내도 데스크톱 정책 아래로 내려가지 않음). 데스크톱 정책이 더 엄격하면 ink-dim `set on desktop`, 조작 불가 |
| | Session rules | `N` | `A` → `RULE_LIST` 목록(규칙당 1행: `edit src/**`, `run cargo test`) → 항목에서 `A` → `Revoke? A yes B no` → `RULE_REVOKE` |
| 데이터 | Clear this chat | (A 60f 홀드) | `AGENT_CONTROL{new_chat}` |
| | Bridge info | 읽기 전용 | 버전, 엔드포인트 수, 왕복 ms, 처리량, 워크스페이스 경로 |
| | Link test | `A` | 4KB 에코, `ok 4096B · 0.41s` |
| | About | `A` | ROM/프로토콜 버전, caps, 스크립트 비트마스크, `run_command runs as you — it is not a sandbox.`, ROM에 포함된 것의 고지: Galmuri OFL 1.1 · libtonc MIT · gba-link-connection MIT (mGBA MPL 2.0 고지는 ROM이 아니라 데스크톱 앱 About에 둔다) |

```
SETTINGS                             ●
Text size               ◂ Normal 9 ▸
UI language                  한국어
Theme                       Graphite
LCD gamma                   Emulator
Typing speed                 Natural
Motion                          Full
Sound                          Quiet
Hints                             On
Approvals                 Reads auto
----------------------------------------
Changes rows 10 → 12. History re-wraps.
←→ change  A open  B back
```

**동작**
- `←→`는 즉시 적용. 테마는 VBlank 팔레트 스왑(512B, ISR 안 DMA). 글자 크기는 BLDY 16(완전 페이드)까지 내린 뒤 EWRAM 섀도에 캔버스를 다시 그리고, VRAM에는 VBlank마다 예산 단위로 올린 다음 페이드인한다(페이드 중에도 VRAM 쓰기는 VBlank에서만).
- 저장 버튼 없음. 30f 무조작이면 SRAM에 기록(8비트 접근, 레코드에 버전 + CRC를 두어 기록 중 전원 차단 시 이전 값으로 복구).
- 키, 엔드포인트, 워크스페이스, 정책 완화는 ROM에 없다. `More in desktop app`으로 안내한다.

### 4.14 Start(전역) 메뉴 시트

- 채팅/로그에서 OSK가 닫혀 있을 때 `SELECT`로 BG1 시트 (0,76,240,84)가 열린다(`START`는 §4.5대로 입력/OSK 열기에 고정; OSK가 열려 있으면 빈 초안에서 `START`로 OSK를 닫은 뒤 연다). 로그는 BLDY 8 디밍. 12px 행 × 7(넘치면 스크롤), 포커스 행 paper-3 + 앰버 `▸`.
- `↑↓` 이동, `A` 실행, `B` 닫기. 열림 6f, 닫힘 4f. 승인 요청이 오면 메뉴는 즉시 닫힌다.

| 항목 | 표시 조건 | 동작 |
|---|---|---|
| `Mode: Chat / Agent / Agent-Edit / Plan` | 항상(`←→`로 값 변경, `A` 확정) | `SELECT_MODEL{model_idx, mode}`. 워크스페이스 미설정(`CAPS_ACK.workspace_set=0`)이면 Agent 계열 선택 시 `Set a workspace on desktop` 후 Chat 유지. Agent-Edit는 정책 완화이므로 데스크톱 정책이 허용(`CAPS_ACK.edit_mode_allowed=1`)할 때만 선택 가능하고, 아니면 ink-dim `set on desktop`. 선택 시 확인 1행 `Edits in workspace apply without asking. A ok B no`(18f 잠금 + fresh edge). Agent-Edit에서도 워크스페이스 밖, 보호 경로, 오염(`src: web`) 상태의 쓰기, 삭제, run/fetch는 여전히 콘솔 승인을 받는다. 도구 미지원 모델이면 DETAIL `no tool calling — agent will be chat only` |
| `New chat` | 항상 | `AGENT_CONTROL{new_chat}`. 세션 ALWAYS 규칙도 사라짐을 1행으로 확인 |
| `Models` | 항상 | 모델 선택 화면(§4.2) |
| `Plan` | Agent 계열 | PLAN 패널로 |
| `Undo last step` | 마지막 step에 파일 변경이 있을 때 | 확인 시트 `Revert files from step 4? Commands can't be undone. A yes B no` → `AGENT_CONTROL{undo_last}` |
| `Compact context` | Agent 계열, ctx ≥ 50% | `AGENT_CONTROL{compact}` |
| `Stop agent` | 실행 중 | 확인 1행 `Stop agent? A yes B no` → `STOP`(kill: 스트림 취소 + Job 종료). `B` 홀드(soft)와 달리 즉시 멈춘다 |
| `Session rules` | 규칙 ≥ 1 | Settings-lite의 규칙 목록과 같은 화면 |
| `Send to desktop` | 항상 | 현재 블록/카드를 Inspector에서 열기(읽기 전용, 승인 컨트롤 없음) |
| `Settings` | 항상 | §4.13 |
| `About` | 항상 | Settings-lite About |

#### 4.14.1 대화 목록 (Chats)

- 메뉴의 `Chats`(대화 목록)는 창 (6,18,228,124)에 `+ 새 대화`와 `CONV_ITEM` 행(제목, 마지막 모델, 현재 대화 = 호박색 바 + `현재` 칩)을 14px 행 × 7로 보여 준다. `↑↓` 이동, `A` 열기(`CONV_OPEN`), `B` 메뉴로. 하단 바: `A 열기  START 관리  ↑↓ 이동  B 뒤로`.
- 항목에서 `START` 또는 `R`: 작은 동작 메뉴 `열기 / 이름 바꾸기 / 삭제`(삭제는 빨강). `↑↓` 이동, `A` 선택, `B`/`START`/`R` 목록으로. `+ 새 대화` 행에서는 buzz. 진행 중인 턴이 있으면 현재 대화의 이름 바꾸기·삭제는 `Stop the agent first`.
- 이름 바꾸기: OSK가 현재 제목으로 채워진 채 열린다(EN/한/かな/123, 한자 변환 포함). 최대 24 코드포인트, 카운터는 `n/24`. `↵` 키나 `START`로 확정 → `CONV_RENAME`, `B`는 취소(지우기는 OSK의 `⌫` 키). 비어 있으면 buzz. 채팅 입력 초안은 그동안 따로 보관했다가 되돌린다. 승인 요청이 오면 이름 바꾸기는 취소된다.
- 삭제: 확인 시트 `대화 삭제?`(제목 + `이 대화를 삭제할까요? 기록도 지워집니다.`). HIGH 승인과 같은 방식으로 시트에서 새로 누른 `A`를 30f 누르고 있어야 한다(버튼 아래 빨간 진행 막대). 일찍 떼면 buzz, `B`는 취소. 확정되면 `CONV_DELETE`를 보내고 목록을 다시 요청한다.
- 효과음: 메뉴 열기 `menu`, 이동 `cursor`, 확정 `select`, 취소 `back`, 거절 `buzz`.
