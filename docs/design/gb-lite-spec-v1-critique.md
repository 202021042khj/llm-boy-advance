# LLM Boy Colour 빌드 스펙 v1.0 적대적 리뷰

## 먼저 알아야 할 점 (범위 밖이지만 영향이 큼)

- **[high] 프로젝트가 GBA(`llm-boy-advance`)로 바뀌면서 §6 에뮬레이터 결정 전체가 무효가 됩니다.**
  - boytacean은 GB/GBC 전용 코어입니다. GBA ROM은 돌리지 못합니다.
  - 아래 하드웨어 지적은 대부분 GBA에서 성격이 바뀝니다. 20x18 타일, 256 BG 타일, WRAM 8KB, 8192Hz 시리얼 같은 제약이 GBA에서는 달라집니다(GBA는 VRAM 96KB, EWRAM 256KB, UART/멀티플레이 시리얼 모드 등).
  - 수정안: GBA 코어 후보를 다시 고르고 시리얼(SIO) 훅이 실제로 있는지 검증해야 합니다. 예: mGBA(C, 링크/SIO 지원), Rust 계열 GBA 코어.
  - 에이전트 런타임, 프로바이더, 보안 관련 지적(§D–§F)은 GBA에서도 그대로 유효합니다.
- **[참고] DS의 GBA 슬롯(Slot-2) 모드에서는 DS Wi-Fi와 GBA 링크 포트를 쓸 수 없습니다.** 따라서 "DS에서 와이파이로 구동"은 GBA 모드 ROM으로는 성립하지 않습니다. 이 부분은 웹으로 확인하지 못했고 알려진 사실에 근거합니다.

---

## A. 타일, VRAM, 화면 레이어

1. **[high] DMG에서는 "dim"과 "shade1 배경" 표현을 할 수 없습니다.**
   - DMG는 BG 전체가 BGP 하나를 공유합니다. 그래서 행이나 타일 단위로 dim(P6)을 줄 수 없습니다.
   - 영향받는 곳: SYSTEM 행, CARD_TAIL, 모델 목록의 그룹 헤더와 오프라인 항목, 비활성 YES, diff 삭제 행의 "shade1 배경 타일".
   - 이를 구현하려면 폰트 세트(95타일)가 하나 더 필요합니다. 그런데 BG 256 슬롯은 일반 폰트, 반전 폰트, UI(약 66칸)로 이미 꽉 찼습니다.
   - 수정안:
     - DMG에서는 dim을 형태로 바꿉니다. 거터 글리프를 `.`나 `:`로 쓰고, 비활성 YES는 `---`로 표시합니다.
     - diff 삭제 행은 `-` 거터만으로 구분합니다.
     - GBC에서는 bank1 타일과 속성 bit3을 써서 dim 폰트를 둡니다(한글 캐시 예약과 조정 필요).

2. **[high] "Window를 WY=0으로 올리면 나갈 때 맵 복원이 필요 없다"(§2.7)는 틀렸습니다.**
   - Window의 내부 라인 카운터는 항상 window 맵 row 0부터 그립니다.
   - 도크(WY=120)도 0x9C00의 rows 0–2를 씁니다. 뷰어(rows 0–17), OSK(WY=64, rows 0–9), 승인 시트(rows 0–8), 링크 끊김 시트도 모두 rows 0부터 씁니다.
   - 따라서 시트나 뷰어를 닫으면 도크가 지워진 상태로 남습니다.
   - 수정안: 도크, 시트, 뷰어 내용을 WRAM 미러에 두고 닫을 때 VRAM 큐로 다시 그립니다(60타일이면 약 2프레임). 또는 시트마다 "window 소유권" 상태 머신을 둡니다.

3. **[med] SELECT 메뉴(WX=95, WY=0)는 오른쪽 아래 끝까지 덮습니다.**
   - 그래서 rows 15–17의 c0–10에는 도크 대신 BG 로그 맵(0x9800의 행)이 비쳐 보입니다.
   - 목업은 r17이 비어 있다고 가정하지만 실제로는 쓰레기 로그가 보입니다.
   - 수정안: 메뉴를 여는 동안 LYC=120에서 BG를 빈 행으로 돌리는 SCY 트릭을 쓰거나, 메뉴를 전체 폭 window로 그립니다(왼쪽 c0–10에 로그 사본을 둠).

