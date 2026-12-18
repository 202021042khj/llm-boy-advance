# LLM Boy Advance 통합 스펙 v1

> 레포: `llm-boy-advance`. 대상: 네이티브 `.gba` ROM(ARM7TDMI 16.78MHz, C + devkitARM + libtonc)과 Tauri v2 데스크톱 앱(mGBA WASM 내장 + Rust 브리지).
> 1차 사용처는 데스크톱 에뮬레이터 앱이다. 단, ROM은 에뮬레이터의 관대함에 기대지 않고 실기 타이밍 규칙을 지키는 진짜 `.gba`로 만든다.
> GB/GBC Lite ROM은 나중에 같은 브리지와 같은 mGBA WASM 위에 추가한다. DS 에디션은 범위 밖이다.

---

## 0. 결정 요약

아래 결정은 소스 문서(`gba-ui-tech-spec-v1-draft.md`, `gb-lite-spec-v1.md`, critique)보다 우선한다.

| # | 영역 | 결정 | 비고 |
|---|---|---|---|
| 1 | 이름/범위 | 프로젝트명 **LLM Boy Advance**(repo `llm-boy-advance`). 첫 ROM은 **GBA `.gba`**(C + devkitARM + libtonc). GB/GBC Lite ROM은 나중 | 에뮬레이터는 **mGBA WASM 하나**(`thenick775/mgba` `feature/wasm` 포크, `third_party/mgba` @86d7481) |
| 2 | 앱 셸 | **Tauri v2** + Rust 브리지. 프론트는 Vite + TS | SIO 바이트 중계: JS→Rust는 raw 바이너리 `invoke`(`sio_tx`), Rust→JS는 `tauri::ipc::Channel`(Channel은 Rust→프론트 단방향). SharedArrayBuffer용 COOP/COEP는 Tauri v2 `app.security.headers`로 설정 |
| 3 | 실기 규칙 | ROM은 SIO 핸드셰이크, 전송 완료 IRQ 대기, 타임아웃/재동기화, VRAM/OAM 갱신은 VBlank 안에서만. 에뮬레이터 관대함 의존 금지 | 에뮬레이터 SIO 훅은 **실제 전송 타이밍 유지**(즉시 주입 금지). mGBA가 완료를 예약하게 둔다 |
| 4 | 실기 경로 | 브리지 하드웨어는 만들지 않지만 경로는 연다: **RP2040 PIO SPI 슬레이브 → USB-CDC → 같은 Rust 브리지** | Rust 전송 계층 교체형: `EmulatorHook` / `SerialPort(COM)` |
| 5 | 링크 모드 | **NORMAL_32, ROM = 내부 클록 마스터**. UART 기각(mGBA 미구현). 기본 클록 **256kHz**(실기 케이블 기준), 2MHz는 에뮬레이터 전용 옵션 | ROM 링크 계층은 인터페이스 뒤에. 구현은 gba-link-connection `LinkSPI`(MIT, `third_party/gba-link-connection`). 슬레이브 준비 핸드셰이크(LinkSPI wait 모드: 마스터는 슬레이브가 SO로 준비를 알릴 때까지 클록을 내지 않음)를 켠다 |
| 6 | 언어 | **한국어 / 영어 / 일본어**를 표시와 입력 모두 지원 | UI 언어 3종 선택 |
| 7 | 폰트 | **Galmuri** 계열(OFL 1.1) ROM 내장: Galmuri7/9/11/Mono7/Mono9 | 모든 컷에 ASCII 95, 한글 11,172, 히라가나 92, 가타카나 95, 한자 약 6,360–6,477, 전각 169자 확인됨 |
| 8 | OSK 레이어 | EN QWERTY / 한 두벌식 / かな(50음 격자, 탁점·반탁점 토글, 작은 가나, Shift로 히라↔가타) / 123 | 한자 변환: ROM이 가나 읽기 전송 → Rust가 후보 반환 → GBA에 표시. 오프라인이면 가나만 |
| 9 | OSK 버튼 | **A=입력, B=⌫, L=Shift, R=Space, SELECT=레이어 순환, START=전송** | 모든 레이어 공통 |
| 10 | 데스크톱 입력 | OS IME 결과 텍스트를 그대로 ROM으로 전달 | `INPUT_COMPOSE` / `INPUT_COMMIT` |
| 11 | 글리프 협상 | `HELLO/CAPS`에 지원 스크립트 비트마스크를 싣는다. Rust가 미지원 글리프를 치환 | GB Lite처럼 한글/한자 없는 ROM 대비 |
| 12 | 에이전트 | Claude Code 수준 도구: `read`/`list`/`search`/`write`/`edit`/`run_command`/`web_fetch`, 워크스페이스 샌드박스 | 정책 집행은 Rust가 ROM과 독립적으로 수행 |
| 13 | 승인 | **콘솔 화면에서만** 승인. A=허용 / B=거부 / R 홀드=이 세션 동안 항상. HIGH 위험은 A 홀드, "항상" 없음 | 데스크톱 UI는 읽기 전용 미러. 데스크톱 정책의 `Allow`는 승인이 아니라 사전 정책이며 HIGH 위험에는 설정할 수 없다 |
| 14 | 모델 무관 | 네이티브 tool calling(Anthropic, OpenAI 호환, Ollama, Gemini) + 도구 미지원 모델용 텍스트 폴백 프로토콜 | |
| 15 | 프로바이더 | 범용 OpenAI 호환 어댑터(oMLX, LM Studio, llama.cpp, vLLM, Jan, KoboldCpp, mlx 서버) + Ollama 네이티브 + 클라우드(Claude, OpenAI, Gemini) | 기본 포트 자동 탐색 + 커스텀 엔드포인트 |
| 16 | 트레이드 드레스 | Nintendo 마크, 로고, 기기 외형 사용 금지 | 베젤은 오리지널 디자인. 프로젝트명 `LLM Boy Advance`는 오리지널 서체의 평문 워드마크로만 쓰고 Nintendo 로고타입을 흉내 내지 않는다. UI에 단독 `GAME BOY`/`GBA` 제품명 표기는 쓰지 않는다(파일 확장자 `.gba` 표기는 허용) |
| 17 | 툴체인(M0 완료) | 사내망에서 devkitPro 패키지 서버 차단 → **Docker `devkitpro/devkitarm:latest`** 안에서 빌드(`scripts/build-rom.ps1`). mGBA 0.10.5 + nightly(0.11-9234)를 `tools/`에 둠. `scripts/smoke-rom.ps1`로 스모크 스크린샷 | WASM 빌드 이미지 `emscripten/emsdk:6.0.5` 준비됨. Rust, VS Build Tools는 미설치 |

