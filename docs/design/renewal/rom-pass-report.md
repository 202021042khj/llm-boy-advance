# ROM 디자인 패스 2단계 보고 (d3 Pocket OS 시안 적용)

기준: `png/d3_chat.png`, `d3_settings.png`, `d3_models.png`, `d3_osk.png` (사용자 확정).
사용자 결정: OSK 키 높이 12·피치 13·패널 y=75, 설정 2단(카테고리 → 항목), M5 부품은 모양만.

## 바뀐 것

| 영역 | 파일 | 내용 |
|---|---|---|
| 툴킷 | `rom/src/ui/pocket.c`, `app/app.h` | `pk_rbox`, `pk_chip`, `pk_toggle`, `pk_radio`, `pk_keycap`, `pk_tab`, `pk_tile`, 4색 8x8 아이콘 13종 추가, 16x16 아바타(로봇·사람), 대상 캔버스 전환(`g_pk_cv`, LOG에 말풍선용) |
| 팔레트 | `assets/themes/pocket.json` | ROM에서 안 쓰던 3역할을 시안 색으로: add-bg=shade, del-bg=cyan, stderr=purple (Pocket만) |
| 모델 | `ui/models.c` | LOCAL/CLOUD 탭(L/R), 프로바이더 카드(이름·주소·local/cloud·online 칩), 라디오·`사용중` 칩, 오프라인/키 없음 접기, 다른 그룹 요약 칩 + SCAN(ST) |
| OSK | `ui/osk.c`, `ui/chat.c` | 레이어 탭, 흰 키캡/shade 수정키/amber 선택키, 3줄 + 하단줄(한/EN·space·`.,?` 멀티탭·↵ 보내기), ⇧·← 키, かな 2쪽(1/2 키), preedit amber 블록 + 밑줄, 글자 수 |
| 설정 | `ui/settings.c` | 2x3 타일(Model/Lang/Theme/Agent/Link/Sound) + 오목 상세 패널, 토글·◂값▸·열기▸, 설명 2줄 |
| 채팅 | `ui/chatlog.c`, `ui/chat.c` | 창 크롬, 사용자 말풍선(오른쪽, 폭 측정) + 사람 아바타, 모델 패널 + 로봇 아바타, 패널 안 코드 띠, 스트리밍 중 임시 하단 캡, 제목줄 상태 칩, 입력창 |
| 전환 | `app/app.c` | 장면 전환 시 더티 타일이 다 올라갈 때까지 BLDY 16으로 어둡게(최대 10프레임). OSK 열기/닫기는 아래쪽 360타일만 다시 칠함 |
| 링크 | `bridge/src/protocol/appmsg.rs`, `chat/models.rs`, ROM `models.c`, 스펙 §8.8.3 | MODEL_ITEM 끝에 선택 필드 `str8 addr`(host:port). 모델 id에서 크기·양자화 힌트(`3B · 4bit`). 테스트 `bridge/tests/model_item.rs` |
| 줄바꿈 폭 | ROM `session.c` HELLO/CAPS, `bridge/src/wrap/breaker.rs` | text_px 222 → 198 (말풍선·패널 안 글자 폭과 일치, 호스트 줄바꿈과 ROM 줄바꿈 동일) |

## M5 부품 (모양만)
정상 흐름에서는 숨김. 테스트 명령 `MB_CMD_PREVIEW`(14)로만 보인다.
- `PREVIEW 1`: 설정 Agent 카테고리의 토글 4개(더미 값, 저장 안 함) + Risk LOW/MID/HIGH 칩 + 안내문.
- `PREVIEW 2`: 채팅 로그의 READ 툴 카드 + APPROVE EDIT? 창(더미 diff, YES/NO, R 길게=항상).
- 정상 흐름의 Agent 카테고리는 기존 실제 값 `승인(읽기 자동/모두 묻기)`과 "M5에서 열려요" 안내만 보인다.

## 시안과 남은 차이