4. **[med] LYC=7 STAT ISR로 LCDC.3과 SCY를 바꾸면 line 7 중간에서 찢어집니다.**
   - GBDK의 ISR 디스패치 지연(수십 M-cycle)이 mode 2(20 M-cycle)를 넘기 때문에, 쓰기가 line 7의 mode 3 도중에 들어갑니다.
   - 2048Hz 타이머 ISR(약 4.5라인마다)이 실행 중이면 STAT 처리가 더 밀려서 지터가 생깁니다.
   - 수정안:
     - LYC=6으로 잡고 ISR 안에서 `while(STAT&3)`로 HBlank를 기다린 뒤 씁니다.
     - 타이머 ISR은 없애고 SIO ISR 체이닝 방식으로 바꿉니다(C-3 참고).
     - 이 검증은 M3가 아니라 **M1에서 SameBoy로** 해야 합니다.

5. **[med] 타이틀 화면이 0x80–0xFF를 로고로 덮는데, 같은 화면의 r14–17이 그 범위의 타일을 씁니다.**
   - 쓰이는 타일: `SE:` 반전 글리프(0xA0+), 링크 LED와 스피너(0x80–0x9F).
   - 또 로고 'LLM BOY'(2x2 × 7 = 28타일)와 마스코트(12타일)는 합쳐 약 40타일이라 128타일이 필요하지 않습니다.
   - 수정안: 로고를 OBJ 전용 영역(0x8000–0x87FF, LCDC.4=0에서 BG가 접근 불가)이 아니라 0xC0–0xFF 일부(반전 소문자)에만 올립니다. 아니면 타이틀 화면에서 반전 글리프를 쓰지 않습니다.

6. **[med] 모델 선택 화면은 "페이지당 최대 11행"에 그룹 헤더 3개를 더하면 14행이 됩니다.** 쓸 수 있는 영역은 r01–r13(13행)뿐입니다. 수정안: 그룹 헤더를 포함해 페이지당 12행 이하로 제한하고, r13의 ▼은 c19 오버레이로 표시합니다.

7. **[low] 한글 v2 계획은 슬롯 수가 맞지 않습니다.** 16x16 글리프 × 128슬롯은 512타일이 필요한데 bank1 타일은 384개입니다. 또 화면에 보이는 고유 글자가 최대 10자 × 14행 = 140자라서 128슬롯 LRU에서 스래싱이 생깁니다. 수정안: 96슬롯(384타일)으로 줄이고, 화면당 고유 글자 상한을 넘으면 `?`로 대체합니다.

8. **[low] 파일 미리보기의 줄번호가 3칸(c0–2)인데 최대 2000줄을 지원합니다.** 수정안: 4칸으로 늘리거나 1000줄 이상은 하위 3자리와 페이지 헤더로 표시합니다.

9. **[low] WRAM 자체는 여유가 있지만 몇 가지가 빠져 있습니다.**
   - 빠진 항목: 뷰어 버퍼(14×20), 모델 목록(약 440B), 승인 본문, 플랜과 규칙, GBDK shadow OAM(0xC000, 256B 정렬).
   - 로그 라인당 role과 팔레트 1B가 더 필요합니다(21B/line).
   - **64줄 링에 HISTORY_REQ로 받은 과거 행과 실시간 append가 같이 들어오면 서로 덮어씁니다.**
   - 수정안: 히스토리 보기는 별도 뷰 버퍼(뷰어 방식)로 분리하고, 로그 링은 항상 최신 N줄만 들고 있게 합니다.

10. **[low] VRAM 큐 256B(항목당 3B, 약 85항목)는 히스토리 14행 버스트(280타일)에서 넘칩니다.** "넘쳐도 깨지지 않음"을 만족하려면 행 단위 dirty 플래그 방식(행 번호만 큐잉하고 VBlank에서 WRAM 미러를 복사)이 더 단순하고 안전합니다.

---

## B. ROM 빌드와 Windows 설치

