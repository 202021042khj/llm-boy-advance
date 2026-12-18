# 통합 UI/기술 설계서: GBA LLM 채팅 및 코딩 에이전트 ROM

> 작업명은 아직 정하지 않았다. 폴더와 레포 이름은 `llm-boy-advance`이고, ROM 헤더 타이틀과 워드마크는 교체 가능한 슬롯으로 둔다.
> 대상: 실제 `.gba` ROM(ARM7TDMI 16.78MHz)과 Tauri v2 데스크톱 앱. 데스크톱 앱은 mGBA WASM을 내장하고 Rust 브리지를 둔다.
> 1차 목적은 PC의 에뮬레이터에서 돌리는 것이다. 실기 구동은 "진짜 GBA 파일이라는 감성"을 위한 보너스로 보고, 실기용 하드웨어 경로는 열어만 둔다.
> GB/GBC Lite ROM은 나중에 만든다. 같은 브리지와 같은 mGBA WASM에서 돌아간다.

---

## 1. UI 디자인 원칙

### 1.1 확정 원칙
1. **장식보다 판독성.** 본문 대비는 4.5:1 이상(목표 10:1)을 지킨다. 한글 본문은 Galmuri9(10px 어드밴스)보다 작게 쓰지 않는다. 색만으로 상태를 전달하지 않고 글리프나 텍스트를 반드시 함께 쓴다(`+/-`, `ok/ERR`, `[L]/[C]`, `✓▸·✕`).
2. **한 화면에 포커스는 하나.** 포커스는 반전 바, 앰버 포커스 프레임 스프라이트, 캐럿 중 하나로 늘 보이게 한다.
3. **버튼 문법은 모든 화면에서 같다.**
   - `A` 확인/열기
   - `B` 뒤로/취소/거부. B는 아무것도 파괴하지 않는다.
   - `START` 전송/커밋
   - `SELECT` 보조 동작(메뉴, 전체 보기, 레이어 전환)
   - `L/R` 큰 덩어리 단위로 이동(패널, 그룹, 헝크)
   - D-pad 이동/스크롤
   - 하단 힌트 바에는 지금 동작하는 3~4개 행동만 표시한다.
4. **콘텐츠가 크롬보다 우선.** 말풍선과 박스 패널은 쓰지 않는다. 화자는 거터 글리프로 구분한다: `›` 사용자, 무표시 모델, `◆` 읽기계 도구, `±` 편집, `$` 명령, `!` 오류, `◌` 대기열, `⏸` 승인 대기, `◼` 중단.
5. **하나의 골격.** 목록과 로그 화면은 모두 STATUS / BODY / RULE / INPUT·DETAIL / HINT 골격을 공유한다. 구조적 변화는 에이전트 산출물(카드, 시트, diff)에만 준다.
6. **강조색은 앰버 하나.** 앰버는 네 가지에만 쓴다: 현재 위치(포커스/캐럿), 내 것(사용자 표시), 나를 기다리는 것(승인), 살아있는 것(링크/스피너). diff의 녹색과 적색은 콘텐츠 안에서만 쓰는 의미색이다.
7. **정직한 데이터.** 크기, 양자화, 컨텍스트, tok/s, 지연, 경과시간은 브리지가 실제로 보고한 값만 보여준다. 없으면 `—`로 표시한다. 승인 화면의 사실 정보도 추측하지 않는다(`net: unknown`).
8. **스피너 대신 스트리밍.** 토큰이 도착한 프레임에 바로 그린다. 스피너는 첫 토큰 전이나 도구 실행 중에만 쓰고, 경과 초를 반드시 함께 표시한다.
9. **애니메이션 양은 빈도에 반비례한다.**
   - 하루 수백 번 하는 조작(커서, 키 입력, 설정값 변경)은 애니메이션 없이 즉시 반영한다.
   - 수십 번 하는 조작(키보드 열기, 줄 스크롤)은 4프레임 이하.
   - 가끔 하는 조작(시트, 화면 전환)은 6~8프레임.
   - 드문 일(부팅, 긴 작업 완료)에만 연출을 허용한다.
   - 퇴장은 등장보다 빠르게, 확정은 취소보다 느리게 한다.
10. **승인에는 의도된 마찰을 둔다.**
    - B는 즉시 거부한다.
    - A는 시트가 뜬 뒤 18프레임 동안 잠그고, 그 뒤에도 새로 누른 입력만 받는다.
    - "세션 동안 항상 허용"은 R을 길게 눌러야 한다.
    - HIGH 위험 작업은 A를 길게 눌러야 하고 "항상" 옵션이 없다.
    - 승인 대상(경로/명령)은 절대 잘라서 보여주지 않는다.
11. **복잡한 일은 데스크톱에서.** API 키, 엔드포인트, 워크스페이스 루트, 광범위한 정책은 데스크톱 설정에서만 다룬다. 기기에서는 정책을 더 엄격하게만 바꿀 수 있다. 비밀값은 ROM에 절대 보내지 않는다.
12. **Rust가 진실의 원천이고 ROM은 페이저다.** 대화 기록, diff, 출력 전문은 Rust가 보관한다. ROM은 보이는 범위와 링 버퍼만 들고 필요할 때 페이지를 요청한다. 정책 집행도 Rust가 ROM과 독립적으로 수행한다(클라이언트를 신뢰하지 않음).
13. **트레이드 드레스 회피.** Nintendo 마크, 로고, "GAME BOY/ADVANCE" 문구, 실루엣, 버튼 배치, 색상을 쓰지 않는다.