| 화면 | 시안 | ROM | 이유 |
|---|---|---|---|
| 공통 | 태스크바 y147, 오른쪽 시계 `12:04` | 태스크바 y146(부트와 같음), 링크 아이콘만 | GBA에 RTC 없음. 부트(확정)와 높이 통일 |
| 공통 | 제목 영문 고정 | UI 언어대로(`채팅`, `모델`, `설정`) | 기존 다국어 문자열 유지 |
| 모델 | 오프라인 `:11434` | `127.0.0.1:11434` | addr 필드를 그대로 표시 |
| 모델 | SCAN 키 `Y` | `ST` | GBA에 Y 없음, 기존 START=재탐색 |
| OSK | 키 22x14, 패널 y57, 말풍선 3개 | 키 22x12 피치 13, 패널 y75, 말풍선 약 2개 | 사용자 결정 |
| OSK | 채팅 말풍선 옆 8x8 봇 아이콘, 내용 폭 말풍선 | 16x16 로봇, 전체 폭 패널 | 채팅 시안(d3_chat)과 통일 |
| OSK | 숫자줄 없음(시안은 한 레이어만) | EN/123/かな도 같은 3줄 구조, かな는 2쪽 | 50음을 3줄에 넣기 위해 |
| OSK | 입력 카운터 `/256` | `/240` | 실제 큐 한도(LINK_OQ_TEXT_MAX) |
| 설정 | 타일 이름 | 영문 고정(시안과 같음), 항목·설명은 다국어 | 36px 타일 폭 |
| 설정 | 카테고리 포커스 표시 없음(항목 포커스 상태만 그림) | 카테고리 포커스일 때 타일 안쪽 amber 테두리 | 2단 포커스 구분 |
| 채팅 | 모델 글자 폭 206 | 198 (오른쪽 여백 조금 큼) | 사용자 말풍선과 같은 폭이어야 호스트 줄바꿈이 맞음 |
| 채팅 | 사용자 말풍선 위 모서리만 깎음 | 같음. 2줄 말풍선도 지원 | - |
| 채팅 | 승인 창 위치는 내용에 따라 | y84 고정 | 모양만(M5에서 배치) |
| Graphite/Paper | - | 같은 레이아웃에 각 테마 색 | 허용 범위 |

## OBJ 하이라이트
계획의 OBJ 커서는 이번에 넣지 않았다. 계획 자체가 "2단계 이후 별도 커밋"으로 미뤄 두었고,
캔버스 부분 다시 칠하기 비용이 작다: OSK 커서 이동 ≈ 8타일, 설정 항목 이동 ≈ 40타일,
모델 행 이동 ≈ 120타일(1 VBlank). 시안의 선택 표시는 글자 아래 채움이라 BG1 위 스프라이트로는
같은 모양을 내기 어렵다.

## 예산 (test-all, `docs/m1/budget-report.md`)
- VBlank overrun 0, 커밋 DMA 최대 5,184 B/프레임(≤ 8,192), 글리프 최대 3/프레임
- BG VRAM 63,488 B 그대로, OBJ 0 사용
- IWRAM 21,216 B(일반) / 22,264 B(테스트) ≤ 32,768
- ROM 1,255,148 B (+12.9 KB: 아이콘·툴킷·화면 코드)

## 위험
- text_px 198 변경: 이전 ROM과 새 브리지는 HELLO의 text_px로 맞춰지지만, 이미 저장된 대화 기록은 다시 받을 때 새 폭으로 감긴다(정상).
- 사용자 말풍선이 여러 LINE_PUT으로 올 때 뒤 줄이 더 넓으면 로그 전체 relayout(드묾, 히스토리 로드 시).
- 장면 전환 시 최대 5~6프레임 검은 화면(의도된 블랭크). OSK 열기/닫기는 블랭크 없이 3프레임 동안 좌→우로 그려진다.
- MODEL_ITEM addr는 선택 필드라 구 ROM은 무시, 구 브리지는 안 보냄(ROM은 endpoint의 포트로 대체).
- `test-t7.sh` 키 경로를 새 설정 구조에 맞게 바꿈(`SELECT; DOWN*2; A; A`).