1. **[high] 빌드 플래그가 서로 모순됩니다.**
   - "32KB, MBC 없이"라고 했는데 실제 명령에는 `-Wl-yt0x1B`(MBC5+RAM+BATT), `-Wm-yo4`(4뱅크), `-autobank`가 들어 있습니다.
   - RAM 뱅크 수(`-Wm-ya1`)도 빠져 있습니다.
   - 폰트 2벌, UI, 그리고 화면 10여 개를 SDCC C로 짜면 32KB는 금방 넘습니다.
   - 수정안: 처음부터 MBC5 + `-Wm-yt0x1B -Wm-ya1 -Wm-yoA -autobank`로 가고, GBDK 4.x 문서에 맞춰 `-Wl-yt` 대신 `-Wm-yt`로 통일합니다.

2. **[med] PowerShell은 네이티브 exe 인자의 와일드카드를 확장하지 않습니다.** `lcc ... src\*.c res\*.c`는 lcc가 직접 glob하지 않으면 실패합니다. 수정안: build.ps1에서 `(Get-ChildItem src\*.c).FullName`으로 펼쳐서 넘깁니다.

3. **[med] 깨끗한 Windows에서는 ExecutionPolicy가 Restricted라서 `.ps1`이 실행되지 않습니다.** 수정안: `"rom:build": "powershell -NoProfile -ExecutionPolicy Bypass -File rom/build.ps1"`처럼 실행하고, `GBDKDIR` 환경변수를 지원합니다.

4. **[med] `pnpm create tauri-app`은 대화형이라 에이전트나 비대화형 셸에서 멈춥니다.** 비어 있지 않은 폴더에서도 프롬프트가 뜹니다. 수정안: `pnpm create tauri-app llmboy --template vanilla-ts --manager pnpm --yes`를 빈 하위 폴더에서 실행한 뒤 내용을 옮깁니다.

5. **[med] `keyring` 크레이트는 기본 feature로 빌드하면 mock 저장소를 써서 키가 저장되지 않습니다.** 수정안: v3이면 `features=["windows-native"]`를 지정하고, v4는 store 크레이트 구조가 바뀌었는지 확인합니다. 재시작 후 키가 남아 있는지 테스트를 추가합니다.

6. **[low] pnpm 10은 의존성 build script를 기본으로 차단합니다(esbuild 등).** 수정안: `pnpm approve-builds`를 실행하거나 `onlyBuiltDependencies`를 명시합니다.

7. **[low] 확인이 필요한 항목**
   - GBDK 4.6.0은 최신 릴리스로 확인했습니다. 다만 asset 이름(`gbdk-win64.zip`)과 바이트 크기는 페이지에서 확인하지 못했습니다.
   - npm `boytacean@0.16.1`은 웹 타깃 WASM일 가능성이 높아서 Node 헤드리스에서 바로 로드되지 않을 수 있습니다.

---

## C. 시리얼 프로토콜 (LBC-Link v1)

1. **[high] 윈도 1 stop-and-wait로는 M2 완료 조건(600B/s 이상)을 달성할 수 없습니다.**
   - 8192Hz면 1바이트에 약 1ms, 54B 프레임에 약 54ms가 걸립니다.
   - ACK가 반대 방향의 54B 프레임 뒤에 피기백되기를 기다리면 RTT가 약 110ms가 되고, 실효 처리량은 약 400–480B/s로 떨어집니다.
   - "취소 지연 최악 65ms"도 성립하지 않습니다.
   - 수정안:
     - 윈도 4 + 누적 ACK(SEQ는 이미 8비트)로 바꿉니다.
     - ACK 전용 프레임을 큐 맨 앞에 우선 삽입합니다.
     - 호스트 TX를 우선순위 큐로 나눕니다(제어 프레임 > 승인 > 상태 > LOG_ROWS).

2. **[high] "0x00=IDLE, 0xFF=무시" 규칙이 프레임 안에서도 적용되면 바이너리 필드가 깨집니다.** u16 nonce, row, ctx_k 같은 값에는 0x00/0xFF/0xA5가 들어갈 수 있습니다. 수정안: 필러와 0xFF 무시는 "프레임 밖 상태"에서만 적용한다고 명시하고, 퍼저에도 이 경우를 넣습니다.