### 1.2 스킬별 기여
| 스킬 | 채택한 것 |
|---|---|
| **ui-ux-pro-max** (CSV 직접 조회: styles #52/#73, colors #81, UX #28/#32/#35/#78/#80/#92/#93/#99) | 대비/포커스/색 비의존 규칙, 힌트 바 상시 표시, 타자기 스트리밍(#93), `[L]/[C]` AI 라벨(#92), 오류는 반드시 복구 행동을 제시(#80), reduced motion(#99), HIGH 위험 hold-A와 "항상" 금지, `req_id + content_hash` 바인딩, 메시지 모델 골격, 하트비트 워치독, CHAT/PLAN/OUT 3패널, 데스크톱 설정 폼 규칙(라벨 상시 표시, 필드 옆 오류, Test의 로딩→결과 상태) |
| **frontend-design** | 주제 기반 설계(링크 포트가 정체성): 부팅 링크 다이어그램과 베젤의 **링크 LED**를 시그니처로 채택. 대담함은 한 곳에만(도구 카드 좌측 탭). 문장형 표기(sentence case). Paper 테마. ROM=페이저. 승인 무장 지연. 연속 읽기 카드를 그룹 카드로 접기. 실행 중 조향 메시지 큐잉. SRAM 초안 저장 |
| **hallmark** | **기본 팔레트(따뜻한 그래파이트 + 단일 앰버)**, 공통 골격, 정직한 데이터(`—`), 거터 글리프 어휘, 18프레임 잠금과 입력 배출, B 즉시 거부, 링크 끊김 시 자동 거부, 기기 정책은 "더 엄격하게만", 프로즈와 코드 두 서체 규칙, 이탤릭/장식 금지 |
| **emil-design-eng** | 빈도 기반 모션 규칙, LUT 이징(ease-in 금지), 비대칭 타이밍(hold 확정은 느리게, 해제 복귀 6f), fresh-edge 입력, 따라잡기 타자기 공식, 모달 중 토스트 일시정지, 목록 갱신 시 선택을 인덱스가 아닌 정체성(id)으로 유지, 드문 전환에만 MOSAIC, "데스크톱으로 보내기" 팝아웃, 카드에 영구 감사 표식(`✓ allowed`/`✗ denied`) |

### 1.3 충돌 해소
| 쟁점 | 제안들 | 결정 및 근거 |
|---|---|---|
| 기본 팔레트 | 인광 녹색 / 블루프린트 페이퍼 / 앰버 그래파이트 / 슬레이트 | 기본은 **Graphite(앰버 그래파이트)**. 녹색 인광은 "해커 터미널" 클리셰라 피한다. 데스크톱(백라이트)이 주 사용처이므로 어두운 테마가 기본이다. **Paper**는 비백라이트 실기/주간용, **Phosphor**는 선택 테마, **High Contrast**는 접근성용으로 둔다. 테마는 팔레트 RAM 스왑만으로 바뀌고 레이아웃은 변하지 않는다. |
| 본문 크기 | 11px / 9px / 11px / 9px | 기본은 **Normal = Galmuri9(줄 12px, 본문 10행)**. Compact = Galmuri7(10px, 12행), Large = Galmuri11(14px, 8행). 데스크톱 3배 확대 기준으로 9px이 판독 가능하며 행 수와 균형이 맞는다. |
| 줄바꿈 주체 | Rust(공유 메트릭) / ROM | **Rust가 1차 줄바꿈**을 한다. 같은 BDF에서 빌드 시 생성한 메트릭과 `font_hash`를 쓴다. 이렇게 해야 줄 인덱스 기반 페이징과 기록 재요청이 단순해진다. ROM은 입력줄과 자체 UI 문자열을 직접 줄바꿈하고, 222px에서 하드 클립하는 안전망을 둔다. 해시가 불일치하면 ROM 로컬 줄바꿈으로 폴백한다. |
| "항상 허용" 제스처 | R 탭 / R 1초 홀드 / A 두 번 | **R을 45f 홀드**하고 채움 바를 보여준다. 실수 방지와 일관성(모든 위험 확정은 hold)을 위해서다. |
| 스트림 중지 | B 두 번 / B 홀드 | **B 30f 홀드**(채움 바). B를 짧게 누르면 "길게 눌러 중지" 힌트만 띄운다. |
| L/R 의미 | 탭 / 페이지 / 블록 이동 / 그룹 | 의미는 "큰 덩어리 이동"으로 통일한다. 에이전트 화면에서는 **패널 전환(LOG→PLAN→OUT)**, 모델 선택에서는 그룹, diff에서는 헝크. 페이지 이동은 `SELECT+↑↓`. 블록 간 이동은 로그의 아이템 커서(↑↓)가 맡는다. |
| OSK 백스페이스 | B / L | **B=⌫, L=Shift, R=Space** (제안 넷 중 셋이 이 방식). |
| 효과음 기본값 | On / Quiet | 기본값은 **Quiet**(승인, 오류, 링크 복구만). 키 클릭은 All에서만 난다. |
| 워크스페이스 밖 경로 | 차단 / 1회 허용 | 기본은 **Rust가 차단**하고 오류 카드를 띄운다. 데스크톱 정책에서 허용으로 바꿨을 때만 HIGH 위험 승인으로 올라오며, 1회 허용만 가능하다. |
| 데스크톱에서 승인 | 콘솔 전용 / 먼저 온 쪽 | **승인 경로는 콘솔 하나**. 데스크톱 상태 스트립은 읽기 전용 미러이고, 키보드 Enter/Esc는 콘솔 키로 매핑되므로 데스크톱에서도 실제로는 콘솔에 답하는 셈이다. |
| SIO 모드 | Normal32 / UART / Link 설정 | v1은 **Normal32, ROM 마스터** 한 가지만 쓴다. 설정에서 Link 항목은 제거했다(7장 참고). |
| 세이브 매체 | SRAM 32KB / Flash 64KB | **SRAM 32KB**. mGBA와 실기 모두 단순하다. 설정, 초안, 마지막 모델, 최근 채팅 제목 8개를 저장한다. |
| 대문자 표기 | ALL CAPS 칩 / 문장형 | 크롬의 짧은 상태어(`CHAT`, `PLAN`, `RUN`)만 대문자로 쓰고, 문장과 힌트는 문장형으로 쓴다. UI 언어는 한국어/영어를 선택할 수 있다. 아래 목업은 폭 확인을 위해 영어로 적었고, 한국어 문자열도 같은 폭에 맞춰야 한다. |

---

## 2. 렌더링 방식

### 2.1 비디오 모드
**Mode 0**(4개 regular BG, 4bpp, OBJ 1D 매핑)을 쓴다.
- Mode 3: 76.8KB 단일 버퍼에 OBJ 영역이 16KB로 줄고, 스크롤할 때마다 전체를 다시 그려야 해서 기각했다.
- Mode 4: 페이지 플립이 가능해도 스크롤할 때마다 38KB를 복사해야 하고, VRAM이 16비트 쓰기만 받으며, 고정 크롬과 레이어를 겹칠 수 없어서 기각했다.

### 2.2 레이어 및 VRAM 배치 (BG 64KB)
| 레이어 | 우선순위 | 내용 | 타일/맵 |
|---|---|---|---|
| **BG0 LOG 캔버스** | 2 | 채팅/로그/코드 뷰. 맵 셀마다 고유 타일을 배정해 픽셀 주소 지정이 가능하다(TTE chr4c 방식, column-major). 30×32 = 960 타일(240×256px 링). 스크롤은 `REG_BG0VOFS`만으로 한다. | CB0~1(30KB), SB28 |
| **BG1 FIXED 캔버스** | 0 | 상태 바, 입력줄, 힌트, 모든 모달/시트, OSK 키캡과 라벨, 메뉴. 30×20 = 600 고유 타일. 아무것도 없으면 투명(index 0). | CB2~3 앞부분(≈19.2KB), SB29 |
| **BG2 정적 크롬** | 1 | 공유 타일(시트 테두리, 노치 코너 9-slice, 키캡 면, 카드 탭). 필요할 때만 켠다. | CB3 꼬리(≈150 타일), SB30 |
| **BG3 배경** | 3 | 부팅 디더, 선택적 도트 그리드. 평소에는 꺼두고 backdrop(pal[0])을 쓴다. | 몇 타일, SB31 |

- 합계는 약 30 + 19.2 + 4.8 + 맵 8KB ≈ **62KB / 64KB**로 빠듯하다. 캔버스를 세 번째로 추가하는 것은 금지한다. 새 오버레이 텍스트는 모두 BG1을 재사용한다.
- **행 틴트(선택 바, diff add/del 배경)는 캔버스에 직접 칠한다.** 고유 타일 캔버스라서 픽셀 행 단위로 배경 인덱스를 채우면 되고, 12px 피치가 8px 타일과 정렬되지 않아도 문제없다.
- 링 스크롤: 화면 밖 96px 밴드에 다음 줄을 미리 그린다. 해당 밴드를 DMA/`CpuFastSet`으로 지우고 → 줄을 렌더하고 → VBlank에서 VOFS를 이징한다. 화면 전체를 다시 그리는 일은 없다.

### 2.3 윈도우와 블렌딩
- **WIN0**: BG0을 BODY 사각형(기본 y12–131, OSK가 열리면 y12–71)으로 클립한다. 스크롤된 텍스트가 상태 바나 입력줄로 번지지 않는다.
- **WIN1**: 모달 시트 사각형. 그 안에서는 특수효과를 끄고, 밖에서는 `REG_BLDCNT`의 brightness-decrease를 BG0/BG3에 건다. BLDY를 0→8로 올려 무료 디밍을 얻는다.
- **화면 전환**: BLDY를 paper 방향으로 페이드(out 4f / in 4f). 전환 중에는 입력을 무시한다.
- **MOSAIC**: 부팅 워드마크와 재연결처럼 드문 전환에만 쓴다.

### 2.4 OBJ (128개 중 약 24개 사용, 4bpp, OBJ 팔레트 0은 BG 역할을 미러링)
캐럿(1×10 앰버, 8×16 셀), OSK·선택지 포커스 프레임(8×8 코너 4장으로 9-slice), 스피너(8×8, 4프레임 ◐◓◑◒), 링크 점(8×8: 채움/중공/플래시), 스크롤 썸(2px 폭, 최소 8px), `▼ new` 칩(32×8), hold 채움 바(64×8 조각), 버튼 배지, `[L]/[C]` 배지, 도구 글리프(8×8).
깜빡이거나 움직이는 것은 모두 스프라이트로 만들고, 캔버스는 애니메이션 때문에 다시 그리지 않는다.

### 2.5 VWF 엔진
- 폰트는 ROM에 1bpp로 둔다. 4bpp 캔버스에 **역할 색 인덱스로 직접 블릿**하므로 글리프마다 색을 바꿀 수 있다.
- 1bpp 행 바이트를 8니블로 확장하는 256엔트리 u32 LUT를 쓰고, 서브타일 x 오프셋만큼 시프트한 뒤 OR한다. 블리터는 `IWRAM_CODE` ARM으로 짠다.
- **프레임당 글리프 예산은 20개.** 남은 글리프는 다음 프레임으로 넘긴다. 이렇게 해서 SIO IRQ와 입력 폴링이 굶지 않게 한다.
- 글리프 조회
  - UTF-8을 직접 디코드해 코드포인트를 얻고, 정렬된 범위 테이블에서 gid를 찾는다.
  - U+AC00–D7A3과 ASCII는 직접 인덱스.
  - U+3131–318E(호환 자모), 라틴-1, 일반 문장부호, 박스 그리기, 가나는 범위 엔트리.
  - 없는 글리프는 5×7 두부 박스로 그린다.
- 볼드는 1px 이중 타격(+1 어드밴스)으로 처리한다. 이탤릭은 쓰지 않는다.
- 프로토타입은 libtonc TTE `tte_init_chr4c` 위에 커스텀 `fnDrawg`를 얹어 만들고, 이후 200~300줄짜리 전용 렌더러로 교체한다. TTE는 연속 코드 범위만 지원하기 때문이다.

### 2.6 메모리
| 영역 | 용도 |
|---|---|
| IWRAM 32KB | 블리터와 UTF-8 디코더(ARM), SIO RX/TX 링 각 2KB, ISR |
| EWRAM 256KB | 줄바꿈된 줄 저장소 ≈128KB(약 3000줄, 역할·스타일 런 포함), OUT 링 200줄×64B(12.5KB), diff 캐시(2뷰포트), PLAN, IME 상태, 패킷 큐 |
| SRAM 32KB | 설정, 마지막 모델, 초안 최대 8개×1KB, 최근 채팅 제목 8개(체크섬 포함) |
| ROM | 폰트 ≈0.7MB, 코드, 에셋 (최대 32MB) |

### 2.7 프레임 루프
1. VBlank ISR: OAM 섀도우, 스크롤/BLD 레지스터, 팔레트 스왑.
2. Serial ISR: 32비트 워드를 RX 링에 넣고 다음 TX 워드를 싣는다.
3. 메인 루프: 패킷 파싱 → 모델 갱신 → 더티 행 렌더(예산 안에서) → `VBlankIntrWait`.

---

## 3. 화면별 레이아웃

### 3.0 공통 골격 (240×160)
| 영역 | (x,y,w,h) | 내용 |
|---|---|---|
| STATUS | (0,0,240,12) | paper-2 채움. 패널 탭 x2–61(Galmuri7: `LOG PLAN OUT` 또는 `CHAT`, 활성 탭은 ink-hi + 앰버 밑줄 1px). 모델명/제목 x64–163(끝 말줄임). 상태 칩 x166–213. 스피너 OBJ (216,2). 링크 점 OBJ (228,2). y10–11은 진행 스트립(실행 중 2px 앰버). 평소에는 y11에 rule 1px. |
| BODY | (0,12,240,120) | 12px×10행. 거터 x0–9(글리프 x2). 텍스트 x10–231(222px ≈ 라틴 37자 / 한글 22자). 스크롤 썸 x236, w2. |
| RULE | (0,132,240,1) | rule 색 |
| INPUT/DETAIL | (0,133,240,13) | `›` 앰버 x2, 텍스트 x10–231, 캐럿 OBJ |
| HINT | (0,146,240,14) | Galmuri7. 버튼명은 ink, 설명은 ink-dim, 최대 4개 |

- 밀도별 BODY 행 수: Compact 12행(10px), Normal 10행(12px), Large 8행(14px, 112px에 하단 여백 8).
- 힌트 Off: BODY가 y12–143(11행), RULE y144, INPUT y145–157.
- 상태 칩 단어: (없음) / `think` / `tool 3` / `wait`(앰버 깜빡임 30f) / `paused` / `done`(180f 후 사라짐) / `offline`(중공 점) / `error`(del 색).

```
LOG PLAN OUT qwen2.5-coder:7b  think ◐ ●
========================================
│ body (10 rows × 12px)                ▌
│                                       
----------------------------------------
› _                                     
A type  ST send  L/R pane  SEL menu     
```

### 3.1 부팅 / 타이틀 (브리지 상태)
| 영역 | (x,y,w,h) |
|---|---|
| 워드마크 | (12,18,216,30): 프로즈 폰트를 2배로 그린 이름 슬롯. ink-hi. 끝에 앰버 2×2 점 하나. |
| 태그라인 | (12,52,216,12): ink-dim `chat + coding agent over the link port` |
| 링크 다이어그램 | (12,66,216,16): 카트리지 글리프 → BG1 케이블 라인 → 호스트 글리프. 패킷 스프라이트 4개가 이동한다. |
| 체크리스트 | (12,84,216,60): 5행×12. 라벨 x12(w48), 상태 글리프 x62, 값 x74–228. 행: link / bridge / local / cloud / workspace |
| HINT | (0,146,240,14): `START go  SELECT setup`, 버전 우측 정렬 |

```
                                        
  WORDMARK (2x) ▪                       
  chat + coding agent over the link port
  [cart]──▫──▫──▫──▫──[host]            
  link     ●  desktop bridge 0.1.0      
  bridge   ●  proto 1 ok                
  local    ●  3 runtimes · 11 models    
  cloud    ○  no keys                   
  workspace●  ~/proj · reads auto       
START go  SELECT setup           v0.1.0 
```
**조작과 동작**
- 전원이 켜지면 PING(caps)을 15f마다 보낸다. 각 행은 `·`과 스피너로 시작해 다음 중 하나로 확정된다: `●` ok / `○` 미설정 / `!` 오류(del). 확정 사이 간격은 최소 3f.
- 핸드셰이크(PONG)가 오면 패킷이 한 번 역방향으로 흐르고, Quiet 이상이면 소리 1회를 낸다.
- 첫 부팅 때는 워드마크를 MOSAIC 8→0(12f)으로 드러낸다. 이후 부팅에서는 4f. 아무 버튼이나 누르면 건너뛴다.
- `START`/`A`(link와 bridge가 ok일 때): 마지막 모델이 살아 있으면 Chat, 아니면 Model select로 간다. `SELECT`: Settings-lite.
- 180f(3초) 안에 응답이 없으면 Offline(부팅형)으로 간다. 프로토콜 버전이 맞지 않으면 `update app` 경고를 띄우고 진행을 막는다(ROM이 더 낮은 경우에만 계속 진행 허용).

### 3.2 모델 선택 (Local [L] / Cloud [C], 런타임별 그룹)
- STATUS: `MODELS` + 필터 칩 x184–237 `[ALL]`/`[L]`/`[C]`.
- BODY 행 종류
  - **그룹 헤더**: 런타임명 ink-hi x4, 엔드포인트 ink-dim x70(중간 말줄임), 상태 우측 x234(`ok`/`—`/`!`), 아래에 1px rule.
  - **모델 행**: 포커스 `▸` 앰버 x0, 배지 `[L]`/`[C]` x8(w16), 이름 x26–175(말줄임), 메타 x178–224 ink-dim(**실제 보고된 값만**, 예: `7B q4 32k`), `T`(도구 지원) x228.
  - 포커스 행은 캔버스에 paper-3를 채운다. 도달 불가 런타임의 모델은 ink-dim으로 그리고 선택할 수 없다.
- DETAIL: `ctx 32k · tools yes · ollama · 41 tok/s`(실측값만).
- HINT: `A use  B back  L/R group  ST rescan`.

```
MODELS                      [ALL]    ● 
OLLAMA    localhost:11434           ok 
▸[L] qwen2.5-coder:7b       7B q4 32k T
 [L] llama3.2:3b            3B q4  8k  
oMLX      127.0.0.1:8000            ok 
 [L] Qwen3-8B-4bit                    T
LM STUDIO 127.0.0.1:1234             — 
ANTHROPIC cloud                     ok 
 [C] claude-sonnet               200k T
 [C] (OpenAI) add a key on desktop     
----------------------------------------
ctx 32k · tools yes · ollama           
A use  B back  L/R group  ST rescan    
```
**조작**
- `↑↓`: 모델 행만 이동(헤더는 건너뜀). 끝에서 처음으로 랩. 홀드 반복 16f 후 4f 간격.
- `L/R`: 이전/다음 그룹.
- `A`: 선택하고 Chat으로 간다. 행 우측에 `loading…` 스피너가 뜨고, 1초 넘게 걸리는 콜드 로드라도 Chat을 먼저 열고 `warming up` 시스템 줄을 붙인다.
- `B`: 뒤로. `START`: 재탐색(선택은 model id로 유지). `SELECT`: 필터 순환 ALL→L→C. `SELECT+A`: 기본 모델로 지정(이름 뒤 `*`, 조용히 성공).
- 에이전트 모드에서 `T`가 없는 모델을 고르면 DETAIL에 `no tool calling — agent will be chat only`를 띄우고, A를 한 번 더 누르면 진행한다.
- 빈 상태: `No models found. Start Ollama, LM Studio, oMLX… or add an endpoint on the desktop.` / `ST rescan`.

### 3.3 채팅 (스크롤 로그 + 입력줄 + 스트리밍 타자기)
- STATUS: `CHAT`(에이전트면 패널 탭), 모델명, 상태 칩, 스트리밍 중에는 `24 t/s`(실측).
- BODY 로그
  - 사용자 턴: 거터 `›` 앰버, 텍스트 ink-hi.
  - 모델 턴: 거터 없음, ink.
  - 시스템 줄: ink-dim.
  - 턴 사이 간격 4px(픽셀 주소 링이라 반 행 간격이 가능).
  - 마크다운
    - `**굵게**`는 이중 타격.
    - `` `code` ``는 모노 폰트 + paper-2 배경.
    - 펜스 코드 블록은 paper-2 밴드에 모노 10px 피치로 그리고, 줄바꿈 대신 팬(pan)한다.
    - 목록 불릿은 2×2 점에 8px 매달린 들여쓰기.
- 스트리밍 캐럿 `▌`. `▼ new` 칩 OBJ (198,121,36,9). 스크롤 썸.
- INPUT: 비어 있으면 ink-dim으로 `Press A to type` 표시. 텍스트가 넘치면 가로 스크롤하고 캐럿을 우측 12px 안에 둔다. 최대 3행까지 위로 자라며 그만큼 로그가 줄어든다.
- 동작 중 HINT: 평소 `A type  ST send  ↑↓ scroll  SEL menu`, 스트리밍 중 `hold B stop  ↑↓ scroll`.

```
CHAT qwen2.5-coder:7b       24t/s ◐ ●
========================================
›이 함수 왜 이렇게 느려?                  
 parse()가 루프마다 Vec을 새로 만들어서   ▌
 그래. 밖으로 빼면 할당이 한 번만 일어나.  
 ┌─────────────────────────────────────┐
 │let mut buf = Vec::with_capacity(64);│
 └─────────────────────────────────────┘
 고쳐볼까? 변경은 2곳이야▌                
                               ▼ new    
----------------------------------------
› _                                     
hold B stop  ↑↓ scroll                 
```
**조작**
- `↑↓`: 1줄(12px를 4f에 이징 5,4,2,1). 홀드하면 연속 2px/f이고, 20f 뒤 6px/f로 가속. `SELECT+↑↓`: 페이지(9줄, 6f in-out).
- 자동 따라가기는 바닥에 있을 때만 켜진다. 위로 스크롤하면 해제되고 `▼ new`가 뜬다. 바닥에서 `↓`나 빈 입력에서 `START`를 누르면 다시 고정된다.
- `A`: OSK를 연다(데스크톱 PC 키 패스스루가 켜져 있으면 입력줄에 바로 포커스).
- `START`: 전송. 사용자 턴이 즉시 붙고, 입력이 비워지며, 상태 바에 `Sent`가 30f 표시된다.
- `B`
  - 스트리밍 중 30f 홀드: 중지. 부분 답변은 유지하고 `◼ stopped`를 붙인다.
  - 유휴 + 빈 입력: Model select로.
  - 유휴 + 초안 있음: 아무 일도 없음(초안을 버리지 않음).
- `SELECT`: Start 메뉴(3.15). `START+SELECT`(답변 완료 후): 재생성.
- 오프라인에서 전송하면 `◌`(대기열)로 표시되고 재연결 시 순서대로 보낸다.

### 3.4 온스크린 키보드 (EN QWERTY / 한 두벌식 / 123)
| 영역 | (x,y,w,h) |
|---|---|
| 로그 | (0,12,240,60): 5행. WIN0 축소, 즉시 반영 |
| RULE | y72 |
| INPUT | (0,73,240,13): `›` x2, 텍스트 x10–203. 조합 중인 음절은 ink-hi에 앰버 1px 밑줄. 레이어 칩 x206–237 `EN`/`한`/`123`(+ Shift 상태 `⇧`/`CAPS`) |
| 키 그리드 | 10열×4행. 셀 피치 24×15, 키면 22×14 @ (24c+1, 88+15r). 행 y88/103/118/133, 끝 y147 |
| HINT | (0,148,240,12): `A key  B ⌫  L ⇧  R ␣  SEL lang  ST send` |

```
EN:  q w e r t y u i o p
     a s d f g h j k l '
     ⇧ z x c v b n m , .
    [123][한A][  space ×4 ][⌫][ ↵ ×2 ]
한:  ㅂ ㅈ ㄷ ㄱ ㅅ ㅛ ㅕ ㅑ ㅐ ㅔ
     ㅁ ㄴ ㅇ ㄹ ㅎ ㅗ ㅓ ㅏ ㅣ ;
     ⇧ ㅋ ㅌ ㅊ ㅍ ㅠ ㅜ ㅡ , .   (⇧: ㅃㅉㄸㄲㅆ ㅒㅖ)
123: 1 2 3 4 5 6 7 8 9 0 / - / : ; ( ) $ & @ "
     / # % * + = _ \ | ~ ` / (같은 하단 행) ? ! < > [ ] { } 는 ⇧
```
```
 parse()가 루프마다 Vec을 새로 만들어서
 ...                                    
----------------------------------------
› 루프 밖으로 [빼]_                 한 ⇧
[ㅂ][ㅈ][ㄷ][ㄱ][ㅅ][ㅛ][ㅕ][ㅑ][ㅐ][ㅔ]
[ㅁ][ㄴ][ㅇ][ㄹ][ㅎ][ㅗ][ㅓ][ㅏ][ㅣ][ ;]
[⇧][ㅋ][ㅌ][ㅊ][ㅍ][ㅠ][ㅜ][ㅡ][ ,][ .]
[123][한A][    space     ][ ⌫][  ↵  ]
A key  B ⌫  L ⇧  R ␣  SEL lang  ST send
```
**조작**
- 열기/닫기: BG1 VOFS 슬라이드 4f(ease-out). 포커스 프레임은 즉시 이동하고 가로는 랩, 세로는 넓은 키에서 가장 가까운 열을 기억한다. 레이어마다 마지막 포커스를 기억한다.
- `A`: 입력(키면 반전 4f, All일 때 클릭음). `B`: 백스페이스(조합 중이면 자모 1개씩 지움, 18f 후 3f 반복). 빈 입력에서 B를 누르면 OSK를 닫는다(초안 유지).
- `L`: Shift(탭은 1회, 16f 안에 두 번 누르면 CAPS). `R`: 스페이스(조합 커밋). `SELECT`: EN→한→123 순환. `START`: 커밋 후 전송하고 닫기. 입력줄에서 `↑`: 빠른 칩(`/plan` `yes` `continue` `explain` `fix it` `undo`).
- 한글 오토마타(두벌식)
  - 상태: 빈 → 초성 → 초+중 → 초+중+종 → 복합.
  - 겹모음 ㅘㅙㅚㅝㅞㅟㅢ, 겹받침 ㄳㄵㄶㄺㄻㄼㄽㄾㄿㅀㅄ.
  - 종성 이동: `닭+ㅏ → 달가`.
  - 음절 = `0xAC00 + (cho*21 + jung)*28 + jong`.
  - 단독 자모는 호환 자모(U+3131–318E)로 커밋한다.
  - 커서 이동, 전송, 레이어 전환 시 커밋한다.
- 데스크톱 패스스루가 켜져 있으면 OSK를 숨기고 입력줄에 `⌨PC`를 표시한다. OS IME 조합 중인 텍스트는 `INPUT_COMPOSE`(밑줄 표시)로, 확정된 텍스트는 `INPUT_COMMIT`(UTF-8)로 온다.

### 3.5 에이전트 로그 (LOG 패널) + 도구 호출 카드
채팅 골격에 블록 타입을 더한 화면이다.

- **도구 카드 (접힘, 2행 24px)**
  - 좌측 탭 x0–3: 마리골드/앰버 = 실행·대기, del = 오류, ink-dim = 거부·완료.
  - 본문 paper-2 채움 x4–239.
  - 1행: 도구 글리프 OBJ x7, 동사 ink-hi x18(`read` `list` `search` `write` `edit` `run` `fetch`), 인자 모노 x50–196(경로는 **카드에서만** 중간 말줄임 `src/…/lib.rs`), 상태 x200–235(스피너+초 / `ok` / `err` / `denied` / `wait`).
  - 2행: ink-dim 요약(실측값) `142 lines · 4.1KB · 12ms`, `exit 0 · 4.2s`, `+12 −3 in 1 file`, `Denied by you`.
- **펼침**: 모노 미리보기 최대 6행을 추가하고 마지막 줄에 `A full`을 둔다. 실행 중인 `run` 카드는 접힌 상태에서도 최근 3줄 tail을 보여준다(15f마다 갱신).
- **그룹 카드**: 연속된 read/list/search 4개 이상은 `◆ Read 6 files` 한 장으로 접는다.
- **작업 줄**: 로그 맨 아래에 고정(10,120,222,12). 스피너와 `reading src/lib.rs · 6s`를 표시한다.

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
- `↑↓`: 아이템 커서로 블록 단위 이동(뷰포트보다 큰 블록은 줄 단위로 먼저 스크롤). 포커스된 카드는 테두리가 ink로 바뀌고 거터에 앰버 `>`가 붙는다.
- `A`: 카드 펼치기/접기(4f 리플로). 펼친 상태에서 `A full`이면 edit/write는 Diff(읽기 전용), run은 OUT 패널, 나머지는 도구 상세 시트로 간다. `B`로 돌아오면 같은 스크롤 위치와 포커스가 유지된다.
- `L/R`: LOG→PLAN→OUT 패널 순환(즉시 전환, 탭 반전 2f). 보지 않는 패널에 변화가 있으면 탭에 점이 표시된다.
- `START`: 조향 메시지. 실행 중이면 `◌`로 큐잉되고 다음 턴에 주입된다. `SELECT`: Start 메뉴.
- `B` 45f 홀드: 인터럽트. 현재 도구가 끝나면 멈추고 `◼ interrupted at step 4`를 붙인다.
- 카드 상태 변화는 상태 스프라이트만 교체한다. 오류일 때만 탭이 del로 2f 깜빡인다.

**도구 상세 시트** (BG1 전체 화면, 공통 골격)
- STATUS: `◆ read  ok`.
- BODY: 인자 key/value 1~3행(키 ink-dim x10 w40, 값 x54–231, 줄바꿈), 1px rule, 결과 미리보기(모노 10px 피치, 스크롤 가능).
- DETAIL: `step 3 · 0.4s · 1.2KB`. HINT: `B back  ↑↓ scroll  ←→ pan  SEL→desktop`.
- 잘린 줄은 x234에 `→`. `SELECT`는 "데스크톱으로 보내기"(데스크톱 사이드 패널에서 전문 열기).

### 3.6 PLAN / Todo 패널
| 영역 | (x,y,w,h) |
|---|---|
| STATUS | 패널 탭(PLAN 활성), 상태 칩 `3/7` |
| 진행 바 | (10,13,222,2): rule 트랙 + 앰버 채움(완료 비율) |
| GOAL | (10,17,222,24): ink-dim `goal` + 목표 2행(넘치면 말줄임, A로 전체 보기) |
| 목록 | (0,42,240,90): 12px 행. 상태 글리프 x2: `✓` ink-dim(완료), `▸` 앰버 + 스피너 x226(진행), `·` ink(대기), `✕` del(실패), `–` ink-dim(건너뜀), `⏸` 앰버(승인 대기). 텍스트 x14–222. 진행 항목은 ink-hi, 완료 항목은 ink-dim(취소선 없음) |
| DETAIL | 현재 항목의 도구 활동 `± edit src/parser.rs` |
| HINT | `A steps  L/R pane  SEL pause  hold B stop` |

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
- `↑↓`: 포커스(포커스 행은 아코디언처럼 펼쳐져 전체 텍스트와 `2 tool calls · 14s`를 보여줌). `A`: 해당 단계의 첫 블록으로 LOG를 점프한다.
- `SELECT`: 에이전트 일시정지/재개(칩 `paused`).
- `PLAN_UPDATE`가 오면 변경된 행의 글리프가 앰버로 8f 한 번 깜빡인다. 완료된 항목은 체크가 8f on/off로 2회 깜빡인다. 재정렬 애니메이션은 없다.
- 사용자가 3초 안에 선택을 움직이지 않았다면 진행 중인 항목이 보이도록 자동 스크롤한다(6f).
- 오류가 나면 진행 항목을 `✕`로 표시하고 일시정지한다. `A`를 누르면 `Retry step / Skip / Stop`을 고른다.
- 빈 상태: `No plan yet — the agent writes one for multi-step tasks.`

### 3.7 승인 프롬프트 (write / edit / run / fetch)
BG1 하단 시트를 쓰고, WIN1 바깥은 BLDY 8로 디밍한다.

| 영역 | (x,y,w,h) |
|---|---|
| SHEET | (0,40,240,120): paper-2. 상단 rule y40은 위험색(앰버=write/edit/fetch, del=run 또는 HIGH) |
| TITLE | (6,42,228,12): 태그 필 `[EDIT]`/`[WRITE]`/`[RUN]`/`[FETCH]` x6 w36, 질문 x46 ink-hi(`Edit this file?`), 큐 `1/3` 우측 x234 |
| TARGET | (6,56,228,12+): **전체 경로나 URL을 줄바꿈해서 표시하고 자르지 않는다**(길면 PAYLOAD가 줄어듦) |
| PAYLOAD | (6,69,228,42): paper 인셋. 모노 10px × 4행. 명령은 `$ …`로 전문을 줄바꿈하고, edit는 add/del 틴트 diff 4줄. 넘치면 `↑↓` 내부 스크롤과 `more ↓` |
| FACTS | (6,113,228,22): 2행 ink-dim. `+12 −3 · 2 hunks · in workspace · net: no` / `RISK HIGH: delete, outside workspace`(HIGH는 del) / 대기 중이면 `+1 more` |
| BUTTONS | (6,137,228,12): `[A Allow]` x6 w64, `[B Deny]` x74 w56, `[R hold: always (session)]` x134 w100. 버튼 아래 y149–150에 hold 채움 바 |
| HINT | (0,151,240,9): `SEL full diff  L ask why` |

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
[A Allow] [B Deny] [R hold: always ses.]
SEL full diff  L ask why                
```
**상태와 조작**: locked → armed → resolved
- 등장: BLDY 0→8과 시트 8px 상승을 6f(ease-out LUT 3,2,1,1,1,0)에 한다. 승인 차임 1회(10초 뒤 미응답이면 1회 더). 상태 칩은 `wait` 앰버, 데스크톱 LED는 앰버로 바뀐다.
- **잠금 18f**: 시트가 열릴 때 눌려 있던 버튼은 배출한다. 잠금 해제 후에도 A는 **새로 누른 입력만** 인정한다. 잠금 중 버튼 라벨은 ink-dim이다.
- `A`: 허용. 필이 4f 반전되고, 시트가 4f에 닫히며, 카드가 스피너로 바뀐다.
  - HIGH 위험이면 **A 30f 홀드**(A 버튼 안 채움 바, 일찍 떼면 6f에 복귀).
- `B`: **언제나 즉시 거부**(잠금 중에도). 카드에 `Denied by you`가 붙고 에이전트에 거부가 전달된다.
- `R` 45f 홀드: 세션 규칙 추가. 범위는 브리지가 제시한 것만 쓴다(도구 + 경로 글롭 / 명령 접두사, 예: `run cargo test*`, `edit src/**`). 완료되면 토스트 `Auto-allow: edit in src/**`. HIGH 위험이거나 워크스페이스 밖이면 R은 비활성(취소선)이다.
- `SELECT`: 전체 diff(3.8) 또는 전체 명령/URL 페이저. 그곳에서 `B`로 돌아오면 같은 잠금 규칙으로 즉시 다시 표시한다(재애니메이션 없음).
- `L`: 에이전트에게 `why do you need this?`를 보내고 승인 대기를 유지한다.
- `START`: 아무 동작 없음(실수 전송 방지). 타임아웃 없음. 승인은 한 번에 하나씩, FIFO.
- 결정은 `APPROVAL{req_id, content_hash, decision}`로 보낸다. Rust는 id나 해시가 맞지 않는 결정을 거절한다. **링크가 끊기면 대기 중인 승인은 거부로 닫힌다.**
- 정책을 Rust가 독립적으로 집행하므로 ROM이 오동작해도 경로 정규화와 심링크 탈출 검사는 그대로 유지된다.

### 3.8 Diff 미리보기 (전체 화면 스크롤)
| 영역 | (x,y,w,h) |
|---|---|
| STATUS | `± src/parser.rs`(중간 말줄임) x2, `+12 −3`(add/del) x150, `hunk 1/2` 우측 |
| BODY | (0,12,240,130): 모노 10px 피치 × 13행. 줄번호 x0–17(Galmuri7 ink-dim 3자리), 부호 x18–23(`+` add, `−` del, ` ` 문맥), 코드 x24–233(셀 폭 CW 기준 `floor(210/CW)`열 = 35~42열, 7장 폰트 측정 후 확정). add 행은 add-bg 채움, del 행은 del-bg 채움, 문맥 행은 code-dim. 헝크 헤더 `@@ -40,7 +40,9 @@ fn parse`는 rule 배경. 잘린 줄은 x234에 `→`. 줄바꿈된 연속행은 부호 칸에 `↳` |
| 팬 표시 | y142: 1px 트랙과 ink 세그먼트(긴 줄이 있을 때만) |
| HINT | (0,146,240,14): 승인에서 연 경우 `A allow  B back  L/R hunk  ←→ pan`, 카드에서 연 경우 `B back  L/R hunk  ←→ pan  SEL wrap` |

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
- `↑↓`: 1행(10px를 3f, 5,3,2). 홀드하면 15f 후 3f 간격.
- `L/R`: 헝크 점프(6f in-out, 헤더를 맨 위에 스냅). `←→`: 8열 팬(줄번호는 고정, 모든 행이 같은 팬값을 공유). `SELECT`: 소프트랩 토글. `SELECT+↑`: 전체 경로 표시. 첫 행에서 `↑`: 여러 파일이면 파일 목록.
- 승인에서 연 경우 `A`는 1회 허용이다(진입 후 18f 잠금, HIGH면 홀드). "항상"은 시트에서만 가능하다.
- 페이징: `PAGE_REQ{diff_id, hunk, row_off, rows:26}`. 2뷰포트를 캐시하고, 아직 로드되지 않은 행은 `–` 자리표시로 그린다. 한 줄은 Rust가 160열로 미리 자르고 탭은 2칸으로 전개한다.
- 새 파일은 전부 `+`. 삭제는 `− whole file (N lines)` 한 줄. 너무 크면 `diff too large — review on desktop`을 띄우고 `SELECT`로 데스크톱에 보낸다.

### 3.9 명령 출력 tail (OUT 패널)
- STATUS: 패널 탭(OUT 활성). 칩은 `$ 12s ◐` 또는 `exit 0`(ink) / `exit 101`(del, `✕`).
- CMD 줄 (0,12,240,10): `$ cargo test --lib` 모노 앰버(넘치면 2행, 본문이 아래로 밀림).
- BODY (0,22,240,110): 모노 10px × 11행. stdout은 ink, stderr는 stderr색. ANSI는 Rust가 normal/dim/ok/err 4개 태그로 매핑한다. 46열을 넘기면 `↳`로 하드랩. 생략된 줄은 `… 340 lines skipped (full log on desktop)`(실제 개수).
- DETAIL: 따라가는 중이면 `follow ●`(앰버), 멈췄으면 `paused ↓ 14 new`.
- HINT: `↑ pause  L/R pane  SEL cmd  hold B ^C`.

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
↑ pause  L/R pane  SEL cmd  hold B ^C  
```
**조작**
- 따라가는 동안에는 새 줄을 즉시 밀어 올린다(출력이 빠를 수 있어 이징 없음). `↑`로 멈추고 `↑↓`로 스크롤한다. 링 상단(200줄)을 넘어가면 Rust에 이전 페이지를 요청한다. 끝에서 `↓`를 누르면 다시 따라간다.
- `←→`: 6열 팬. `SELECT`: 여러 명령 중 선택(최신순).
- `B` 45f 홀드: 인터럽트(SIGINT/CTRL_BREAK). 3초 뒤에도 살아 있으면 kill. 한 번 더 홀드하면 즉시 kill. 짧은 B는 패널을 LOG로 돌릴 뿐 프로세스는 멈추지 않는다.
- 종료하면 배지가 즉시 뜨고 소리(0이면 상승, 비0이면 하강)가 나며, LOG의 카드가 동기화된다.
- Rust는 ROM 쪽 출력을 초당 최대 20~30줄로 스로틀하고 전문은 보관한다.
- 빈 상태: `No command running. Shell output appears here.`

### 3.10 실행 / 진행 상태 (별도 화면 없음)
- **상태 칩**: `think`(스피너+초) / `tool N`(실제 단계 번호) / `wait`(앰버 깜빡임) / `paused` / `done`(180f) / `error`.
- **진행 스트립** (0,10,240,2): 단계 수를 알면 k/n 비율로 채운다. 모르면 16px 세그먼트가 2px/f로 이동하고, reduced motion에서는 정적 점선.
- **thinking 행**: 첫 토큰 전에 `◐ thinking 4s`(ink-dim). 추론 스트림은 `thought for 9s` 1행 카드로 접힌다.
- **장기 대기**
  - 하트비트는 오는데 토큰 없이 20초가 지나면 `still waiting on model (local, 20s) · hold B stop`.
  - 하트비트 없이 5초가 지나면 `Bridge not responding`(치명 오류 시트).
- 경과 시간은 1초에 한 번만 갱신한다. Rust는 턴이 진행 중일 때 1초마다 `HEARTBEAT`를 보낸다.
- hold 바: 입력줄 위 (88,130,64,8) OBJ. B 인터럽트 45f, 일찍 떼면 6f에 복귀.

### 3.11 오류
**인라인 카드** (도구 카드와 같은 모양, del 탭, 24~36px)
- 1행: `✕` + 사람이 읽을 수 있는 문장 `Model server stopped responding`, 우측에 ink-dim `oMLX :8000`.
- 2행: 행동 `A retry  SEL switch model`.
- 펼치면 기술 정보를 모노로: `E:TIMEOUT POST /v1/chat/completions: connection refused`.
- 코드: `E:TIMEOUT`(첫 토큰 없이 30초) / `E:STALL`(스트림 15초 정지) / `E:CTX_FULL`(행동: `A summarize & continue`) / `E:AUTH`(`check key in desktop settings`, 키는 일부도 표시하지 않음) / `E:RATE` / `E:TOOL`(`continue without tools`).

**치명 시트** (BG1, (8,36,224,88), del 상단 rule)
- 제목 `Link lost mid-reply` / `Bridge error`.
- 본문 3행: 무슨 일이 있었는지 / 무엇이 보존됐는지(`Reply kept up to the last line. Edits so far are on disk.`) / 다음에 할 일.
- 버튼 y108: `[A Reconnect] [B Offline] [ST Settings]`.

```
▌✕ Model server stopped responding     
▌  oMLX :8000 · E:TIMEOUT              
▌  A retry  SEL switch model           
```
**동작**
- 오류는 반드시 카드로 남긴다(토스트만 띄우지 않음). 상태 rule이 del로 2f 깜빡인다. 오류음은 최대 2초에 1회.
- 재시도는 같은 요청 id로 보내고, Rust가 백오프하며 카드에 `retry 2/3`을 표시한다.
- 에이전트 재개는 "마지막으로 커밋된 단계부터"이며, **승인된 부수효과는 새 승인 없이 재실행하지 않는다.**
- CRC 오류는 UI 없이 최대 3회 재전송한다. desync가 나면 `RESYNC`(매직 바이트 런)를 보내고, 브리지가 마지막 ack seq로 응답해 중복을 막는다.

### 3.12 오프라인
**부팅형** (브리지가 한 번도 응답하지 않은 경우)
- 타이틀 레이아웃에 `link ○ no partner`를 표시하고 나머지 행은 `—`.
- 체크리스트 아래 (12,132,216,12): `Run inside the desktop app, or connect a link adapter.` + `retrying in 3…`.
- HINT: `A retry  ST drafts  SEL setup  B saved chats`.

**세션 중** (끊긴 경우)
- 상태 칩 `offline`, 링크 점은 중공 ○.
- 로그 상단에 고정 배너 (0,12,240,12): ink-dim `Bridge offline. Messages wait here until it is back.`
- 로그 스크롤과 입력은 그대로 가능하다. 전송한 메시지는 `◌`. 이때 START 힌트는 `queue`로 바뀐다(정직한 문구).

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
- 재시도 간격: 처음 10초는 1초마다, 이후 5초마다. 카운트다운을 표시한다.
- 복구되면 MOSAIC 4→0(6f), 원래 화면으로 복귀, 토스트 `Reconnected`, 대기열 메시지를 순서대로 전송(ack마다 `◌` 제거), 끊겼던 부분 스트림에 `[interrupted]` 표시, `STATE_SYNC`로 에이전트 상태를 재동기화.
- 에이전트 실행은 오프라인에서 계속하지 않는다(PLAN에 `paused: bridge offline`). 대기 중이던 승인은 거부로 닫는다.
- 초안 최대 8개와 최근 채팅 제목 8개는 SRAM에 저장하며 읽기 전용으로 열람할 수 있다.

### 3.13 Settings-lite (기기)
- STATUS: `SETTINGS`.
- BODY: 12px 행. 라벨 ink x10, 값 우측 x226. 포커스 행은 paper-3 채움과 앰버 `◂ ▸`(한계값에서는 dim). 섹션 구분은 1px rule에 4px 간격.
- DETAIL: 포커스 항목 설명 1행(예: `Changes rows 10 → 12. History re-wraps.`).
- HINT: `←→ change  A open  B back`.

항목
- 기본: Text size `Compact 7 / Normal 9 / Large 11` · UI language `한국어 / English` · Theme `Graphite / Paper / Phosphor / High contrast` · LCD gamma `Emulator / GBA hardware` · Typing speed `Natural / Fast / Instant` · Motion `Full / Reduced` · Sound `Off / Quiet / All` · Hints `On / Off` · Key repeat `Slow / Normal / Fast` · Keyboard starts in `EN / 한`
- (rule) Approvals `Reads auto / Ask everything`(더 엄격하게만 가능, 데스크톱이 더 엄격하면 ink-dim으로 `set on desktop`) · Session rules `N` (A: 목록과 Revoke)
- (rule) Clear this chat (A 60f 홀드) · Bridge info (버전, 엔드포인트 수, 왕복 ms, 처리량, 워크스페이스 경로 읽기 전용) · Link test (4KB 에코) · About (ROM/프로토콜 버전, caps, OFL·MPL 고지)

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
- `←→`는 즉시 적용한다. 테마는 VBlank 팔레트 스왑. 글자 크기를 바꾸면 BLDY 페이드 뒤에서 캔버스를 다시 그리고, 새 `CAPS`를 보내 Rust가 보이는 기록을 다시 줄바꿈해 재전송한다.
- 저장 버튼은 없다. 30f 동안 조작이 없으면 SRAM에 쓴다. 키, 엔드포인트, 워크스페이스는 없고 `More in desktop app`으로 안내한다.

### 3.14 Start(전역) 메뉴 시트
- 채팅/로그에서 `SELECT`(또는 입력이 비어 있을 때 `START`)를 누르면 BG1 시트 (0,76,240,84)가 열린다. 로그는 디밍된다.
- 항목: `Mode: Chat/Agent` · `New chat` · `Models` · `Plan`(에이전트일 때) · `Stop agent`(확인 1행 `Stop agent? A yes B no`) · `Send to desktop` · `Settings` · `About`.
- `↑↓`, `A`, `B`. 열림 6f, 닫힘 4f.

---

## 4. 팔레트, 폰트/타이포

### 4.1 ROM 팔레트 (BG 뱅크 0, OBJ 뱅크 0 미러)
RGB555 u16 = `r | g<<5 | b<<10`.

| idx | 역할 | Graphite(기본) rgb5 → hex → u16 | Paper(비백라이트/주간) rgb5 → hex → u16 |
|---|---|---|---|
| 0 | paper / backdrop | 4,3,3 #211818 0x0C64 | 28,27,24 #E7DEC6 0x637C |
| 1 | paper-2 (상태 바, 시트, 카드, 키캡) | 6,5,5 #312929 0x14A6 | 25,24,21 #CEC6AD 0x5719 |
| 2 | paper-3 (선택, 눌린 키) | 9,8,7 #4A4239 0x1D09 | 22,20,17 #B5A58C 0x4696 |
| 3 | rule | 12,10,9 #635248 0x254C | 18,16,14 #948473 0x3A12 |
| 4 | ink-dim (메타, 힌트, 완료) | 19,17,15 #9C8C7B 0x3E33 | 12,10,9 #635248 0x254C |
| 5 | ink (본문, 모델) | 27,26,23 #DED6BD 0x5F5B | 5,4,4 #292121 0x1085 |
| 6 | ink-hi (사용자, 제목, 포커스) | 30,29,27 #F7EFDE 0x6FBE | 2,2,2 #101010 0x0842 |
| 7 | accent 앰버 | 31,22,6 #FFB531 0x1ADF | 20,10,0 #A55200 0x0154 |
| 8 | accent-dim (진행선) | 20,13,3 #A56B18 0x0DB4 | 24,15,4 #C67B21 0x11F8 |
| 9 | add | 13,24,12 #6BC663 0x330D | 4,14,4 #217321 0x11C4 |
| 10 | add-bg | 5,9,5 #294A29 0x1525 | 22,27,20 #B5DEA5 0x5376 |
| 11 | del (오류, 거부) | 29,10,9 #EF524A 0x255D | 22,4,3 #B52118 0x0C96 |
| 12 | del-bg | 9,4,4 #4A2121 0x1089 | 29,21,20 #EFADA5 0x52BD |
| 13 | stderr | 25,16,14 #CE8473 0x3A19 | 18,6,5 #943129 0x14D2 |
| 14 | code-dim (문맥 행) | 16,14,13 #847363 0x35D0 | 13,12,10 #6B6352 0x298D |
| 15 | 예약 (테마별) | — | — |

- **Phosphor**(선택): paper #0B0F0C, paper-2 #16201A, rule #2E4A38, ink-dim #6E8F78, ink #D8F0DC, accent #7CFC8A, add #3FBF5A, del #FF4D4D.
- **High contrast**: 배경 흑, 텍스트 백, accent (31,31,0), del (31,8,8).
- **LCD gamma = GBA hardware**: 현재 테마에 `c' = 31·(c/31)^0.6` 리프트를 적용한 복사본. 빌드 도구가 생성한다.
- 대비(Graphite): ink/paper 약 12:1, ink-dim/paper 약 5.6:1, 앰버/paper 약 9:1, del/paper 약 4.8:1(항상 `!`/`−` 글리프 동반).
- `[L]`/`[C]`는 글자로 구분하고 색은 같은 ink-dim을 쓴다(포커스 시 앰버). 색에 의존하지 않는다.

### 4.2 웹 토큰 (베젤 및 설정 모달, 같은 역할 이름)
`--color-paper oklch(17% .008 50)` · `--color-paper-2 oklch(21% .009 50)` · `--color-paper-3 oklch(29% .014 60)` · `--color-rule oklch(36% .014 55)` · `--color-ink-dim oklch(64% .022 70)` · `--color-ink oklch(88% .025 85)` · `--color-ink-hi oklch(95% .02 85)` · `--color-accent oklch(81% .15 75)` · `--color-accent-dim oklch(56% .11 65)` · `--color-add oklch(75% .15 145)` · `--color-del oklch(64% .19 27)` · `--color-shell oklch(26% .01 60)` · `--color-shell-edge oklch(33% .012 60)` · Day shell `oklch(86% .015 80)` · LED: off `#33405A`, data `#3CE0B4`, approval `#FFB531`, error `#EF524A`.

### 4.3 폰트
**출처: Galmuri v2.40.4** (github.com/quiple/galmuri, **SIL OFL 1.1**, © Lee Minseo)
- `dist/*.bdf`를 파싱해 Galmuri7(20,148 글리프)과 Galmuri9(20,711)가 **현대 한글 11,172음절을 모두** 포함한다는 것을 확인했다. Galmuri11과 GalmuriMono7/9/11도 있다.
- OFL이므로 ROM 임베딩과 재배포가 가능하다. 단 폰트만 따로 판매할 수 없다. `OFL.md`와 저작권 줄을 레포와 About 화면에 넣는다. 글리프를 수정하면 결과물도 OFL로 배포하고 예약 폰트명(RFN)을 쓰지 않는다.

| 페이스 | 출처 | 한글 | 라틴 | 줄 피치 | BODY 행 | 열 (222px) | ROM(1bpp, 한글만) |
|---|---|---|---|---|---|---|---|
| **Normal (기본)** | Galmuri9 | 10px 어드밴스 | 주로 6px | 12px | 10 | 한 22 / 라틴 ≈37 | 16×12=24B × 11172 ≈ 268KB (타이트 패킹 시 ≈170KB) |
| Compact | Galmuri7 | 8px | 2–7, 주로 5 | 10px | 12 | 한 27 / 라틴 ≈44 | 8×10=10B ≈ 112KB |
| Large | Galmuri11 | ≈12px | ≈7 | 14px | 8 | 한 18 / 라틴 ≈32 | ≈16×11=22B ≈ 246KB |
| **Code mono** | GalmuriMono7 (또는 GalmuriMono9) | 2셀(East-Asian wide) | 고정 셀 CW (5 또는 6, 변환기가 측정) | 10px | 13(diff) / 11(OUT) | 35–42열 | ≈112–145KB |
| Micro (크롬) | Galmuri7 라틴 / 대문자 | — | — | 상태·힌트 전용 | — | — | 공유 |

- 모든 페이스와 가나, 문장부호, 박스 문자를 포함해 **ROM 폰트 합계 약 0.7–0.9MB**(32MB 대비 무시할 수준). KS X 1001 2350자 서브셋 빌드 플래그는 두되 기본값은 전체.
- 워드마크는 프로즈 페이스를 2배로 최근접 확대한다(별도 디스플레이 폰트 없음).
- 이탤릭은 없다. 강조는 ink-hi, 앰버, 1px 밑줄로 한다.

### 4.4 줄바꿈 및 caps 계약
- **폰트 변환기(Node)**: BDF → `font_*.c`(1bpp 시트, 폭 테이블, 범위 테이블) + `font_metrics.json`(+`font_hash`). Rust 크레이트가 같은 JSON을 `include_bytes!`로 포함한다.
- **Rust 규칙**
  - 텍스트는 NFC로 정규화한다.
  - 이모지는 `:short:` 또는 `?`로, 한자는 표식으로 바꾼다(설정에 따라 한글 독음).
  - 한국어는 어절(공백) 우선으로 끊고, 안 되면 음절 사이에서 끊는다. 라틴은 단어 경계, 경로/URL은 `/ . - _ ? &` 뒤에서 끊는다.
  - 닫는 문장부호(`. , ! ? ) 」`)로 줄을 시작하지 않는다.
  - 코드는 리플로하지 않는다(diff는 팬, OUT은 `↳` 하드랩).
- **PING/CAPS 페이로드**: `{proto, rom_ver, font_id, font_hash, text_px:222, line_px:12, rows:10, code_cell_px, code_line_px:10, code_cols, code_rows:13, hangul:"full11172"|"ks2350"|"none", theme, motion, keyboard:"osk"|"pc", ui_lang}`. 해시가 불일치하면 Rust는 고정 셀(라틴 6px / 한글 12px)로 보수적으로 줄바꿈하고 ROM이 재줄바꿈한다.
- 미래의 GB Lite ROM은 더 작은 caps(`text_px:160, line_px:8, hangul:"ks2350"`)를 보내고, 같은 브리지가 그에 맞춰 처리한다.

---

## 5. 모션 / 피드백

모든 시간은 프레임 단위(59.73Hz)다. 이징은 ROM의 LUT로 한다: OUT = cubic-bezier(.23,1,.32,1) 샘플, INOUT, LIN. **ease-in은 쓰지 않는다.**

| 분류 | 항목 | 값 |
|---|---|---|
| 즉시 (애니메이션 없음) | 리스트/키보드/탭 커서, 설정값 변경, 글리프·상태 교체, 패널 전환(탭 반전 2f만) | 0f |
| 짧음 | OSK 열기/닫기 | 4f OUT / 4f |
| | 줄 스크롤 | 12px을 4f (5,4,2,1). 코드 10px을 3f (5,3,2) |
| | 홀드 스크롤 | 2px/f, 20f 후 6px/f |
| | 페이지/헝크 점프 | 6f INOUT |
| | 카드 펼침 리플로 | 4f OUT |
| 표준 | 모달/시트 | 들어올 때 6f(BLDY 0→8, 8px 상승 3,2,1,1,1,0), 나갈 때 4f |
| | 토스트 (`Sent`, `Model set`, `Reconnected`) | 들어올 때 6f, 유지 60–90f, 나갈 때 4f. 모달 중에는 일시정지, 새 토스트가 즉시 대체 |
| | 화면 전환 | BLDY 페이드 4f out + 4f in, 이 동안 입력 무시 |
| 드묾 | 부팅 워드마크 | MOSAIC 8→0 12f(이후 부팅은 4f), 상태 행 간격 3f |
| | 재연결 / 모델 전환 | MOSAIC 4→0 6f |
| 연속 | 캐럿 | 32f on/32f off. 키 입력 후 30f 동안 고정, 스트리밍 중에는 꼬리 `▌` |
| | 스피너 | 4프레임, 8f마다 |
| | 진행 스트립 (불확정) | 2px/f LIN |
| | 링크 점 | 패킷 수신 시 2f 밝아짐(실제 활동), 오류 시 120f del |
| | `PRESS START` 류 깜빡임 | 40f/20f |
| 타자기 | Natural | 1글리프/f, `. ? ! 。`와 줄바꿈 뒤 4f 쉼 |
| | Fast (기본) | `max(2, ceil(buf/8))`/f. 버퍼가 2줄을 넘으면 현재 줄 플러시, 120글리프를 넘으면 전체 플러시. 첫 토큰은 도착 프레임에 표시. 지연은 0.5초 이하 |
| | Instant / reduced motion | 줄 단위로 즉시 |
| 홀드 확정 | HIGH 허용 A / 인터럽트 B / 세션 항상 R / 지우기 A | 30f / 45f / 45f / 60f LIN 채움. 일찍 떼면 6f OUT 복귀 |
| 안전 | 승인 잠금 | 18f + fresh-edge만 인정 |
| 입력 반복 | 기본 | 16f 지연 후 4f (Slow 24/6, Fast 12/3). 키보드 백스페이스는 18f/3f |
| 변경 강조 | PLAN 행 | 글리프 앰버 8f 1회, 완료 체크 8f×2 깜빡임 |

**Reduced motion**(기기 설정 또는 데스크톱 `prefers-reduced-motion`이 전달됨): 슬라이드, 스크롤 이징, 타자기, 마퀴, 링크 점 펄스를 끄고 BLDY 페이드만 남긴다. 스피너는 정적 `…`, 캐럿은 깜빡이지 않는다.

**사운드** (PSG만 사용, DirectSound 없음. 같은 소리는 8f 안에 반복하지 않는다)
| 이벤트 | 채널/패턴 | 레벨 |
|---|---|---|
| 키 클릭 | ch4 노이즈 2f, vol 3 (자동 반복 중에는 없음) | All |
| 전송 | ch1 E6→B6 3f+3f | All |
| 답변 완료 | ch2 G6 4f | All |
| 도구 완료 | ch4 틱 1f | All |
| **승인 필요** | ch2 A5 6f, 쉼 4f, A5 6f (10초 뒤 1회 반복) | Quiet+ |
| 허용 / 거부 | ch1 C6→G6 상승 / G5→C5 하강 | All |
| 명령 종료 | 0이면 C6-E6-G6 2f씩 / 비0이면 A3 8f | All |
| **오류** | ch4 노이즈 5f + A2 사각파, 2초에 1회 제한 | Quiet+ |
| **링크 복구** | 2음 차임 | Quiet+ |
| 긴 작업(>10초) 완료 | 3음 징글 + `Done in 1m12s` 토스트 | All |

---

## 6. 베젤 셸 & 설정 모달 (Tauri v2 웹뷰)

### 6.1 베젤 (오리지널 디자인)
- **실루엣**: 가로 슬래브, 모서리 14px **챔퍼(깎은 코너)**. 좌측에 요철 그립 리지를 둔 비대칭형이다. 둥근 날개형 휴대기 윤곽은 피한다.
- **재질**: 무광 웜 그래파이트(`--color-shell`), 1px 엣지 하이라이트. 광택, 그라디언트, 글로우는 없다. Day shell 옵션이 있다.
- **화면**
  - 240×160 `<canvas>`를 **정수 배율**(2–6x)로 표시하고 `image-rendering: pixelated`.
  - `s = floor(min((winW-296)/240, (winH-112)/160))`, 범위 2..6. 3x(720×480)가 기본이다.
  - 16px 평면 스크린 서라운드. 선택적 LCD 격자(1px, 12%, 기본 off). 선택적 mGBA 색 보정(기본 off).
- **컨트롤** (모두 실제 `<button>`, aria-label, 포커스 링 2px 앰버 오프셋 2px, 600ms 호버 툴팁에 키 매핑 표시)
  - 좌측: 원형 웰 안에 **분리된 4개 D-pad 너브**.
  - 우측: **A 위 B 아래의 세로 캡슐**. A 각인은 앰버.
  - 화면 아래: 사각 텍스트 키 `START`, `SELECT`.
  - 상단: 평평한 L/R 탭.
  - **상단 링크 포트 + LED**(시그니처): off / data(SIO 프레임마다 깜빡, 15Hz 스로틀) / 승인 대기 앰버 펄스 1.2초 / 오류 적색. reduced motion에서는 펄스 대신 고정색.
- **누름 피드백**: 포인터 `:active`는 `scale(.97)`, 100ms OUT. **키보드 입력은 애니메이션 없이 즉시 눌림 표시**.
- **각인**: 셸 하단 좌측에 작업명 워드마크(톤온톤, 픽셀 페이스 2x, 교체 가능한 자리표시).
- **상태 스트립**(기기 아래 32px)
  - 브리지 점과 텍스트(`Bridge: OK · 3 local runtimes`), `[L]/[C]` 모델 칩, 워크스페이스 경로(모노), `PC keys` 토글 상태.
  - **승인 대기 필**: 읽기 전용 미러이며 `Answer on the console (A/B · Enter/Esc)`로 안내한다.
- **툴바**(우상단): `⌨ PC keys`(눌림 상태와 라벨), 기어(Ctrl+,), 스크린샷, 팝아웃 패널(diff나 출력 전문).
- **반응형**: 폭 900 미만이면 2x로 내리고 스트립을 2줄로 접는다. 760 미만이거나 2x가 들어가지 않으면 베젤을 숨기고 화면과 32px 상단 바만 남긴다. `Ctrl+F`는 화면 전용 보기.
- **금지**: Nintendo 마크, 로고, `GAME BOY`/`ADVANCE`/`GBA` 문구, 전원 LED나 스피커 그릴 복제, 원본 색 배색.

**키 매핑**
- 조이패드 모드(기본, 재매핑 가능): 화살표=D-pad, X=A, Z=B, A=L, S=R, Enter=START, Shift(R)/Backspace=SELECT.
- 텍스트 모드(ROM이 입력 포커스를 보고하고 PC keys가 ON일 때)
  - 인쇄 가능한 키와 IME는 ROM으로 간다: `compositionupdate`는 `INPUT_COMPOSE`, `compositionend`는 `INPUT_COMMIT`.
  - Enter=전송, Shift+Enter=개행, Esc=B, Ctrl+PgUp/PgDn=L/R.
  - 이 모드에서는 에뮬레이터 키 매핑을 중지해 이중 입력을 막는다. F1을 누르면 조이패드 모드로 강제 전환된다.

### 6.2 설정 모달
- **형태**: 760×560 중앙, paper-2, 1px rule 테두리, radius 8. 배경 스크림은 paper 70%(글래스 효과 없음). 좌측 레일 176px(현재 섹션에 2px 앰버 밑줄), 콘텐츠는 62ch 측정폭.
- **타이포**: IBM Plex Sans 14/20(한국어 폴백 Pretendard), JetBrains Mono 13(URL, 경로, 모델 id, 명령), 섹션 헤더만 Galmuri11 웹폰트.
- **모션**: 들어올 때 160ms(opacity + 8px 상승, OUT), 나갈 때 120ms. reduced motion이면 opacity만. 열려 있는 동안 ROM 입력은 일시정지하고(에뮬레이션은 계속) LED를 dim한다. 닫히면 캔버스로 포커스를 돌린다.
- **접근성**: 포커스 트랩, 시각 순서 Tab, Esc로 닫기(미저장 변경이 있으면 확인), 대비 4.5:1 이상.
- **저장 방식**: Display/Controls/Approvals는 즉시 적용하고 조용히 성공한다. Providers/Cloud keys는 검증 후 `Save endpoint` 버튼으로 저장하고 토스트 `Endpoint saved`.
- **섹션**
  1. **Providers**
     - 자동 탐색 목록: Ollama :11434, LM Studio :1234, oMLX :8000, llama.cpp :8080, vLLM :8000, Jan :1337, 그 밖의 OpenAI 호환 서버.
     - 각 행: 상태 점 + 텍스트(`Online · 4 models` / `Not found`), base URL(모노), 어댑터(OpenAI-compatible / Ollama native), 모델 수, `Test`(로딩 → `OK · 4 models · 120 ms` 또는 고칠 방법이 담긴 오류 `Is LM Studio's server started? Default port 1234`), on/off 토글, `Rescan`.
     - `+ Custom endpoint`: Name, Base URL, API style(OpenAI-compatible / Ollama / Anthropic / Gemini), 선택적 API 키(OS 키체인), 추가 헤더. 필드 아래에 인라인 검증.
  2. **Cloud keys**: Anthropic / OpenAI / Gemini. `•••• last4` 또는 `not set`, Replace/Remove, 키체인 저장 명시. **키는 다시 표시하지 않고, 로그에 남기지 않고, ROM으로 보내지 않는다.**
  3. **Models**: 기기 목록 표시 토글, 기본 모델, 컨텍스트 크기, 도구 미지원 모델의 compat(ReAct/JSON 프롬프트) 모드 허용 여부.
  4. **Agent & tools**: 워크스페이스 폴더 선택(샌드박스 루트, `The agent can only touch files in this folder`), 도구 토글(read/list/search, write/edit, run, fetch), 셸 allow/deny 접두사(모노 textarea), fetch 도메인 목록, 최대 단계 수, 명령 타임아웃(기본 120초), 출력 상한, 환경변수 허용 목록.
  5. **Approvals**: 도구별 정책 표(Ask / Allow / Block), 워크스페이스 밖 정책(기본 Block), 현재 세션 규칙과 Revoke, `Clear session rules`, 감사 로그 열기.
  6. **Display & sound**: 배율(Auto/2–6x), LCD 격자, 색 보정, ROM 테마/글자 크기(ROM에 CAPS 전송), reduced motion, 볼륨, 베젤 on/off, Day shell, LED on/off.
  7. **Controls**: 키 재매핑 표(누른 키 캡처, 충돌 경고), 패스스루 기본값, 반복 지연.
  8. **Emulator / Link**: ROM 슬롯(GBA main / GB Lite 이후), 세이브 위치와 내보내기/가져오기, 링크 디버그(시리얼 프레임 로그, 처리량, CRC 오류 수).
  9. **About**: 앱/ROM/프로토콜 버전, 라이선스(mGBA MPL-2.0 + 소스 URL, Galmuri OFL-1.1, SDL2 zlib, zlib, gba-link-connection MIT, IBM Plex/JetBrains Mono OFL).

---

## 7. 에뮬레이터: mGBA WASM 빌드와 SIO 훅

### 7.1 코어 소스
- **업스트림 mgba-emu/mgba에는 emscripten/WASM 플랫폼이 없다**(master, 0.10, 0.9 확인).
- **thenick775/mgba `feature/wasm`**(MPL-2.0)를 포크하고 커밋을 고정한다. 포트는 `src/platform/wasm/`에 있다. SIO 코드는 업스트림 master와 동일하며, 0.11-dev의 새 `GBASIODriver` API(`start`, `finishNormal32` 등)를 쓴다.
- `@thenick775/mgba-wasm` 2.7.1(npm, 약 2.4MB)은 **커스텀 SIO 훅이 없다**(`linkLocal*` 락스텝만 있음). 따라서 1일차에 베젤, 캔버스, COOP/COEP를 확인하는 스모크 테스트용으로만 쓴다.

### 7.2 빌드
- 링크 플래그: `-pthread`, `PTHREAD_POOL_SIZE=5`, `USE_SDL=2`, `INITIAL_MEMORY=256mb`, `MODULARIZE`, `EXPORT_ES6`, `ENVIRONMENT=web,worker`, `ALLOW_TABLE_GROWTH`, WebGL2. `EXPORTED_RUNTIME_METHODS`는 FS, cwrap, addFunction, removeFunction.
- **권장: Docker Desktop(WSL2) 또는 WSL2 Ubuntu.** `emscripten/emsdk:6.0.5` → `embuilder build sdl2-mt` → `emcmake cmake` → `make install`. 산출물은 `mgba.{js,wasm,data}`, `mgba.wrapper.js`, `mgba.d.ts`.
- 네이티브 Windows 폴백: emsdk 6.0.5 + Ninja, `emcmake cmake -G Ninja …`. 커스텀 타깃의 POSIX `find … -delete`는 패치로 제거해야 한다.
- **크로스 오리진 격리 필수**(pthread 때문에 SharedArrayBuffer 필요): `tauri.conf.json`의 `app.security.headers`(v2.1+)에 COOP `same-origin`, COEP `require-corp`를 넣는다. 개발 중에는 Vite `server.headers`에도 같은 값을 넣는다. wasm 파일은 앱 번들에서 same-origin으로 서빙한다.
- **MPL-2.0 의무**: 수정하거나 추가한 mGBA 파일(`llm-sio.c`, main.c, CMake)은 MPL로 두고 소스를 공개한다(공개 포크 URL + 커밋). About/NOTICE에 MPL 전문과 저작권을 넣는다. 우리 앱, Rust, ROM 코드에는 MPL이 전염되지 않는다. 표기는 "powered by mGBA"로 하고 제품명에는 쓰지 않는다.

### 7.3 GBA 모드 선택: **NORMAL_32, 내부 클록(ROM 마스터)**
- mGBA는 **UART를 구현하지 않았다**(사이클 계산, `_sioFinish` 케이스, `writeSIOCNT`가 모두 TODO). MULTI는 필요 없는 ID/핸드셰이크 의미와 16비트 페이로드를 가져온다. 외부 클록(슬레이브) 전송은 드라이버가 클록을 흉내 내지 않으면 끝나지 않는다. 그래서 NORMAL_32 + ROM 마스터로 정했다.
- NORMAL_32는 4바이트 전이중이고 결정적이며, 실기의 LinkSPI(SPI mode 3)와 1:1로 대응한다.
- 전송 시간: 256kHz 기준 워드당 약 122µs, 2MHz 기준 약 15µs. ROM은 VBlank마다 최대 64워드를 교환한다(≈15KB/s, 토큰 스트림 대비 여유가 크다).

**드라이버 (`src/platform/wasm/llm-sio.c`)**
- `handlesMode`: NORMAL_32/NORMAL_8 → true. `connectedDevices` = 1.
- `start()`: `io[SIODATA32_LO/HI]`에서 TX 워드를 읽어 **SPSC TX 링**(wasm 힙 = SharedArrayBuffer)에 넣고, RX 링에서 꺼내 `pendingRx`에 둔다. 비어 있으면 IDLE 워드 0x00000000. `true`를 반환해 mGBA가 실제 타이밍으로 완료를 예약하게 한다.
- `finishNormal32()`: `pendingRx` 반환. `writeSIOCNT`: SI low("ready").
- `EMSCRIPTEN_KEEPALIVE llmSioAttach()`는 `core->setPeripheral(core, mPERIPH_GBA_LINK_PORT, &drv.d)`를 호출한다. `llmSioTxRingPtr()`/`llmSioRxRingPtr()`는 JS가 `HEAPU32`로 접근할 포인터를 내보낸다. `mgba.d.ts`도 확장한다.
- 드라이버가 붙어 있는 동안 `linkLocal*`은 쓰지 않는다(같은 주변장치 슬롯을 쓰기 때문).
- **동기식 `MAIN_THREAD_EM_ASM`을 전송마다 호출하는 것은 금지한다.** 에뮬 pthread가 막힌다.

**JS 브리지**
- 메인 스레드에서 매 프레임(또는 `Atomics.waitAsync`) TX 링을 비운다 → Tauri **Channel**로 Rust에 보낸다 → Rust 응답 바이트를 RX 링에 넣는다.
- 호스트가 느리면 ROM에는 idle 워드가 갈 뿐이고, 에뮬레이션은 사이클 정확도를 유지한다.

### 7.4 와이어 프로토콜
- **워드 계층**: 32비트. byte0 = 헤더(VALID, 2비트 타입, credit/ACK, seq) + 최대 3바이트 페이로드. `0x00000000`은 idle, `0xFFFFFFFF`는 장치 없음/오용(실기에서 SI가 뜬 상태).
- **패킷 계층**: `[magic|type|len|seq] + payload + CRC16`. ACK/재전송과 크레딧 윈도(ROM RX 링 2KB 보호). desync 시 `RESYNC`.
- **Rust → ROM**: `CAPS_ACK/PONG`, `LINE`(줄바꿈된 줄 + 역할 + 스타일 런 + 블록 id), `STREAM_APPEND`, `CARD_UPSERT`(id, tool, verb, arg, status, summary, preview), `PLAN_UPDATE`(goal, items[id, state, text]), `APPROVAL_REQ`(req_id, content_hash, kind, risk·reasons, target 전체, preview, facts, scope, queue_pos), `DIFF_PAGE`, `OUT_TAIL`(cmd_id, stream, lines, exit), `STATUS`(state, elapsed, step k/n), `HEARTBEAT`(1초), `ERROR`(code, text, actions), `HISTORY_PAGE`, `MODEL_LIST`, `STATE_SYNC`, `TOAST`.
- **ROM → Rust**: `PING/CAPS`, `INPUT_COMMIT`, `INPUT_COMPOSE`(데스크톱 미러), `SEND`, `SELECT_MODEL`, `APPROVAL{req_id, content_hash, allow|deny|always}`, `STOP`, `INTERRUPT{soft|kill}`, `PAUSE`, `PAGE_REQ{kind, id, offset, rows}`, `SETTINGS_CHANGED`, `FOCUS_MODE{text|joypad}`, `RESYNC`.
- **텍스트**: 와이어에서는 NFC 정규화된 UTF-8을 쓴다. 미리 해석한 gid는 보내지 않는다(Rust가 특정 폰트 빌드에 묶이기 때문).

### 7.5 GB/GBC (나중)
- `struct GBSIODriver { writeSB, writeSC }`를 쓴다. GB에는 `mPeripheral`이 없으므로 `GBSIOSetDriver(&((struct GB*)core->board)->sio, &drv.d)`로 직접 붙인다.
- `writeSB`에서 TX를 캐시하고, `writeSC`(Enable + 내부 클록)에서 push한 뒤 `pendingSB`에 RX 또는 idle(0xFF)을 넣는다.
- 처리량: DMG 약 1KB/s, CGB 고속 약 32KB/s. 같은 wasm이 두 ROM을 모두 지원한다.

### 7.6 실기 (선택, v1 범위 밖)
- GBA NORMAL_32 마스터 256kHz → **RP2040 PIO SPI 슬레이브**(mode 3, CS 없음) → USB-CDC → 같은 Rust 브리지. 3.3V라 레벨 변환은 필요 없다.
- ROM 쪽 링크 계층은 인터페이스로 분리한다. SPI32 백엔드(에뮬레이터와 Pico)를 먼저 만들고, UART(`LinkUART`, 최대 115200 ≈ 11KB/s, mGBA 미지원)는 나중에 추가한다.
- ROM 라이브러리: **afska/gba-link-connection**(MIT) `LinkSPI`.

### 7.7 폴백
- Tauri IPC가 COEP 아래에서 깨지면: 1) 단일 스레드(no-pthread) mGBA 빌드로 COOP/COEP 요구를 없앤다. 2) gbajs2(BSD-2, GBA 전용)에 약 100줄의 JS NORMAL_32 구현을 붙인다(GB 코어는 별도).

