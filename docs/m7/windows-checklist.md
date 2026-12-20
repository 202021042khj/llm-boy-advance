# M7 Windows 체크리스트: 남은 PENDING (Windows) 항목 마무리

macOS에서 M7을 진행하면서 Windows에서만 할 수 있는 항목을 이 문서에 모았다. 아래 순서대로 Windows PC에서 실행하면 된다. 명령은 모두 **PowerShell 7(pwsh)** 기준이다. 결과는 `docs/m7/test-report.md`의 PENDING 행에 적는다.

남은 항목:

| # | 항목 | 출처 | 상태(macOS 작업 종료 시점) |
|---|---|---|---|
| W1 | 깨끗한 Windows 11 VM에 설치 → 첫 실행 → 워크스페이스 설정 → 로컬 모델 채팅 | M7 기준 2 | 패키지 빌드부터 Windows에서 해야 함 |
| W2 | Job Object(`KILL_ON_JOB_CLOSE`, 손자 프로세스 종료) | M5 1e | 코드 있음(`bridge/src/tools/run.rs` `mod win`). Windows에서 컴파일한 적도 없음 |
| W3 | `WH_KEYBOARD_LL` / `LLKHF_INJECTED` 주입 입력 감지 | M5 2c | **코드 없음.** 구현부터 해야 함(아래 W3 참고) |
| W4 | pwsh AST 헬퍼(`Parser::ParseInput`) | M5 1d | **코드 없음.** 지금은 순수 Rust 토크나이저만 있음(`bridge/src/policy/pwsh.rs`) |
| W5 | 정션·하드링크 탈출, `GetFinalPathNameByHandleW` | M5 1b | `final_path`는 있음. 하드링크 수(`nlink`)와 파일 ID는 Windows에서 **스텁**(항상 1 / 0)이라 구현이 필요함 |
| W6 | WebView2 한글 이중 확정 없음(수동) | M4 5b | 수동 확인만 남음 |
| W7 | Windows 대상 NOTICE 크레이트 목록 | M7 기준 4 | macOS에는 Windows 전용 크레이트 소스가 없어서 목록에서 빠짐 |

---

## 0. 준비물 (이 문서 작성자는 아무것도 설치하지 않았다)

Windows PC(또는 빌드용 VM)에 아래가 필요하다. **설치는 직접 판단해서 진행한다.**

| 준비물 | 용도 | 확인 명령 |
|---|---|---|
| Windows 11 23H2 이상(x64) | 빌드 PC | `winver` |
| Hyper-V 또는 다른 VM 도구 + **깨끗한 Windows 11 VM 스냅샷** | W1(깨끗한 설치 검증) | — |
| Git for Windows | 저장소 복제 | `git --version` |
| Visual Studio 2022 Build Tools: "C++를 사용한 데스크톱 개발" 워크로드 + Windows 11 SDK | Rust MSVC 링커, `romsim` C 코드 빌드(cc 크레이트) | `where cl` (Developer PowerShell 안에서) |
| Rust stable(rustup, `x86_64-pc-windows-msvc` 툴체인) | 브리지·앱 빌드 | `rustc -Vv`, `cargo -V` |
| Node.js 24 + pnpm(corepack) | 프런트엔드, 자산 생성기 | `node -v`, `pnpm -v` |
| PowerShell 7(pwsh) | 스크립트 실행, W4 AST 헬퍼 | `pwsh -v` |
| WebView2 런타임 | 앱 실행(Windows 11에는 기본 포함) | 설정 > 앱에서 "Microsoft Edge WebView2 Runtime" |
| Docker Desktop(선택) | ROM을 Windows에서 다시 빌드할 때만(`scripts/build-rom.ps1`) | `docker version` |
| mGBA(선택) | 골든 테스트를 Windows에서 돌릴 때만 | `scripts/lib/mgba-path.sh` 참조 |