3. **[med] 재동기화와 오수용 위험이 있습니다.**
   - LEN이 깨지면 최대 48B를 먹은 뒤 CRC 실패로 끝납니다. 이때 "프레임 끝 다음"부터 SOF를 찾으면 뒤따르는 정상 프레임까지 잃습니다.
   - CRC-8은 쓰레기 바이트를 1/256 확률로 정상 프레임으로 받아들입니다.
   - 수정안: CRC 실패 시 **SOF 바로 다음 바이트부터** 다시 스캔하고, CRC-16/CCITT로 바꿉니다(오버헤드 +1B).

4. **[med] 세션 에포크가 없습니다.**
   - ROM이 리셋되거나 다시 로드되면 SEQ가 1부터 다시 시작합니다. 호스트가 마지막으로 받은 SEQ가 마침 1이면 새 프레임을 중복으로 보고 버립니다.
   - HELLO가 SEQ 프레임인지, stop-and-wait를 막는지도 정해져 있지 않습니다.
   - 수정안: HELLO와 HELLO_ACK는 SEQ=0인 비순서 프레임으로 정하고, 이를 받으면 양쪽 SEQ, 재전송, 승인 대기 상태를 리셋합니다. 미결 승인은 거부로 처리합니다.

5. **[med] 백프레셔 때문에 링크 전체가 멈출 수 있습니다.**
   - ROM은 앱 버퍼(VRAM 큐, 로그)가 차면 rx를 소비하지 않습니다. 그러면 rx_free ≤ 72가 되어 클럭이 멈춥니다.
   - 클럭이 멈추면 ROM 자신의 ACK와 PING도 나가지 못합니다. 호스트는 PONG 타임아웃으로 거짓 LINK LOST를 띄웁니다.
   - 메인 루프가 rx를 비우지 않는 구간(인트로, 블로킹 루프)이 있으면 같은 일이 생깁니다.
   - 수정안: 클럭 정지는 rx 링 여유만 기준으로 하고, 앱 버퍼가 가득 차면 NAK(busy)로 응답합니다. 모든 화면 루프에서 `link_poll()`을 의무적으로 호출합니다.

6. **[med] Timer ISR(2048Hz)로 전송을 시작하는 방식은 처리량 상한(약 1KB/s 미만)과 STAT 지터(A-4)를 동시에 만듭니다.** 수정안: SIO ISR이 1바이트 완료 직후 다음 바이트를 바로 장전하는 체이닝 방식으로 바꾸고, 타이머는 유휴 폴링(약 256Hz)에만 씁니다. 이렇게 해야 §11-14의 고속 패치도 의미가 생깁니다.

7. **[low] 프레임 크기 계산은 맞습니다.** LOG_ROWS(5+43), MODEL_ITEM(6+37), CHAT_SEND(3+45) 등 모두 48B 이하입니다. MODEL_ITEM의 name ≤ 16과 화면 15칸 사이의 불일치만 정리하면 됩니다.

8. **[low] ROM 재전송 30f(500ms)와 호스트 300ms가 비대칭입니다.** 호스트가 54B 프레임 두 개 분량의 RTT보다 짧게 잡으면 불필요한 재전송이 생깁니다. 수정안: 호스트를 400ms 이상으로 잡고 RTT를 적응형으로 측정합니다.

---

## D. 에뮬레이터 훅 주장 검증 (boytacean 0.16.1)

1. **[확인됨] `SerialDevice` 트레이트는 실제로 있습니다.** 다만 메서드가 `send`, `receive`, `allow_slave` **외에 `description()`, `state()`도 필수**입니다. 트레이트에 Send bound는 없습니다.
2. **[확인됨] `send()`와 `receive()` 호출 시점은 스펙 가정과 같습니다.**
   - `send()`는 SC에 전송 비트가 쓰이는 순간 호출되고, 반환값이 수신 바이트가 됩니다.
   - `receive(byte)`는 8비트가 끝난 뒤 호출되고, 이어서 `int_serial`이 설정됩니다.
   - NullDevice는 0xFF를 반환하고 allow_slave=false입니다. 외부 클럭 모드에서는 전송이 시작되지 않습니다.