---

## 8. GBA 툴체인 결정 + 헤드리스 테스트

### 8.1 결정
- **C + devkitARM + libtonc**, devkitPro Makefile 템플릿 사용(gba-dev에 포함된 CMake 툴체인도 가능).
  - 핫패스(글리프 블릿, UTF-8 디코드, SIO ISR)는 `IWRAM_CODE` ARM으로 둔다.
  - `irq_init/irq_add(II_SERIAL, …)`, `REG_RCNT = R_MODE_NORMAL`, `REG_SIOCNT = SIO_MODE_32BIT | SION_CLK_INT | SIO_IRQ` (+`SION_2MHZ` 선택), `REG_SIODATA32`.
  - 실제 링크 처리는 gba-link-connection `LinkSPI`로 한다.
- **기각**
  - Butano 21.11.0: 텍스트가 스프라이트 기반(128개 한도)이고 엔진이 VRAM을 소유하며 Python이 필요하다. 부팅 연출에만 쓰는 것도 비권장.
  - agb 0.25(Rust): nightly가 필요하고 CJK 폰트 처리를 검증하지 못했다. 나중에 재평가.
  - felixjones/gba-toolchain: devkitPro CMake가 대체한다.
  - libgba 단독: TTE와 `irq_add`가 없다.
- **에셋 파이프라인(Node 24, Python 불필요)**
  - `tools/fontconv`: BDF → C 배열, 폭 테이블, 범위 테이블, `font_metrics.json` + `font_hash`.
  - `tools/palgen`: 테마 JSON → RGB555 표, 감마 리프트 변형, CSS 토큰.
  - 이미지 → 타일은 grit(gba-dev) 또는 Node 스크립트.