주의:
- `pnpm tauri build`는 처음 실행할 때 **NSIS / WiX 도구를 인터넷에서 자동으로 받는다.** 받기 싫으면 미리 준비해 두거나, 그 다운로드를 허용할지 먼저 정한다.
- `cargo`는 Windows 전용 크레이트(`windows-sys` 등)를 처음 빌드할 때 crates.io에서 받는다. `Cargo.lock`에 버전이 고정되어 있으므로 새 의존성이 추가되는 것은 아니다.

## 1. 저장소 준비

```powershell
git clone <저장소 URL> llm-boy-advance
cd llm-boy-advance
git checkout dev
```

Mac에서 아래 두 파일을 복사해 온다(둘 다 `.gitignore` 대상이다).

```powershell
# Mac: bridge/assets/ja_dict.bin (24,477,002 B), rom/llm-boy-advance.gba
# 받은 뒤 같은 경로에 둔다
Test-Path bridge\assets\ja_dict.bin, rom\llm-boy-advance.gba
node scripts/lib/rom-header-check.mjs rom/llm-boy-advance.gba   # 0x04-0x9F가 0인지 확인
```

ROM을 Windows에서 다시 빌드하려면(선택, Docker 필요):

```powershell
./scripts/build-rom.ps1
./scripts/build-rom.ps1 -Test
./scripts/test-all.ps1          # 골든까지 돌리려면 mGBA가 있어야 한다
```

## 2. 브리지: Windows 컴파일과 테스트 (W2, W5 1차)

Developer PowerShell for VS 2022 안에서 실행한다(`cl.exe`가 PATH에 있어야 한다).

```powershell
cd bridge
cargo build --features hw                      # SerialPort 트랜스포트 포함
cargo test --features romsim,romtext 2>&1 | Tee-Object ..\docs\m7\win-bridge-test.log
cargo test --features romsim --test m7_transports    # 3개 트랜스포트 공통 스위트
```

- 처음으로 `cfg(windows)` 코드를 컴파일한다. 컴파일 오류가 나면 `bridge/src/tools/run.rs`의 `mod win`, `bridge/src/policy/sandbox.rs`의 `mod win`부터 본다.
- `m5_policy::symlink_and_hardlink_escape`는 `#[cfg(unix)]`라 Windows에서 돌지 않는다. W5에서 Windows 판을 추가한다.

### W2 Job Object 확인

```powershell
cargo test --features romsim,romtext --test m5_policy -- run_ --nocapture
```

수동 확인(손자 프로세스가 남지 않는지):

1. 앱에서 Agent 모드로 `run_command`에 `Start-Process -NoNewWindow pwsh -ArgumentList '-c','Start-Sleep 600'; Start-Sleep 600`를 승인해서 실행한다.
2. ROM에서 STOP(B 홀드) 또는 타임아웃을 기다린다.
3. `Get-Process pwsh | Select Id,StartTime`으로 600초 슬립 프로세스가 **남아 있지 않은지** 본다.

통과 기준: 명령 종료·STOP·타임아웃 세 경우 모두 자식과 손자가 사라진다.

### W5 정션·하드링크

먼저 구현이 필요하다.
- `sandbox.rs`의 Windows `nlink`/`id_of`/`cap_id`가 스텁이다(항상 1 / 0). `GetFileInformationByHandle`(`nNumberOfLinks`, `nFileIndexHigh/Low`, `dwVolumeSerialNumber`)로 채운다.
- `tests/m5_policy.rs`에 `#[cfg(windows)]` 판 테스트를 추가한다.

확인 명령(구현 뒤):

```powershell
$ws = "$env:TEMP\lba-ws"; New-Item -ItemType Directory -Force $ws | Out-Null
New-Item -ItemType Junction -Path "$ws\out" -Target "C:\Windows" | Out-Null
New-Item -ItemType HardLink -Path "$ws\hosts" -Target "C:\Windows\System32\drivers\etc\hosts" | Out-Null
cargo test --features romsim,romtext --test m5_policy -- --nocapture
```

통과 기준: 정션을 통한 읽기·쓰기, 하드링크 쓰기가 모두 거부된다(`OutsideRoot` / `HardLink(2)`).