3. **[med] SC bit1(고속 클럭)은 저장만 하고 무시합니다.**
   - `length = 512` 고정이며, CGB 분기는 주석 처리되어 있습니다. 따라서 "1줄 패치로 32KB/s" 주장은 패치 지점 자체로는 맞습니다.
   - 하지만 **double speed에서 `cycles` 단위가 어떻게 넘어오는지는 코드로 확인하지 못했습니다.** `cpu_fast()`일 때 시리얼이 2배가 되는지 M1에서 실측해야 합니다.
   - ROM 쪽이 타이머 2048Hz 구동이면 패치를 넣어도 약 2KB/s가 상한입니다.
4. **[med] 미확인 주장들**
   - "dmg-acid2와 cgb-acid2 통과", 그리고 mid-frame LCDC/SCY 변경, window 내부 라인 카운터, STAT 블로킹의 정확도는 확인하지 못했습니다.
   - UI 전체가 LYC 분할과 window에 의존하므로, **M1에서 boytacean과 SameBoy에 같은 분할 테스트 ROM을 돌려 스크린샷을 비교**하는 것을 선행 조건으로 둬야 합니다.
5. **[med] 비디오 Channel 경로**
   - `InvokeResponseBody::Raw(Vec<u8>)`는 있고, JS에서는 ArrayBuffer로 받습니다(확인함).
   - 다만 큰 payload는 메시지마다 내부 fetch(`plugin:__TAURI_CHANNEL__|fetch`) 경로를 탑니다. 60fps × 69KB면 WebView2에서 지터가 생길 수 있습니다.
   - 수정안: RGB555 2B/px(46KB)나 행 단위 diff로 줄이고, 해시가 같으면 생략합니다(이미 계획됨). M4 초기에 fps를 측정해야 합니다.

---

## E. 에이전트 안전 구멍

1. **[high] 에이전트가 자기 요청을 스스로 승인할 수 있습니다(합성 입력).**
   - 승인 경로는 "PC 키 → emu_pad" 하나입니다.
   - 승인된 명령이 백그라운드 프로세스를 남기고, 그 프로세스가 `SendKeys`, `keybd_event`, `SendInput`으로 Enter나 X를 0.8초 누르면 DANGER 홀드까지 통과합니다.
   - 수정안:
     - **승인 대기 중에는 에이전트가 띄운 Job의 모든 프로세스를 kill하거나 suspend**합니다. `KILL_ON_JOB_CLOSE`를 켜고 BREAKAWAY는 금지합니다.
     - `WH_KEYBOARD_LL` 훅으로 `LLKHF_INJECTED` 입력을 승인 포커스에서 거부합니다.
     - `SendKeys`, `keybd_event`, `Start-Process`, `schtasks`, `Register-ScheduledTask`, WMI `Win32_Process Create`처럼 Job을 탈출하는 실행은 risk 3으로 분류합니다.

2. **[high] Inspector XSS가 곧 승인 우회가 됩니다.**
   - Inspector는 모델 출력, stdout, 웹 콘텐츠를 "구문 강조"해서 보여 줍니다. innerHTML로 렌더링하면 웹뷰 JS가 `invoke('emu_pad')`로 A를 누를 수 있습니다.
   - 수정안: textContent만 쓰고, 엄격한 CSP(`script-src 'self'`, no inline)를 적용합니다. 구문 강조는 토큰화한 뒤 span으로 생성합니다. Tauri capabilities로 Inspector 창의 커맨드를 제한합니다(Inspector를 별도 webview로 두고 emu_pad 권한 제거).

3. **[high] allowlist와 ALWAYS를 EDT 자동 편집과 조합하면 승인 없이 코드가 실행됩니다.**
   - `cargo check`는 build.rs와 proc-macro를 실행합니다.
   - `git status`와 `git diff`는 `.git/config`의 `core.fsmonitor`, `core.pager`, diff external을 실행합니다.
   - `npm test` 같은 ALWAYS prefix는 package.json scripts를 실행합니다.
   - EDT에서는 이 파일들을 승인 없이 고칠 수 있습니다.
   - 수정안:
     - 보호 경로를 둡니다: `.git/**`, `package.json`, `build.rs`, `Cargo.toml`, `.cargo/**`, `Makefile`, `.vscode/tasks.json`, `*.ps1`, CI 설정. 이 경로에 쓰려면 EDT에서도 승인이 필요하게 합니다.
     - git은 `-c core.fsmonitor= -c core.pager=cat -c diff.external=` 및 `GIT_CONFIG_NOSYSTEM=1`로 강제합니다.
     - `cargo check`는 기본 allowlist에서 뺍니다.
     - 보호 파일이 바뀌면 관련 ALWAYS 규칙을 무효화합니다.