---

## 1. 시스템 개요

### 1.1 구성 요소

| 계층 | 위치 | 역할 |
|---|---|---|
| **ROM** | `rom/` (C, devkitARM, libtonc) | 240×160 UI, VWF 텍스트(Galmuri), OSK, 링크 계층(`link_if` → `LinkSPI` 백엔드), SRAM 32KB 세이브(ROM에 `SRAM_V` 세이브 타입 ID 문자열 포함, SRAM은 8비트 단위로만 접근). Rust의 페이저 역할만 한다 |
| **링크 포트** | NORMAL_32, ROM 마스터 | 4바이트 전이중 워드. 256kHz 기준 워드당 비트 시간 125µs(+핸드셰이크·ISR 오버헤드), 2MHz 기준 약 16µs. 프레임당 최대 64워드 예산(프레임 전체에 분산, VBlank에 몰지 않음). 마스터가 클록을 쥐므로 ISR이 늦어져도 오버런은 없고 다음 전송이 늦어질 뿐이다 |
| **mGBA WASM** | `third_party/mgba` 포크, `src/platform/wasm/llm-sio.c` | `GBASIODriver`로 링크 포트를 잡는다. 전송 시작 콜백에서 TX 워드를 SPSC TX 링(SharedArrayBuffer)에 넣고 RX 링에서 꺼낸 값을 응답으로 둔 뒤, 완료는 **mGBA 스케줄러가 실제 전송 시간 후 완료 IRQ를 예약**하게 한다(즉시 완료 금지). 정확한 콜백 이름/시그니처는 포크 @86d7481의 `GBASIODriver` 정의를 따른다(M1에서 확인). 링이 비어 있으면 idle `0x00000000` |
| **JS 브리지** | `app/` (Vite TS) | 메인 스레드가 매 프레임(또는 `Atomics.waitAsync`) TX 링을 비워 raw 바이너리 `invoke`로 Rust에 보낸다. Rust 응답은 `Channel`로 받아 RX 링에 채운다. 호스트가 느리면 ROM은 idle 워드만 받는다(프로토콜은 응답이 몇 워드 늦게 오는 것을 전제로 하고 락스텝을 가정하지 않는다) |
| **Rust 브리지** | `bridge/` 크레이트 + Tauri 커맨드 | 전송(`Transport` 트레이트), 워드/패킷 계층(CRC16, ACK, 크레딧, RESYNC), 줄바꿈(`wrap()`, `font_hash`), 세션/기록 보관, 에이전트 런타임, 정책·승인 집행, 프로바이더 어댑터 |
| **프로바이더** | `bridge::ai` | OpenAI 호환 범용, Ollama 네이티브, Anthropic, Gemini. 네이티브 tool calling 또는 텍스트 폴백 |
| **도구** | `bridge::tools` | `read`, `list`, `search`, `write`, `edit`, `run_command`, `web_fetch`. 워크스페이스 루트 샌드박스 |
| **COM 전송(선택)** | `bridge::transport::serial` | RP2040 PIO SPI 슬레이브(mode 3, CS 없음, 3.3V) → USB-CDC. 같은 워드 스트림을 그대로 운반 |

### 1.2 다이어그램

```mermaid
flowchart LR
    subgraph ROM[".gba ROM (C / devkitARM / libtonc)"]
        UI["240x160 UI\nVWF Galmuri / OSK KO·EN·JA"]
        LinkIf["link_if\n(LinkSPI backend)"]
        UI <--> LinkIf
    end

    subgraph WebView["Tauri v2 WebView"]
        subgraph MGBA["mGBA WASM (pthread, COOP/COEP)"]
            SIO["llm-sio.c\nGBASIODriver NORMAL_32\n실제 전송 타이밍 유지"]
            Rings["SPSC TX/RX ring\n(SharedArrayBuffer)"]
            SIO <--> Rings
        end
        JS["JS bridge\n매 프레임 링 드레인"]
        Bezel["베젤 셸 / 설정 모달\nPC keys / IME"]
        Rings <--> JS
        Bezel --> JS
    end

    subgraph Rust["Rust bridge (Tauri backend)"]
        Transport{{"Transport trait"}}
        Proto["word/packet layer\nCRC16 · ACK · credit · RESYNC"]
        Session["session · history · wrap()\nkana→kanji candidates"]
        Agent["agent runtime\npolicy · approvals · audit"]
        Providers["providers\nOpenAI-compat · Ollama\nAnthropic · OpenAI · Gemini"]
        Tools["tools\nread/list/search/write/edit\nrun_command/web_fetch"]
        Transport <--> Proto <--> Session <--> Agent
        Agent <--> Providers
        Agent <--> Tools
    end

    LinkIf <-->|"NORMAL_32 SIO\nROM = internal clock master"| SIO
    JS <-->|"invoke (raw bytes) / Channel"| Transport

    subgraph HW["실기 경로 (선택, v1 미구현)"]
        Cart["실기 GBA + 같은 .gba"]
        Pico["RP2040 PIO SPI slave\nmode 3, 3.3V"]
        Cart <-->|"link cable NORMAL_32 256kHz"| Pico
    end
    Pico <-->|"USB-CDC (COM port)"| Transport
```