- **ROM 헤더**: `gbafix`. 타이틀은 작업명 슬롯이다. 헤더 로고 영역은 하드웨어 요구에 따라 홈브루 관례대로 처리한다(미결 사항 참고).
- **레포 구조(안)**: `rom/`(C), `tools/`(Node), `bridge/`(Rust 크레이트: ai adapters, agent runtime, wrap, protocol), `app/`(Tauri + Vite TS), `third_party/mgba`(포크 서브모듈), `fonts/`(Galmuri BDF + OFL).

### 8.2 헤드리스 테스트
1. **스크린샷 골든 테스트**
   - **mGBA nightly** 사용. 0.10.5 안정판의 Qt 프론트엔드에는 `--script`가 없다.
   - `SDL_AUDIODRIVER=dummy mGBA.exe --script tests/shot.lua build/app.gba`
   - Lua: `callbacks:add("frame", …)`로 프레임을 세고, `emu:setKeys/addKey`로 키를 주입하고, `emu:screenshot("out/NNN.png")`를 찍고, DONE 마커 파일을 쓴다. 외부 Node 러너가 마커를 확인한 뒤 프로세스를 종료한다(스크립트 안에서 종료하는 방식은 불안정).
   - Node에서 `pixelmatch`로 골든 PNG와 비교한다.