## 3. W3: `WH_KEYBOARD_LL` / `LLKHF_INJECTED` (구현 필요)

macOS 작업 시점에 이 훅 코드는 **없다**(`grep -r WH_KEYBOARD_LL`이 0건). 스펙 §10.9.1, M5 기준 2c.

구현 위치 제안: `app/src-tauri/src/` 아래 `#[cfg(windows)] mod kbhook`.
- 앱 창이 포커스를 가진 동안에만 `SetWindowsHookExW(WH_KEYBOARD_LL, …)`를 건다.
- `KBDLLHOOKSTRUCT.flags & LLKHF_INJECTED`인 조이패드 키 이벤트가 오면 `engine.report_injected_input("llhook:<vk>")`를 부른다(웹뷰의 `report_synthetic_input`과 같은 경로).
- 훅 스레드는 메시지 루프가 필요하다.

확인:

```powershell
cd app
pnpm install --frozen-lockfile
pnpm tauri dev
```

1. Agent 모드에서 승인 시트를 띄운다(`scripts/test-m5-live.sh`의 시나리오를 수동으로 따라 하면 된다).
2. 다른 PowerShell에서 주입 입력을 보낸다.

```powershell
Add-Type -AssemblyName System.Windows.Forms
Start-Sleep 3; [System.Windows.Forms.SendKeys]::SendWait("x")   # A 버튼 키
```

통과 기준: 시트가 승인되지 **않고**, 현재 요청이 거부로 닫힌 뒤 새 req_id로 다시 뜬다. 감사 로그(`%APPDATA%\llm-boy-advance\audit.jsonl`)에 `injected_input`이 남는다.

## 4. W4: pwsh AST 헬퍼 (구현 필요)

지금은 순수 Rust 토크나이저(`bridge/src/policy/pwsh.rs`)만 있다. 스펙 미결 #23.

구현 제안: `pwsh -NoProfile -NonInteractive -Command -`로 보조 프로세스를 하나 띄우고, 표준 입력으로 받은 명령을 `[System.Management.Automation.Language.Parser]::ParseInput($s,[ref]$t,[ref]$e)`로 파싱해서 명령 이름·인수·파이프라인을 JSON으로 돌려준다. pwsh가 없거나 응답이 300 ms를 넘으면 지금의 토크나이저로 폴백한다(더 보수적인 쪽).

확인:

```powershell
cargo test --features romsim,romtext --test m5_policy -- pwsh --nocapture
# 수동: 콜드 스타트 지연
Measure-Command { pwsh -NoProfile -Command '[System.Management.Automation.Language.Parser]::ParseInput("ri -rec -fo C:\",[ref]$null,[ref]$null) | Out-Null' }
```