4. **[high] PowerShell 정규식 분류기는 쉽게 우회됩니다.**
   - 우회 예: 유니코드 대시(`Remove-Item –Recurse`, U+2013을 PS가 대시로 인식), 별칭(`ri -r`, `rm -fo -r`, `del`), `cmd /c rd`, `[IO.Directory]::Delete()`, 문자열 조합(`& ("Remove"+"-Item")`), `node -e`, `python -c`.
   - 수정안:
     - 분류 전에 유니코드 대시와 따옴표를 정규화하고, 비ASCII 명령은 risk 3으로 둡니다.
     - **PowerShell AST 파서**(`System.Management.Automation.Language.Parser`)로 명령과 인자를 추출합니다.
     - 인터프리터 `-c`/`-e`, .NET 정적 호출, Invoke-Expression 계열은 risk 3으로 둡니다.
     - ALWAYS와 allowlist는 `;`, `&&`, `|`, `>`, `$( )`, 백틱, 개행, `&`/`.` 호출 연산자가 없을 때만 적용합니다(DANGER만이 아니라 모든 자동 허용에 적용).

5. **[high] PowerShell 5.1에서는 `&&`가 파스 오류입니다.** 목업 예시 `npm run build && rm -rf dist`도 그대로는 실패합니다. 모델은 `&&`를 자주 생성합니다. 수정안: pwsh 7이 있으면 기본으로 쓰고, 없으면 시스템 프롬프트에 "5.1: use `;` and `if ($?)`"를 넣습니다. 명령은 Rust가 `-EncodedCommand`(UTF-16LE base64)로 내부 전달해서 인용 문제를 없앱니다.

6. **[med] 프롬프트 인젝션 오염 추적이 좁습니다.** web_fetch만 오염 원인으로 보고, 같은 턴에서만 유지합니다. 하지만 `curl`/`iwr`/`git clone`/`npm install` 출력, 그리고 read_file로 읽은 README나 의존성 소스도 똑같이 신뢰할 수 없는 입력입니다. 수정안: 오염을 사용자의 다음 메시지가 올 때까지 세션 단위로 유지하고, 네트워크성 명령 출력도 `@src`로 표시합니다.

7. **[med] 민감 파일 필터가 read_file에만 걸려 있습니다.** `grep`/`glob`으로 `.env`, `*.pem` 내용을 risk 0으로 읽을 수 있습니다. 또 Windows의 대소문자, `.env.`처럼 끝에 붙은 점이나 공백, ADS 변형을 생각해야 합니다. 수정안: 모든 읽기 계열 툴의 결과 경로에 민감 파일 필터를 적용하고, 대소문자 무시와 끝의 점·공백 제거 정규화를 합니다.

8. **[med] 경로 샌드박스에 남은 구멍**
   - 워크스페이스 안의 하드링크가 바깥 파일을 가리킬 수 있습니다(`New-Item -ItemType HardLink`).
   - 검사 시점과 사용 시점 사이에 정션을 바꿔치기하는 TOCTOU가 가능합니다.
   - 워크스페이스로 드라이브 루트나 `%USERPROFILE%`을 지정해도 막지 않습니다.
   - `run_command.cwd`를 검증한다는 언급이 없습니다.
   - 수정안: 파일을 연 뒤 `GetFinalPathNameByHandle`로 재검증하고, 링크 수가 1보다 크면 쓰기를 거부합니다. 루트와 홈, 시스템 폴더는 워크스페이스로 지정할 수 없게 합니다. cwd도 sandbox를 통과하게 합니다.

9. **[med] 키체인은 같은 사용자의 프로세스에게는 장벽이 아닙니다.** 명령으로 `cmdkey`나 CredRead를 실행해 `llm-boy-colour` 항목을 읽고, 네트워크로 유출할 수 있습니다. 수정안: Credential Manager와 DPAPI 접근 패턴을 risk 3으로 분류하고, run_command 출력에도 키 원문 redact를 적용합니다(현재 루프의 redact는 history에만 있음).