2. **프로토콜 주입**
   - Lua에는 SIO 훅이 없다. 그래서 ROM 테스트 빌드(`-DTEST_MAILBOX`)에서 EWRAM의 알려진 심볼(`.map`으로 주소 해석)에 디버그 메일박스를 두고, Lua `emu:write8/32`로 패킷을 직접 주입한다.
   - 대상: 스트리밍, 승인, diff 페이지, 오류 시나리오 픽스처.
3. **줄바꿈 동등성**
   - 공유 픽스처(한/영 혼합, 경로, 문장부호)에 대해 Rust `wrap()`의 출력과 ROM 테스트 모드가 SRAM에 덤프한 줄바꿈 결과를 비교한다(Lua `read8`로 회수). 차이가 있으면 CI 실패.
4. **장기 계획**: 데스크톱과 **같은 mGBA-WASM(llm-sio 포함)**을 Playwright 또는 Node에서 구동하고 목(mock) 브리지를 붙여 E2E 스크린샷과 직렬 경로를 함께 검증한다.
5. **선택**: mGBA ROM-test 프론트엔드(`-S SWI`, `-R reg`)로 ROM 내 C 유닛 테스트를 한다. 소스 빌드와 호스트 C 컴파일러가 필요하므로 후순위.

---

## 9. 설치 항목 (중복 제거)