통과 기준: `ri -rec -fo C:\` → BLOCKED, `& ('i'+'ex')` → R3, `iex (New-Object Net.WebClient).DownloadString(...)` → BLOCKED가 AST 경로에서도 같다. 콜드 스타트 시간을 보고서에 적는다.

## 5. W6: WebView2 한글 이중 확정 (수동)

```powershell
cd app
pnpm tauri dev
```

1. Windows 설정에서 한국어 입력기(Microsoft IME, 두벌식)를 켠다.
2. 앱 창에서 **F1**(PC 입력 모드)을 누르고 채팅 입력란에 포커스를 둔다.
3. 아래를 차례로 입력한다. 매번 ROM 입력란에 보이는 글자를 적는다.
   - `닭이` / `달가` / `앉` / `광` / `의사` / `한글` 입력 뒤 백스페이스 2번
   - 조합 중에 Enter, 조합 중에 마우스로 다른 곳 클릭
4. 통과 기준: 어느 경우에도 같은 음절이 두 번 들어가지 않는다(예: `닭닭이`). 조합 중 글자는 밑줄 preedit로만 보인다.

## 6. W1: 설치 패키지와 깨끗한 VM 설치 (M7 기준 2)

빌드 PC에서:

```powershell
cd app
pnpm install --frozen-lockfile
pnpm tauri build                      # 첫 실행 시 NSIS/WiX 다운로드
Get-ChildItem src-tauri\target\release\bundle -Recurse -Include *.msi,*-setup.exe
```

- `tauri.conf.json`의 `bundle.targets`는 macOS 기준 `["app","dmg"]`이다. Windows에서는 `pnpm tauri build --bundles nsis`(또는 `msi`)로 지정한다.
- 번들에 `llm-boy-advance.gba`, `ja_dict.bin`, `NOTICE`가 리소스로 들어간다(설치 폴더 안 실행 파일 옆). 브리지는 실행 파일 옆의 `ja_dict.bin`을 찾는다.

VM에서(**깨끗한 스냅샷**에서 시작):

1. 설치 파일을 VM으로 복사해서 실행한다. 서명이 없으므로 SmartScreen 경고가 뜨면 "추가 정보 → 실행"을 고른다(이 사실을 보고서에 적는다).
2. 첫 실행: 시작 메뉴에서 "LLM Boy Advance"를 연다. ROM 부팅 화면이 나오고, 링크 LED가 켜지는지 본다.
3. 워크스페이스 설정: 상태 줄의 **Settings** → Workspace에서 빈 폴더(예: `C:\Users\<사용자>\lba-ws`)를 고른다.
4. 로컬 모델 채팅:
   - 실제 모델: VM에 Ollama 등 로컬 서버를 띄우고(이것도 설치 판단 필요), ROM의 모델 화면에서 그 모델을 고른 뒤 메시지를 보낸다.
   - 모의 모델(네트워크·키 없이): PowerShell에서
     ```powershell
     $env:LBA_MOCK_MODEL = "1"
     & "$env:LOCALAPPDATA\Programs\LLM Boy Advance\llm-boy-advance.exe"   # 설치 경로는 설치 프로그램에 따라 다를 수 있다
     ```
     모델 화면에서 `mock-stream (test)`를 고르고 메시지를 보낸다.
5. 확인할 것: 답이 스트리밍으로 ROM 화면에 찍힌다. `%APPDATA%\llm-boy-advance\`에 `config.json`, `conversations\`, `logs\app.log`가 생긴다. `logs\`에 키 문자열이 없다.
6. 일본어 변환: Settings-lite에서 Keyboards=かな로 바꾸고 `かんじ` 입력 → 変換에 漢字가 나오면 번들 사전이 로드된 것이다.

통과 기준: 2~4가 모두 성공하고 크래시 파일(`logs\crash-*.log`)이 없다.

## 7. Windows에서 다시 돌릴 회귀

```powershell
./scripts/test-all.ps1
cd bridge; cargo test --features romsim,romtext; cd ..
cd app\src-tauri; cargo test; cd ..\..
```

`scripts/test-t7.sh`, `test-m4-live.sh`, `test-m5-live.sh`, `test-m7-soak.sh`는 bash 스크립트다. Windows에서는 Git Bash로 실행할 수 있지만 `pkill`, `caffeinate`, `ps -o rss`를 쓰므로 그대로는 동작하지 않는다. Windows 소크는 작업 관리자나 `Get-Process llm-boy-advance,msedgewebview2 | Select WS`로 메모리를 30초마다 기록하면서 같은 환경 변수(`LBA_MOCK_SOAK=1 LBA_SOAK=1 LBA_SIO_PROFILE=noisy:11@0 LBA_AGENT_MODE=agent LBA_KEYS=300:A;480:A LBA_REPORT_SECS=7200`)로 실행한다.

## 8. W7: Windows NOTICE 목록

크레이트 소스를 받은 뒤(2단계에서 빌드하면 받아진다):

```powershell
node scripts/gen-notice-deps.mjs
git diff --stat NOTICE      # "Platforms covered"에 x86_64-pc-windows-msvc가 들어갔는지 확인
```

## 결과 기록

`docs/m7/test-report.md`의 해당 행을 PENDING에서 PASS/FAIL로 바꾸고 근거(로그 파일, 스크린샷 경로)를 적는다.