10. **[med] 승인 입력 경합이 있습니다.**
    - 시트가 열릴 때 이미 A가 눌려 있으면, 20f 뒤 홀드 카운트가 시작될 수 있습니다.
    - 창이 포커스를 잃어 keyup이 오지 않으면 A가 계속 눌린 상태로 남습니다.
    - 키보드 auto-repeat가 홀드 카운터를 망가뜨립니다.
    - 뷰어에서는 START로도 확정할 수 있어서, TYPE 모드에서 친 Enter가 승인으로 들어갈 수 있습니다.
    - 호스트는 ROM의 FOCUS_STATE가 링크를 타고 도착하기 전까지 TYPE 모드를 유지합니다.
    - 수정안:
      - 시트가 열린 **뒤에 시작된 A의 상승 에지**만 인정합니다.
      - blur나 visibilitychange가 오면 모든 패드를 lift합니다. `e.repeat`는 무시합니다.
      - 승인 화면에서는 START로 확정하지 못하게 합니다.
      - 호스트는 APPROVAL_REQUEST를 **보내는 순간** 스스로 approval 포커스로 전환합니다.

11. **[med] B 홀드가 충돌합니다.** 실행 중에 입력이 있으면 B 24f에서 단어 삭제가 먼저 일어나고, 30f가 되어야 STOP이 됩니다. 멈추려다 입력이 지워집니다. 수정안: 실행 중에는 B 홀드를 STOP 전용으로 바꾸고, 단어 삭제는 입력이 있을 때 SELECT+B 같은 조합으로 옮깁니다.

12. **[low] 그 밖의 안전 항목**
    - web_fetch: 리다이렉트와 DNS 리바인딩을 통한 사설 IP 접근을 막아야 합니다. 해석된 IP를 검사하고 리다이렉트마다 재검사합니다.
    - undo는 쉘 부작용을 되돌리지 못한다는 점을 UI에 명시해야 합니다.

13. **[med] 형태만 보고 위조된 승인창을 만들 수 있습니다(P14 위반).** Markdown 헤딩을 "반전 1행"으로 렌더링하므로, 모델이 `# ! ALLOW COMMAND?`를 출력하면 DMG에서 진짜 승인 타이틀과 똑같이 보입니다. 수정안: 반전 폰트는 크롬 전용으로 두고, 헤딩은 `=` 거터나 밑줄로 표시합니다. 박스 타일은 ASCII `+ - |`와 시각적으로 확실히 다르게 디자인합니다.

---

## F. 프로바이더와 툴 호출 주장

1. **[high] 병렬 툴 콜 중 거부나 STOP이 나오면 남은 call_id에 대한 tool_result가 빠집니다.** OpenAI와 Anthropic은 모든 tool_use/tool_call에 결과가 있어야 하고, 없으면 다음 요청이 400입니다. 수정안: 거부, 차단, 중단 때 남은 call마다 `"skipped: user stopped"` 결과를 반드시 넣습니다.

2. **[med] Auto 모드에서 "400이면 영구적으로 TextProtocol로 전환"은 오판정이 많습니다.** 400은 ctx 초과나 스키마 문제에서도 납니다. 예를 들어 Gemini, vLLM, llama.cpp가 `additionalProperties`, `minimum`, `maxLength`를 지원하지 않는 경우입니다. vLLM은 `--enable-auto-tool-choice`, llama.cpp는 `--jinja`가 없으면 거부합니다. 수정안: 오류 본문을 분류하고, 스키마를 단순화해 1회 재시도한 뒤에만 전환합니다. 영구 저장은 사용자 확인 후에 합니다.

3. **[med] 하이브리드 파서가 native 모드에서 fenced JSON의 `{name, arguments}`까지 툴 콜로 받아들입니다.** 모델이 예시 코드를 설명할 때도 읽기 툴이 자동 실행될 수 있습니다. 또 `native ∪ text` 합집합이라 같은 호출이 두 번 실행될 수 있습니다. 수정안: native 모드에서는 `<tool_call>` 태그만 받고, native 결과가 비어 있을 때만 텍스트를 파싱합니다.