| 이름 | URL | 크기(추정) | 이유 |
|---|---|---|---|
| devkitPro installer (GBA Development만 선택: devkitARM, libtonc, libgba, maxmod, gba-tools/gbafix, grit, CMake 파일, MSYS2+make) | https://github.com/devkitPro/installer/releases/download/v3.0.3/devkitProUpdater-3.0.3.exe | 부트스트래퍼 196KB, 설치 수백 MB | ROM 빌드. 설치 직후 devkitPro MSYS2에서 `pacman -Syu`, `dkp-pacman -Sg gba-dev`로 구성 확인 |
| Rust (rustup, stable MSVC 툴체인) | https://rustup.rs | 약 1–1.5GB | Tauri 백엔드와 브리지 |
| Visual Studio 2022 Build Tools (Desktop C++ 워크로드) | https://visualstudio.microsoft.com/visual-cpp-build-tools/ | 약 2–6GB | Rust MSVC 링커, Tauri 빌드. 향후 mgba-headless 빌드용 호스트 C 컴파일러 겸용 |
| WebView2 Runtime | Windows 11 기본 포함 (확인만) | — | Tauri 웹뷰 |
| Tauri CLI v2 | `pnpm add -D @tauri-apps/cli` | 약 수십 MB | 앱 스캐폴드와 빌드 |
| Docker Desktop (WSL2 백엔드) 또는 WSL2 Ubuntu | https://docs.docker.com/desktop/setup/install/windows-install/ | 약 2–4GB(emsdk 이미지 포함) | mGBA WASM 포크의 공식 재현 빌드(emsdk 6.0.5) |
| (대안) emsdk + Ninja | https://github.com/emscripten-core/emsdk · https://github.com/ninja-build/ninja/releases | 약 1–1.5GB + 0.5MB | Docker 없이 네이티브로 빌드할 때만. `find` 타깃 패치 필요 |
| thenick775/mgba `feature/wasm` (포크, 서브모듈) | https://github.com/thenick775/mgba/tree/feature/wasm | 약 100MB | 유일하게 유지보수되는 mGBA WASM 포트. `llm-sio.c` 추가 |
| @thenick775/mgba-wasm (선택) | https://www.npmjs.com/package/@thenick775/mgba-wasm | 약 2.4MB | 커스텀 빌드 전 베젤/COOP-COEP 스모크 테스트 |
| mGBA 0.10.5 win64 | https://github.com/mgba-emu/mgba/releases/download/0.10.5/mGBA-0.10.5-win64.7z | 14.2MB | 수동 테스트, GDB 스텁, Lua 콘솔 |
| mGBA nightly win64 | https://s3.amazonaws.com/mgba/mGBA-build-latest-win64.7z | 약 15MB | `--script` 헤드리스 스크린샷 |
| Galmuri v2.40.4 (BDF, OFL) | https://github.com/quiple/galmuri/releases/tag/v2.40.4 | zip 19.9MB(필요한 것: Galmuri7/9/11.bdf, GalmuriMono7/9.bdf, ofl.md) | ROM 폰트 원본과 웹 헤더 폰트 |
| gba-link-connection (헤더, 서브모듈) | https://github.com/afska/gba-link-connection | 1MB 미만 | ROM 쪽 LinkSPI(MIT) |
| 웹 폰트: IBM Plex Sans, JetBrains Mono, Pretendard | fontsource npm 패키지 | 수 MB | 설정 모달 UI (OFL) |
| 7-Zip (없다면) | https://www.7-zip.org | 약 1.5MB | mGBA `.7z` 압축 해제 |
| (불필요) Python | — | — | libtonc 경로에서는 불필요. ui-ux-pro-max 검색 스크립트를 다시 돌릴 때만 선택 |