### 1.3 경계 규칙
- **진실의 원천은 Rust.** 대화 기록, diff, 명령 출력 전문, 정책, 승인 상태는 Rust가 보관한다. ROM은 보이는 범위와 링 버퍼(RX 2KB)만 들고 `PAGE_REQ`로 필요할 때 받는다.
- **비밀값은 ROM으로 가지 않는다.** API 키와 커스텀 엔드포인트의 추가 헤더 값(예: `Authorization`)은 OS 키체인에만 있고 와이어, 로그, 감사 로그, 웹뷰에 실리지 않는다. `run_command` 자식 프로세스는 허용 목록으로 걸러진 환경변수만 받는다(키 상속 금지).
- **웹뷰는 신뢰 경계 안쪽이다.** 웹뷰는 에뮬레이터 키 입력을 만들 수 있으므로, 웹뷰가 뚫리면 승인도 뚫린다. 모델 출력, 도구 결과, diff, 명령 출력은 웹뷰(팝아웃 포함)에서 **텍스트로만** 렌더한다(`textContent`, HTML/Markdown→HTML 금지). 엄격한 CSP(원격 스크립트 금지), Tauri capability는 필요한 커맨드만 허용한다.
- **Transport 교체 가능.** `EmulatorHook`(Tauri Channel)과 `SerialPort`(COM)는 같은 32비트 워드 스트림을 운반한다. 상위 계층은 어느 쪽인지 모른다. 워드 `0x00000000`은 idle, `0xFFFFFFFF`는 장치 없음(실기에서 SI가 뜬 상태).
- **ROM은 실기 규칙대로 동작한다.** 전송은 IRQ 완료 후에만 다음 워드를 쓰고, 응답 없음은 타임아웃 후 `RESYNC`로 복구한다. 에뮬레이터에서 통과한 ROM이 실기에서도 같은 순서로 동작해야 한다. 슬레이브 준비 신호가 없으면 마스터는 클록을 내지 않고 타임아웃으로 간다(`0xFFFFFFFF` 연속 수신도 링크 없음으로 처리).
- **텍스트는 NFC UTF-8.** gid를 와이어로 보내지 않는다. `HELLO/CAPS`의 스크립트 비트마스크(Latin/Hangul/Kana/Kanji 등)를 보고 Rust가 미지원 글리프를 치환한다.

---

## 2. UI 디자인 원칙

### 2.1 확정 원칙
1. **장식보다 판독성.** 본문 대비는 4.5:1 이상(목표 10:1). 한글·일본어 본문은 Galmuri9(10px 어드밴스)보다 작게 쓰지 않는다. 색만으로 상태를 전달하지 않고 글리프나 텍스트를 함께 쓴다(`+/-`, `ok/ERR`, `[L]/[C]`, `✓▸·✕`).
2. **한 화면에 포커스는 하나.** 포커스는 반전 바, 앰버 포커스 프레임 스프라이트, 캐럿 중 하나로 늘 보인다.
3. **버튼 문법은 모든 화면에서 같다.**
   - `A` 확인/열기 (OSK에서는 입력)
   - `B` 뒤로/취소/거부. B는 아무것도 파괴하지 않는다(OSK에서는 ⌫, 입력줄 안의 글자만 지운다).
   - `START` 전송/커밋
   - `SELECT` 보조 동작(메뉴, 전체 보기, OSK 레이어 순환)
   - `L/R` 큰 덩어리 단위 이동(패널, 그룹, 헝크). OSK에서는 L=Shift, R=Space
   - D-pad 이동/스크롤
   - 하단 힌트 바에는 지금 동작하는 3~4개 행동만 표시한다.
4. **콘텐츠가 크롬보다 우선.** 말풍선과 박스 패널은 쓰지 않는다. 화자는 거터 글리프로 구분한다: `›` 사용자, 무표시 모델, `◆` 읽기계 도구, `±` 편집, `$` 명령, `!` 오류, `◌` 대기열, `⏸` 승인 대기, `◼` 중단.
5. **하나의 골격.** 목록과 로그 화면은 STATUS / BODY / RULE / INPUT·DETAIL / HINT 골격을 공유한다. 구조적 변화는 에이전트 산출물(카드, 시트, diff)에만 준다.
6. **강조색은 앰버 하나.** 현재 위치(포커스/캐럿), 내 것(사용자 표시), 나를 기다리는 것(승인), 살아있는 것(링크/스피너)에만 쓴다. diff의 녹/적은 콘텐츠 안의 의미색이다.
7. **정직한 데이터.** 크기, 양자화, 컨텍스트, tok/s, 지연, 경과시간은 브리지가 실제로 보고한 값만 보인다. 없으면 `—`. 승인 화면의 사실 정보도 추측하지 않는다(`net: unknown`).
8. **스피너 대신 스트리밍.** 토큰이 도착한 프레임에 그린다. 스피너는 첫 토큰 전이나 도구 실행 중에만 쓰고 경과 초를 함께 표시한다.
9. **애니메이션 양은 빈도에 반비례.**
   - 하루 수백 번(커서, 키 입력, OSK 레이어·Shift·탁점 토글, 설정값 변경): 애니메이션 없이 즉시.
   - 수십 번(키보드 열기, 줄 스크롤): 4프레임 이하.
   - 가끔(시트, 화면 전환): 6~8프레임.
   - 드문 일(부팅, 긴 작업 완료)에만 연출.
   - 퇴장은 등장보다 빠르게, 확정은 취소보다 느리게.
10. **승인에는 의도된 마찰.**
    - B는 즉시 거부(잠금 없음). 단 시트가 뜨기 전부터 눌려 있던 B(예: ⌫ 반복 중)는 무시하고 fresh edge만 인정한다.
    - A는 시트가 뜬 뒤 18프레임 잠그고, 그 뒤에도 새로 누른 입력(fresh edge)만 받는다.
    - "이 세션 동안 항상 허용"은 R 45f 홀드.
    - HIGH 위험은 A 30f 홀드이며 "항상" 옵션이 없다.
    - 승인 대상(경로/명령)은 절대 잘라서 보이지 않는다(줄바꿈해서 전부 표시).
    - 승인은 **콘솔에서만** 받는다. 링크가 끊기면 Rust가 대기 중 승인을 자동 거부한다. 창 최소화로 인한 일시정지는 끊김이 아니며, 복귀 시 승인 시트는 18f 잠금을 다시 건다.
    - 승인 응답은 `req_id + content_hash`에 묶인다. Rust는 해당 세션의 도구 프로세스(`run_command` 자식 포함)가 살아 있는 동안 도착한 승인 응답을 받지 않는다(도구 실행은 직렬, 에이전트가 만든 합성 키 입력으로 자기 승인을 누르는 경로 차단).