4. **[확인됨] Gemini OpenAI 호환 API에서는 `tool_calls[i].extra_content.google.thought_signature`를 보존해야 하고, 빠지면 400이 납니다.** 스트리밍에서는 이 값이 tool_calls 쪽에 옵니다. 누산기가 `extra_content`를 버리지 않는지 테스트해야 합니다. 최근 모델에서 서명을 넣어도 실패한다는 포럼 보고가 있어서 §11-12처럼 재확인이 필요합니다.

5. **[확인됨] Ollama의 tool 결과는 `{role:"tool", tool_name, content}` 형식입니다.** id는 선택이라 직접 생성해도 됩니다. `/api/show` capabilities와 `num_ctx` 처리도 적절합니다.

6. **[med] 소형 프로필의 턴당 툴 출력 상한 24KB(약 7k 토큰)는 8k ctx 모델에서 혼자 컨텍스트를 넘깁니다.** 수정안: 상한을 ctx 비율로 잡습니다(예: ctx의 15%).

7. **[low] 정직한 숫자 원칙(P13)과 맞지 않는 부분이 있습니다.** ctx%를 `chars/3.5`로 추정하는데 P13은 실측값만 표시하라고 합니다. 수정안: 프로바이더 usage(prompt_eval_count, usage.input_tokens)를 우선 쓰고, 추정값에는 `~`를 붙입니다.

---

## G. 빠진 화면과 상태

- **[med] 워크스페이스가 설정되지 않았을 때 에이전트 모드에 들어가는 첫 실행 흐름이 없습니다.**
- **[med] 다른 오버레이가 열려 있을 때 승인 요청이 오는 경우의 선점 규칙이 없습니다.** 해당 오버레이는 OSK, 뷰어, 메뉴, LINK LOST 시트입니다. 실행 중 모드나 모델을 바꾸는 경우의 규칙도 없습니다.
- **[med] 목업이 없는 화면**
  - undo 확인 시트
  - rules 목록
  - ctx 85% 압축 Y/N
  - 거부 사유 입력 중 상태
  - about
  - PLN에서 모델이 todo_write 없이 끝낸 경우
- **[med] 데스크톱 입력 경로가 비효율적입니다.** PC에서 친 텍스트가 ROM의 256B 입력 버퍼를 왕복합니다(약 1KB/s라서 256B면 왕복 약 0.5초). 긴 프롬프트를 붙여 넣으면 잘립니다. 수정안: 데스크톱 모드에서는 Rust가 입력 버퍼를 소유하고, ROM에는 tail 18자 미리보기만 보냅니다.
- **[low] 에뮬레이터나 ROM이 크래시 또는 리셋됐을 때 호스트가 미결 승인과 에이전트 루프를 어떻게 처리할지 정의되어 있지 않습니다.** C-4의 에포크 리셋으로 처리하면 됩니다.
- **[low] 이름이 GBA 전환 이후에도 옛 이름으로 남아 있습니다.** keyring 서비스명 `llm-boy-colour`, ROM 타이틀 `LLMBOYCOLOR`, 워드마크 `LLM BOY colour`가 그대로입니다. 상표 문제(§11-4)와 함께 정리해야 합니다.

---

### 출처
- [boytacean SerialDevice (docs.rs)](https://docs.rs/boytacean/latest/boytacean/serial/trait.SerialDevice.html)
- [boytacean serial.rs 소스](https://docs.rs/crate/boytacean/latest/source/src/serial.rs)
- [Pan Docs: CGB Registers (double speed와 시리얼)](https://gbdev.io/pandocs/CGB_Registers)
- [GBDK-2020 Releases](https://github.com/gbdk-2020/gbdk-2020/releases)
- [Tauri InvokeResponseBody](https://docs.rs/tauri/2.9.3/tauri/ipc/enum.InvokeResponseBody.html), [Tauri channel.rs 2.8.4](https://docs.rs/crate/tauri/2.8.4/source/src/ipc/channel.rs)
- [Gemini thought_signature와 OpenAI 호환 이슈](https://discuss.ai.google.dev/t/openai-api-compatibility-broken-due-to-thought-signature-on-gemini-3-pro-preview/109823), [Continue PR #8865](https://github.com/continuedev/continue/pull/8865), [Codex issue #7519](https://github.com/openai/codex/issues/7519)
- [Ollama tool calling 문서](https://docs.ollama.com/capabilities/tool-calling)