---

## 10. 미결 사항
1. **Tauri IPC와 COEP `require-corp` 호환성**: WebView2에서 커스텀 `ipc://` 응답에 헤더가 적용되지 않는 문제를 1일차 스파이크로 확인해야 한다. 실패하면 단일 스레드 mGBA 빌드로 간다.
2. **포크 커밋과 emsdk 버전 고정**, 네이티브 Windows 빌드 패치 범위.
3. **코드 모노 셀 폭**(GalmuriMono7과 Mono9 중 무엇을 쓸지, CW 5px인지 6px인지)과 그에 따른 diff/OUT 열 수(35~42). 폰트 변환기로 측정한 뒤 확정한다.
4. **기본 밀도 검증**: Normal 9(10행) vs Compact 7(12행). 원래 목표인 16~20행에는 못 미치므로, 데스크톱 3x에서 한국어 사용자 판독성 테스트로 정한다. 최악 음절(뷁, 쀍)을 미리 확인한다.
5. **VRAM 예산 실측**: 약 62/64KB. OSK, 시트, 메뉴가 모두 BG1 600타일 안에 들어가는지 초기에 측정해야 한다.
6. **CPU 예산**: 스트리밍, 스크롤, SIO가 겹칠 때 20글리프/f 예산이 맞는지 실측한다.
7. **프로젝트 최종 이름**: 폴더는 `llm-boy-advance`로 정했다. 단 여러 제안이 "Boy/Advance"처럼 Nintendo 상표에서 파생된 표현의 리스크를 지적했으므로 공개 배포 전에 검토가 필요하다. ROM 헤더 타이틀, 워드마크, 베젤 각인은 교체 가능한 슬롯으로 유지한다.
8. **ROM 헤더 로고 영역 처리**(배포 빌드): 홈브루 관례를 확인한다.
9. **실기 어댑터**: RP2040 PIO SPI 슬레이브와 ESP32-S3 중 무엇을 쓸지, v1에 포함할지(현재 판단은 에뮬레이터 전용, 실기는 "감성용" 보너스).
10. **로컬 소형 모델의 도구 호출 품질**: 도구 미지원 모델의 compat(ReAct/JSON) 모드를 기본으로 허용할지, 단계 한도 기본값을 얼마로 할지.
11. **런타임별 메타데이터 차이**(Ollama와 OpenAI 호환 `/v1/models`): `—` 표시가 많아도 UI가 고장 나 보이지 않는지 확인한다.
12. **세이브 상태와 SIO 드라이버**: `loadState/saveState` 없이 로드 시 프로토콜만 리셋하는 것으로 충분한지 확인한다.
13. **GB 코어의 `writeSB` 시점 의존성**: GB Lite를 시작할 때 확인한다.
14. **데스크톱 IME**: WebView2에서 한국어 조합 이벤트가 두 번 커밋되거나 음절 중간에 도착하지 않는지 두벌식 IME로 검증한다.
15. **ui-ux-pro-max 스킬 산출물**: Python이 없어 `search.py`의 디자인 시스템 추론은 돌리지 못했다. CSV를 직접 조회한 결과만 반영했고, 원하면 Python 설치 후 다시 실행한다.