11. **복잡한 일은 데스크톱에서.** API 키, 엔드포인트, 워크스페이스 루트, 광범위한 정책은 데스크톱 설정에서만 다룬다. 기기에서는 정책을 더 엄격하게만 바꿀 수 있다.
12. **Rust가 진실의 원천이고 ROM은 페이저.** 정책 집행도 Rust가 ROM과 독립적으로 한다(클라이언트를 신뢰하지 않음).
13. **세 언어는 동등.** UI 문자열은 ko/en/ja 세 벌을 같은 폭 예산에 맞춘다. 레이아웃은 가장 긴 번역 기준으로 검증하고, 넘치면 문구를 줄인다(폰트 축소 금지). 일본어 한자 미지원 글리프는 Rust가 가나 또는 `〓`로 치환한다.
14. **트레이드 드레스 회피.** Nintendo 마크, 로고(로고타입 포함), 단독 "GAME BOY"/"GAME BOY ADVANCE"/"GBA" 제품명 표기, 실루엣, 버튼 배치, 원본 배색을 쓰지 않는다. 프로젝트명 `LLM Boy Advance`는 결정 #1이므로 쓰되, 오리지널 서체의 평문 워드마크로만 쓴다.

### 2.2 스킬별 기여
| 스킬 | 채택한 것 |
|---|---|
| **ui-ux-pro-max** (styles #52/#73, colors #81, UX #28/#32/#35/#78/#80/#92/#93/#99) | 대비/포커스/색 비의존, 힌트 바 상시 표시, 타자기 스트리밍(#93), `[L]/[C]` AI 라벨(#92), 오류는 복구 행동 제시(#80), reduced motion(#99), HIGH 위험 hold-A와 "항상" 금지, `req_id + content_hash` 바인딩, 하트비트 워치독, CHAT/PLAN/OUT 3패널, 데스크톱 설정 폼 규칙(라벨 상시, 필드 옆 오류, Test의 로딩→결과) |
| **frontend-design** | 링크 포트를 정체성으로: 부팅 링크 다이어그램과 베젤 **링크 LED**가 시그니처. 대담함은 한 곳(도구 카드 좌측 탭). 문장형 표기. Paper 테마. 승인 무장 지연. 연속 읽기 카드를 그룹 카드로 접기. 실행 중 조향 메시지 큐잉. SRAM 초안 저장 |
| **hallmark** | 기본 팔레트(따뜻한 그래파이트 + 단일 앰버), 공통 골격, 정직한 데이터(`—`), 거터 글리프 어휘, 18f 잠금과 입력 배출, B 즉시 거부, 링크 끊김 시 자동 거부, 기기 정책은 "더 엄격하게만", 프로즈/코드 두 서체 규칙, 이탤릭/장식 금지 |
| **emil-design-eng** | 빈도 기반 모션, LUT 이징(ease-in 금지), 비대칭 타이밍(hold 확정은 느리게, 해제 복귀 6f), fresh-edge 입력, 따라잡기 타자기 공식, 모달 중 토스트 일시정지, 목록 갱신 시 선택을 id로 유지, 드문 전환에만 MOSAIC, "데스크톱으로 보내기" 팝아웃, 카드의 영구 감사 표식(`✓ allowed`/`✗ denied`) |

### 2.3 충돌 해소
| 쟁점 | 제안들 | 결정 및 근거 |
|---|---|---|
| 기본 팔레트 | 인광 녹색 / 블루프린트 페이퍼 / 앰버 그래파이트 / 슬레이트 | 기본 **Graphite(앰버 그래파이트)**. 녹색 인광은 클리셰. 데스크톱(백라이트)이 주 사용처라 어두운 테마가 기본. **Paper**(비백라이트 실기/주간), **Phosphor**(선택), **High Contrast**(접근성). 테마 전환은 팔레트 RAM 스왑만, 레이아웃 불변 |
| 본문 크기 | 11px / 9px / 11px / 9px | 기본 **Normal = Galmuri9(줄 12px, 본문 10행)**. 세로 예산(OSK 닫힘): STATUS 12 + BODY 120 + RULE 1 + INPUT 12 + HINT 12 = 157px ≤ 160. OSK가 열리면 BODY 행 수를 줄여 같은 160px 안에 맞춘다(겹침 금지). Compact = Galmuri7(10px, 12행, 라틴 위주 화면 권장), Large = Galmuri11(14px, 8행). 3배 확대 기준 9px이 판독 가능 |
| 줄바꿈 주체 | Rust(공유 메트릭) / ROM | **Rust가 1차 줄바꿈**. 같은 BDF에서 빌드 시 만든 메트릭과 `font_hash` 사용. ROM은 입력줄과 자체 UI 문자열만 줄바꿈하고 222px 하드 클립 안전망. 해시 불일치 시 ROM 로컬 줄바꿈 폴백. 일본어는 금칙(행두 `、。」ー` 등) 처리를 Rust `wrap()`에 포함 |
| "항상 허용" 제스처 | R 탭 / R 1초 홀드 / A 두 번 | **R 45f 홀드** + 채움 바. 모든 위험 확정은 hold로 통일 |
| 스트림 중지 | B 두 번 / B 홀드 | **B 30f 홀드**(채움 바). 짧은 B는 "길게 눌러 중지" 힌트만. OSK가 열려 있고 입력줄이 비어 있지 않으면 B 홀드는 ⌫ 반복이고 중지가 아니다(입력줄이 비었거나 OSK가 닫혀 있을 때만 중지) |
| L/R 의미 | 탭 / 페이지 / 블록 / 그룹 | "큰 덩어리 이동"으로 통일: 에이전트 화면은 **패널 전환(LOG→PLAN→OUT)**, 모델 선택은 그룹, diff는 헝크. 페이지는 `SELECT+↑↓`. 블록 이동은 로그 아이템 커서(↑↓). 예외: OSK가 열려 있으면 L/R은 OSK가 소유 |
| OSK 버튼 | B=⌫ / L=⌫ 등 | **A=입력, B=⌫, L=Shift, R=Space, SELECT=레이어 순환(EN→한→かな→123→EN), START=전송**. かな 레이어에서 Shift는 히라가나↔가타카나, 탁점/반탁점/작은 가나는 격자 안의 토글 키(`゛` `゜` `小`) |
| 한자 변환 | ROM 사전 / 호스트 | **호스트 변환**. ROM은 가나 읽기를 보내고 Rust가 후보 목록을 반환, ROM이 OSK 위 후보 줄에 표시한다. OSK 맨 윗줄에서 ↑로 후보 줄에 들어가 ←→로 고르고 A로 확정, ↓로 키보드 복귀(후보 줄 밖의 ←→는 OSK 커서 이동). 후보 응답은 `req_id`로 묶어 읽기가 바뀐 뒤 도착한 늦은 응답은 버린다. 링크 오프라인이면 가나 그대로 입력(후보 줄 숨김). 사전을 ROM에 넣지 않는다 |
| 효과음 기본값 | On / Quiet | **Quiet**(승인, 오류, 링크 복구만). 키 클릭은 All에서만 |
| 워크스페이스 밖 경로 | 차단 / 1회 허용 | 기본 **Rust가 차단**하고 오류 카드. 데스크톱 정책에서 허용했을 때만 HIGH 위험 승인으로 올라오며 1회 허용만 가능. 판정은 **정규화 후 최종 경로**로 한다(심볼릭 링크·정션·8.3 짧은 이름 해석, 대소문자 무시 비교). UNC(`\\server\`), `\\?\`·`\\.\` 장치 경로, 예약 장치명(`CON`, `NUL` 등), ADS(`file:stream`)는 거부. 워크스페이스 루트로 드라이브 루트, 사용자 홈, 앱 데이터/설정 폴더를 포함하는 경로는 설정할 수 없다(에이전트가 자기 정책 파일을 고치는 경로 차단). `run_command`는 경로 샌드박스 밖에서 사용자 권한으로 돈다는 점을 UI에 숨기지 않는다 |
| 데스크톱에서 승인 | 콘솔 전용 / 먼저 온 쪽 | **승인 경로는 콘솔 하나**. 데스크톱 상태 스트립은 읽기 전용 미러이고 승인 버튼이 없다. PC 키보드는 조이패드 매핑(기본 X=A, Z=B)을 거쳐 콘솔 버튼으로만 전달된다. 승인 시트가 뜨면 ROM은 입력 포커스를 해제하므로 텍스트 모드는 자동으로 조이패드 모드로 바뀐다(Enter가 텍스트 전송으로 새거나 A로 오인되지 않음) |
| SIO 모드 | Normal32 / UART / Link 설정 | v1은 **NORMAL_32, ROM 마스터**만. 설정에서 모드 선택 항목 제거 |
| 세이브 매체 | SRAM 32KB / Flash 64KB | **SRAM 32KB**. 설정, 초안, 마지막 모델, UI 언어, 최근 채팅 제목 8개 |
| 대문자 표기 | ALL CAPS 칩 / 문장형 | 크롬의 짧은 상태어(`CHAT`, `PLAN`, `RUN`)만 대문자, 문장과 힌트는 문장형. UI 언어 ko/en/ja 선택. 목업은 영어로 폭을 확인하고 ko/ja 문자열도 같은 폭에 맞춘다 |

---

## 6. 모션 / 피드백

모든 시간은 프레임 단위(59.73Hz). 이징은 ROM LUT: OUT = cubic-bezier(.23,1,.32,1) 샘플, INOUT, LIN. **ease-in은 쓰지 않는다.** 모든 VRAM/OAM/팔레트·BLDY/MOSAIC 레지스터 변경은 VBlank 안에서 반영한다.

**실기 그리기 규칙**
- VWF 글리프 렌더는 VBlank 밖에서 EWRAM/IWRAM 섀도 타일 버퍼에 하고, VBlank 핸들러는 더러운 타일만 DMA3로 VRAM에 올린다. VBlank는 68라인(약 83,776사이클, 약 5ms)이므로 **VBlank당 업로드 상한 8KB**(4bpp 타일 256개)를 두고 남은 분량은 다음 프레임으로 넘긴다. 전체 화면 플러시(30×20=600타일, 19.2KB)는 3프레임에 나눠 올린다.
- OAM은 128개 엔트리 섀도 버퍼를 VBlank에 통째로 DMA한다. 동시 사용 스프라이트 예산은 64개 이하(포커스 프레임, 홀드 바, 스피너, 캐럿 등).
- BG VRAM 64KB 안에서 텍스트 레이어 타일, OSK 타일, 스크린 블록을 고정 배치한다(세부 맵은 ROM 절에서). 팔레트는 BG 16×16 + OBJ 16×16, 테마 전환은 BG/OBJ 팔레트 각 512B를 VBlank에 교체한다.
- VBlank ISR은 짧게 유지한다(DMA + 레지스터 래치만). DMA 동안 SIO IRQ가 늦어지는 것은 허용된다(ROM이 마스터라 데이터 손실 없음).

| 분류 | 항목 | 값 |
|---|---|---|
| 즉시 (애니메이션 없음) | 리스트/키보드/탭 커서, OSK 레이어 순환·Shift·탁점 토글, 한자 후보 커서, 설정값 변경, 글리프·상태 교체, 패널 전환(탭 반전 2f만) | 0f |
| 짧음 | OSK 열기/닫기 | 4f OUT / 4f |
| | 한자 후보 줄 표시/숨김 | 2f |
| | 줄 스크롤 | 12px을 4f (5,4,2,1). 코드 10px을 3f (5,3,2) |
| | 홀드 스크롤 | 2px/f, 20f 후 6px/f |
| | 페이지/헝크 점프 | 6f INOUT |
| | 카드 펼침 리플로 | 4f OUT |
| 표준 | 모달/시트 | 들어올 때 6f(BLDY 0→8, 8px 상승 3,2,1,1,1,0), 나갈 때 4f |
| | 토스트 (`Sent`, `Model set`, `Reconnected`) | 들어올 때 6f, 유지 60–90f, 나갈 때 4f. 모달 중 일시정지, 새 토스트가 즉시 대체 |
| | 화면 전환 | BLDY 페이드 4f out + 4f in, 이 동안 입력 무시 |
| 드묾 | 부팅 워드마크 | MOSAIC 8→0 12f(이후 부팅은 4f), 상태 행 간격 3f |
| | 재연결 / 모델 전환 | MOSAIC 4→0 6f |
| 연속 | 캐럿 | 32f on / 32f off. 키 입력 후 30f 고정, 스트리밍 중에는 꼬리 `▌` |
| | 스피너 | 4프레임, 8f마다 |
| | 진행 스트립 (불확정) | 2px/f LIN |
| | 링크 점 | 비-idle 패킷 수신 시 2f 밝아짐(실제 활동, idle 워드는 무시), 오류 시 120f 표시 |
| | `PRESS START` 류 깜빡임 | 40f / 20f |
| 타자기 | Natural | 1글리프/f, `. ? ! 。 ！ ？`와 줄바꿈 뒤 4f 쉼 |
| | Fast (기본) | `max(2, ceil(buf/8))`/f. 버퍼가 2줄을 넘으면 현재 줄 플러시, 120글리프를 넘으면 전체 플러시. 첫 토큰은 도착 프레임에 표시. 지연 0.5초 이하 |
| | Instant / reduced motion | 줄 단위 즉시 |
| 홀드 확정 | HIGH 허용 A / 인터럽트 B / 세션 항상 R / 지우기 A | 30f / 30f / 45f / 60f LIN 채움. 일찍 떼면 6f OUT 복귀 |
| 안전 | 승인 잠금 | 18f + fresh-edge만 인정 |
| 입력 반복 | 기본 | 16f 지연 후 4f (Slow 24/6, Fast 12/3). OSK ⌫(B)는 18f/3f |
| 변경 강조 | PLAN 행 | 글리프 앰버 8f 1회, 완료 체크 8f×2 깜빡임 |

> 인터럽트 B 홀드는 2.3의 결정(30f)에 맞췄다. 초안 표의 45f는 오기로 본다.

**Reduced motion**(기기 설정 또는 데스크톱 `prefers-reduced-motion`이 `CAPS`/`SETTINGS_CHANGED`로 전달): 슬라이드, 스크롤 이징, 타자기, 마퀴, 링크 점 펄스를 끄고 BLDY 페이드만 남긴다. 스피너는 정적 `…`, 캐럿은 깜빡이지 않는다. 홀드 채움 바는 유지(안전 기능).

**사운드** (PSG만, DirectSound 없음. 같은 소리는 8f 안에 반복하지 않는다)
| 이벤트 | 채널/패턴 | 레벨 |
|---|---|---|
| 키 클릭 | ch4 노이즈 2f, vol 3 (자동 반복 중 없음) | All |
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

## 7. 베젤 셸 & 설정 모달 (Tauri v2 웹뷰)

### 7.1 베젤 (오리지널 디자인)
- **실루엣**: 가로 슬래브, 모서리 14px **챔퍼**. 좌측 요철 그립 리지가 있는 비대칭형. 둥근 날개형 휴대기 윤곽은 피한다.
- **재질**: 무광 웜 그래파이트(`--color-shell`), 1px 엣지 하이라이트. 광택, 그라디언트, 글로우 없음. Day shell 옵션.
- **화면**
  - 240×160 `<canvas>`를 **정수 배율**(2–6x), `image-rendering: pixelated`.
  - `s = floor(min((winW-296)/240, (winH-112)/160))`, 범위 2..6. 기본 3x(720×480).
  - 16px 평면 스크린 서라운드. 선택적 LCD 격자(1px, 12%, 기본 off). 선택적 mGBA 색 보정(기본 off).
- **컨트롤** (모두 실제 `<button>`, aria-label, 포커스 링 2px 앰버 오프셋 2px, 600ms 호버 툴팁에 키 매핑 표시)
  - 좌측: 원형 웰 안에 **분리된 4개 D-pad 너브**.
  - 우측: **A 위 B 아래 세로 캡슐**. A 각인은 앰버.
  - 화면 아래: 사각 텍스트 키 `START`, `SELECT`.
  - 상단: 평평한 L/R 탭.
  - **상단 링크 포트 + LED**(시그니처): off / data(비-idle 패킷마다 깜빡, 15Hz 스로틀. idle 워드만 오가면 깜빡이지 않음) / 승인 대기 앰버 펄스 1.2초 / 오류 적색. reduced motion에서는 고정색. COM 전송 사용 중이면 LED 옆에 `COM3` 같은 포트명을 모노로 표시.
- **누름 피드백**: 포인터 `:active`는 `scale(.97)`, 100ms OUT. **키보드 입력은 애니메이션 없이 즉시 눌림 표시**.
- **각인**: 셸 하단 좌측에 `LLM Boy Advance` 워드마크(톤온톤, 픽셀 페이스 2x).
- **상태 스트립**(기기 아래 32px)
  - 브리지 점 + 텍스트(`Bridge: OK · 3 local runtimes`), 전송 종류(`Emulator` / `COM3`), `[L]/[C]` 모델 칩, 워크스페이스 경로(모노), `PC keys` 토글 상태, 현재 입력 언어(`EN`/`한`/`かな`).
  - **승인 대기 필**: 읽기 전용 미러, 클릭 동작 없음. `Answer on the console (A/B)` 안내 뒤에 현재 매핑된 PC 키(기본 `X/Z`)를 표시한다.
- **툴바**(우상단): `⌨ PC keys`(눌림 상태와 라벨), 기어(Ctrl+,), 스크린샷, 팝아웃 패널(diff나 출력 전문. 텍스트 전용 렌더, 에뮬레이터 입력 권한 없는 별도 창).
- **반응형**: 폭 900 미만이면 2x로 내리고 스트립을 2줄로. 760 미만이거나 2x가 안 들어가면 베젤을 숨기고 화면과 32px 상단 바만. `Ctrl+F`는 화면 전용 보기.
- **금지**: Nintendo 마크, 로고, `GAME BOY`/`ADVANCE`/`GBA` 문구(제품 UI 표기로), 전원 LED나 스피커 그릴 복제, 원본 배색.
- **창 최소화**: mGBA는 최소화 중 프레임을 돌리지 않는다(M0 확인). 이 동안 ROM은 정지한다. 프론트가 `visibilitychange`로 Rust에 `paused`를 알리고, Rust는 그 신호가 있을 때만 링크 무응답을 "일시정지"로 처리한다(오류 카드 없음, 대기 중 승인 유지, 복귀 시 `RESYNC`). 신호 없이 끊긴 경우는 일반 링크 끊김이다.

**키 매핑**
- 조이패드 모드(기본, 재매핑 가능): 화살표=D-pad, X=A, Z=B, A=L, S=R, Enter=START, Shift(R)=SELECT. Backspace는 B의 보조 키(OSK에서 ⌫과 의미가 맞도록. SELECT에 두면 레이어가 바뀌는 오조작이 생김).
- 텍스트 모드(ROM이 입력 포커스를 보고하고 PC keys가 ON일 때)
  - 인쇄 가능한 키와 OS IME(한국어, 일본어 포함)의 결과는 ROM으로 간다: `compositionupdate` → `INPUT_COMPOSE`(조합 중 미리보기), `compositionend` → `INPUT_COMMIT`. 일본어 한자 변환은 OS IME가 하므로 ROM의 후보 줄은 쓰지 않는다.
  - Enter=전송, Shift+Enter=개행, Esc=B, Ctrl+PgUp/PgDn=L/R.
  - 이 모드에서는 에뮬레이터 키 매핑을 중지해 이중 입력을 막는다. F1을 누르면 조이패드 모드로 강제 전환. ROM이 입력 포커스를 해제하면(승인 시트 등) 즉시 조이패드 모드로 돌아간다.
  - 웹뷰 키 처리기는 `isTrusted`가 false인 합성 이벤트를 무시한다.
  - ROM 스크립트 비트마스크에 없는 문자가 커밋되면 Rust가 치환하고 1회 토스트 `Some characters can't be shown`.

### 7.2 설정 모달
- **형태**: 760×560 중앙, paper-2, 1px rule 테두리, radius 8. 배경 스크림 paper 70%(글래스 없음). 좌측 레일 176px(현재 섹션 2px 앰버 밑줄), 콘텐츠 62ch 측정폭.
- **타이포**: IBM Plex Sans 14/20(한국어 폴백 Pretendard, 일본어 폴백 IBM Plex Sans JP), JetBrains Mono 13(URL, 경로, 모델 id, 명령), 섹션 헤더만 Galmuri11 웹폰트.
- **모션**: 들어올 때 160ms(opacity + 8px 상승, OUT), 나갈 때 120ms. reduced motion이면 opacity만. 열려 있는 동안 ROM 입력은 일시정지(에뮬레이션은 계속)하고 LED를 dim. 닫히면 캔버스로 포커스 복귀.
- **접근성**: 포커스 트랩, 시각 순서 Tab, Esc로 닫기(미저장 변경 시 확인), 대비 4.5:1 이상.
- **저장 방식**: Display/Language/Controls/Approvals는 즉시 적용, 조용히 성공. Providers/Cloud keys는 검증 후 `Save endpoint` 버튼으로 저장, 토스트 `Endpoint saved`.
- **섹션**
  1. **Providers**
     - 자동 탐색은 **루프백(`127.0.0.1`, `[::1]`)만** 조사한다(LAN 스캔 없음, 키 없이 GET만). 기본 포트: Ollama :11434(네이티브 `/api/tags`), LM Studio :1234, oMLX :8000(구현 시 기본 포트 재확인), vLLM :8000, llama.cpp :8080, mlx_lm.server :8080, Jan :1337, KoboldCpp :5001, 그 밖의 OpenAI 호환 서버. 같은 포트를 쓰는 런타임은 `/v1/models` 응답과 서버 헤더로 구분하고, 구분이 안 되면 `OpenAI-compatible (:8000)`로 표시한다.
     - 각 행: 상태 점 + 텍스트(`Online · 4 models` / `Not found`), base URL(모노), 어댑터(OpenAI-compatible / Ollama native), 모델 수, tool calling 지원(`native` / `text fallback` / `—`), `Test`(로딩 → `OK · 4 models · 120 ms` 또는 고칠 방법이 담긴 오류 `Is LM Studio's server started? Default port 1234`), on/off 토글, `Rescan`.
     - `+ Custom endpoint`: Name, Base URL, API style(OpenAI-compatible / Ollama / Anthropic / Gemini), 선택적 API 키(OS 키체인), 추가 헤더(값은 키체인 저장, 다시 표시하지 않음). 필드 아래 인라인 검증. 루프백이 아닌 `http://` URL에 키나 헤더가 있으면 저장 전 경고한다.
  2. **Cloud keys**: Anthropic / OpenAI / Gemini. `•••• last4` 또는 `not set`, Replace/Remove, 키체인 저장 명시. **키는 다시 표시하지 않고, 로그에 남기지 않고, ROM으로 보내지 않는다.**
  3. **Models**: 기기 목록 표시 토글, 기본 모델, 컨텍스트 크기, 도구 미지원 모델의 텍스트 폴백 프로토콜 허용 여부.
  4. **Agent & tools**: 워크스페이스 폴더 선택(샌드박스 루트, `File tools can only touch this folder. Commands run with your user permissions.` — `run_command`는 경로 샌드박스로 가둘 수 없으므로 문구가 이를 숨기지 않는다), 도구 토글(read/list/search, write/edit, run_command, web_fetch), 셸 allow/deny 접두사(모노 textarea. 체이닝·리다이렉션·서브셸(`&`, `|`, `;`, `&&`, `` ` ``, `$(`, `>`, `cmd /c`, `powershell -c` 등)이 들어간 명령은 접두사가 맞아도 항상 Ask), fetch 도메인 목록(루프백·사설망·링크로컬 주소는 기본 차단, 리다이렉트 후 주소도 재검사), 최대 단계 수, 명령 타임아웃(기본 120초), 출력 상한, 환경변수 허용 목록.
  5. **Approvals**: 도구별 정책 표(Ask / Allow / Block. `run_command` 기본 Ask, HIGH 위험 항목은 Allow 선택 불가. 정책 변경은 이미 대기 중인 요청에는 적용하지 않음. 콘솔의 "항상"은 도구 전체가 아니라 정규화된 대상(정확한 명령 문자열 또는 경로)에만 걸림), 워크스페이스 밖 정책(기본 Block), 현재 세션 규칙과 Revoke, `Clear session rules`, 감사 로그 열기. 상단에 `Requests are answered on the console only` 문구를 둔다(승인 자체는 콘솔 전용).
  6. **Language & input**: ROM UI 언어(한국어 / English / 日本語, ROM에 `CAPS`로 전송), OSK 레이어 활성화(EN / 한 / かな / 123, 최소 1개 + 123), 기본 레이어, 한자 변환 후보 수(기본 8), 미지원 글리프 치환 문자 미리보기.
  7. **Display & sound**: 배율(Auto/2–6x), LCD 격자, 색 보정, ROM 테마/글자 크기(ROM에 CAPS 전송), reduced motion, 볼륨, 베젤 on/off, Day shell, LED on/off.
  8. **Controls**: 키 재매핑 표(누른 키 캡처, 충돌 경고), 패스스루 기본값, 반복 지연.
  9. **Emulator / Link**: ROM 슬롯(`Main ROM (.gba)` / `Lite ROM`(이후)), 세이브 위치와 내보내기/가져오기, **Transport**(`Emulator` 기본 / `Serial (COM)`: 포트 선택(USB-CDC라 보레이트 값은 무시됨), `Test` 결과 `PONG in 4 ms` 또는 `No device on COM3`), 링크 디버그(시리얼 프레임 로그, 처리량, CRC 오류 수, RESYNC 횟수). SIO 모드 선택 항목은 없다(NORMAL_32 고정).
  10. **About**: 앱/ROM/프로토콜 버전, 라이선스(mGBA MPL-2.0 + 포크 소스 URL과 커밋, Galmuri OFL-1.1, SDL2 zlib, zlib, gba-link-connection MIT, IBM Plex/JetBrains Mono/Pretendard OFL). 표기는 "powered by mGBA".

### 리뷰 반영 (0-2, 6-7)
- Tauri Channel은 Rust→JS 단방향이므로 JS→Rust를 raw 바이너리 `invoke`로 바꾸고, COOP/COEP 설정 위치(`app.security.headers`)를 명시했다.
- 링크: 기본 클록 256kHz(2MHz는 에뮬레이터 전용), LinkSPI wait 모드 슬레이브 준비 핸드셰이크, 워드 시간 125µs로 정정, "VBlank마다 64워드"를 프레임 전체 분산 예산으로 바꿨고, 락스텝 비가정과 `0xFFFFFFFF` 연속 수신 처리를 추가했다.
- mGBA 드라이버 콜백 이름(`start()`/`pendingRx`)을 단정하지 않고 포크 @86d7481 정의를 M1에서 확인하도록 바꿨다(즉시 완료 금지는 유지).
- SRAM: `SRAM_V` ID 문자열과 8비트 접근 규칙을 추가했다.
- 6장에 실기 그리기 규칙을 추가했다: 섀도 버퍼 + VBlank DMA, VBlank당 8KB 상한(전체 플러시는 3프레임 분할), OAM 128 섀도와 64개 예산, BG VRAM 64KB 고정 배치, 팔레트 교체 방식, 짧은 ISR.
- 240×160 세로 예산(157px)을 명시하고, OSK가 열리면 BODY 행 수를 줄이도록 했다.
- 승인 경로: 데스크톱 Enter/Esc→A/B 매핑 오류를 고쳤다(조이패드 모드에서 Enter=START). 승인 시트가 뜨면 텍스트 모드를 강제 해제하고, B도 fresh edge만 인정하며, `isTrusted` 합성 이벤트를 무시한다. 도구 프로세스가 살아 있는 동안 승인 응답을 거부해 자기 승인을 막고, 최소화 복귀 시 18f 잠금을 다시 건다.
- 웹뷰 신뢰 경계를 추가했다: 텍스트 전용 렌더, CSP, 최소 capability, 팝아웃에는 입력 권한을 주지 않는다.
- 비밀값: 커스텀 헤더 값도 키체인에 저장하고 로그에서 가리며, 자식 프로세스 환경변수를 거르고, 루프백이 아닌 `http`에 키를 보내면 경고한다. 자동 탐색은 루프백만 조사한다.
- Windows 샌드박스: 정규화된 최종 경로로 판정하고 UNC/장치/ADS를 거부한다. 홈, 드라이브 루트, 앱 설정 폴더는 워크스페이스로 지정할 수 없다. `run_command`가 경로 샌드박스 밖에서 돈다는 점을 UI 문구에 밝혔다. 체이닝이 있는 명령은 항상 Ask, web_fetch는 사설망을 차단한다. "항상"은 정규화된 대상에만 적용하고, HIGH는 Allow로 설정할 수 없다.
- 트레이드 드레스: 결정 #1의 프로젝트명과 "ADVANCE 문구 금지"가 충돌하던 것을 정리했다(평문 워드마크만 허용). ROM 슬롯 라벨의 "GBA"를 없앴다.
- OSK: 한자 후보 줄과 ←→ 소유권이 겹치던 것을 정리했다(↑로 진입, `req_id`로 늦은 응답 폐기). 입력 중 B 홀드 ⌫와 스트림 중지 홀드의 충돌을 정리했다. Backspace를 SELECT에서 B 보조 키로 옮겼다.
- LED와 링크 점은 비-idle 패킷에만 반응하게 했다(idle 워드 때문에 늘 깜빡이던 문제). 최소화로 인한 일시정지는 프론트가 보내는 `paused` 신호로만 인정한다. COM 보레이트 항목은 의미가 없어 정리했다. oMLX 기본 포트는 확인 필요로 표시했다.
