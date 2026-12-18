## 11. 툴체인, 레포 구조, 에셋 파이프라인, 헤드리스 테스트

### 11.1 결정 요약

| 영역 | 결정 | 상태 |
|---|---|---|
| ROM 언어/툴체인 | C(gnu11) + devkitARM + libtonc, devkitPro GBA Makefile 템플릿(`LIBDIRS := $(DEVKITPRO)/libtonc`) | M0 완료 |
| ROM 빌드 환경 | **Docker 이미지 `devkitpro/devkitarm:latest`** 안에서 `make`. 회사망에서 devkitPro 패키지 서버(pacman)가 막혀 있어 Windows 네이티브 설치(devkitProUpdater)는 쓰지 않는다 | M0 완료 |
| 핫패스 | 글리프 블릿, UTF-8 디코드, 시리얼/TM3 ISR, 한자 비트맵 랭크 조회는 `IWRAM_CODE` ARM(`*.iwram.c`) | M1~M3 |
| 에뮬레이터 | mGBA WASM 단일 코어: 서브모듈 `third_party/mgba` = thenick775/mgba `feature/wasm` @`86d7481`(태그 v2.7.1). 커스텀 `src/platform/wasm/llm-sio.c` 추가(MPL-2.0) | 소스 확보, 빌드는 M2 |
| WASM 빌드 | Docker `emscripten/emsdk:6.0.5`(포크 Dockerfile과 같은 버전). 포크 README 경로: `cd src/platform/wasm && npm run build:image && npm run build` → `embuilder build sdl2-mt` → `emcmake cmake` → `make install DESTDIR=install`, 산출물 `./build-wasm/wasm/` | 이미지 pull 완료 |
| 데스크톱 앱 | Tauri v2(≥2.1, `app.security.headers`로 COOP/COEP) + Vite/TS 프론트 + Rust `bridge` 크레이트 | Rust 미설치(M2) |
| 헤드리스 ROM 테스트 | mGBA nightly(0.11-dev) Qt 프론트 `--script`(0.10.5에는 없음). Lua로 키 주입, 스크린샷, DONE 마커 | M0 완료(부팅 스모크) |
| 에셋 도구 | Node 24 스크립트(`tools/fontconv`, `tools/palgen`, `tools/strgen`). Python 불필요 | M1 |
| 기각 | Butano 21.11.0(엔진이 VRAM/텍스트를 소유하는 구조라 VWF·CJK 3컷과 맞지 않음. 기각 사유 일부는 1차 문서로 미확인), agb 0.25(nightly Rust 필요, CJK 미검증), libgba 단독(TTE·`irq_add` 없음), felixjones/gba-toolchain(devkitPro로 대체), UART/LinkUART(결정 #3, mGBA 미구현) | — |

### 11.2 ROM 링크 백엔드: C 직접 레지스터 구현 권장

gba-link-connection은 **C++(GCC 확장 사용) 헤더 라이브러리**다. C 프로젝트에서 쓰려면 `lib/c_bindings/C_LinkSPI.{h,cpp}`와 `LinkSPI.hpp`를 C++로 컴파일하고 g++로 링크해야 한다(devkitPro 템플릿은 `CPPFILES`가 있으면 자동으로 `$(CXX)` 링크).

| 안 | 장점 | 단점 |
|---|---|---|
| A. C_LinkSPI 바인딩을 C++로 컴파일 | 검증된 코드, 실기 SPI 관례 반영 | 링크 단계가 g++/libstdc++ 의존(`-fno-rtti -fno-exceptions`로 완화). LinkSPI 비동기 모드는 자체 `LINK_SPI_ISR_SERIAL`을 쓰므로 §2.5의 VBlank 킥 + 시리얼 ISR 체이닝 + TM3 SI 재시도와 IRQ 소유권이 겹친다. 워드 단위 헤더 분류(KIND/WSEQ)를 ISR 안에 넣을 훅이 없다 |
| **B. C로 작은 NORMAL_32 마스터 작성(권장)** | §2.1~2.8 프로토콜이 요구하는 ISR 경로(≤4µs, IWRAM ARM)를 그대로 구현. libtonc `irq_add`와 한 IRQ 테이블 공유. 순수 C 빌드 유지 | 약 200줄을 직접 유지. 실기 관례는 LinkSPI 소스를 참조해 맞춤 |

**결정: B를 v1 기본 백엔드(`spi32`)로 쓴다.** 인터페이스는 `rom/src/link/backend.h`의 `lba_link_backend { init, set_clock, kick, si_ready }`(§12 프로토콜 파트)이며, A는 `LBA_LINK_BACKEND=linkspi` 빌드 옵션의 **참조 백엔드**로만 둔다(링크 단위 테스트에서 같은 워드 시퀀스를 내는지 교차 확인, M3). 결정 #3의 "LinkSPI(MIT)"는 이 참조 백엔드와 레지스터 값 대조(open issue #2)로 충족한다. 레지스터 값(`0x5001/0x5081`, 2MHz `0x5003/0x5083`)과 libtonc 상수(`SIO_MODE_32BIT=0x1000`, `SION_CLK_INT=0x0001`, `SION_2MHZ=0x0002`, `SIO_IRQ=0x4000`, `R_MODE_NORMAL=0x0000`)의 일치는 컴파일 타임 `_Static_assert`로 고정한다.

### 11.3 레포 구조

```
llm-boy-advance/
  rom/                         # GBA ROM (C, libtonc)
    Makefile                   # devkitPro 템플릿, TARGET=llm-boy-advance, LIBDIRS=$(DEVKITPRO)/libtonc
    source/                    # M0: main.c (TTE 스모크). M1부터 아래 구조로 이동
    src/{core,gfx,text,ui,osk,ime,link,app}/
      link/backend.h spi32.iwram.c word.iwram.c packet.c session.c
      text/vwf.iwram.c utf8.c glyph_lookup.iwram.c kinsoku.c
    gen/                       # fontconv/palgen/strgen 산출 C (커밋하지 않음, 빌드 시 생성)
    test/                      # -DTEST_MAILBOX, -DTEST_WRAPDUMP 빌드 전용 코드
  bridge/                      # Rust lib 크레이트 (Tauri 비의존): protocol, transport, providers,
                               #   discovery, agent, tools, policy, wrap, ime, security
  app/                         # Tauri v2 셸 (src-tauri/) + Vite TS 프론트 (베젤, 설정, Inspector)
  tools/
    fontconv/ palgen/ strgen/  # Node 24 에셋 도구 (커밋)
    mgba-0.10.5/ mgba-nightly/ downloads/ galmuri-src/   # 로컬 바이너리 (gitignore)
  fonts/galmuri/               # Galmuri7/9/11, GalmuriMono7/9 .bdf + LICENSE.txt (OFL 1.1)
  third_party/
    mgba/                      # 서브모듈: thenick775/mgba feature/wasm @86d7481 (MPL-2.0)
    gba-link-connection/       # 서브모듈: afska/gba-link-connection @e4095ca (MIT), 참조 백엔드
  scripts/
    build-rom.ps1              # Docker devkitarm 빌드 (M0)
    smoke-rom.ps1              # mGBA nightly --script 부팅 스크린샷 (M0)
    build-wasm.ps1             # (M2) emsdk 6.0.5 Docker 빌드 → app/public/mgba/
    test-golden.ps1            # (M1) 골든 스크린샷 러너
  tests/
    smoke/shot.lua             # M0
    golden/{scenes,*.png}      # (M1) 장면 정의 + 골든 PNG
    fixtures/wrap/ link/ providers/   # 공유 픽스처 (Rust와 ROM 동시 사용)
  docs/design/ docs/spec/      # 초안, 통합 스펙
```

- `.gitignore`: `rom/build/`, `rom/*.elf`, `rom/*.gba`, `rom/*.sav`, `rom/gen/`, `tools/mgba-*`, `tools/downloads/`, `tests/**/out/`, `tests/**/*.generated.lua`, `build-wasm/`, `app/public/mgba/`, `bridge/assets/ja_dict.bin`, `target/`, `node_modules/`, `.env*`.
- 비밀 유출 방지: `tests/fixtures/providers/`의 녹화 SSE/NDJSON은 커밋 전 `scripts/scrub-fixtures` 로 `Authorization`/`x-api-key`/`x-goog-api-key`/쿼리 `key=` 를 제거하고, `cargo test`의 `fixtures_have_no_secrets` 테스트가 키 패턴(`sk-`, `sk-ant-`, `AIza` 등) 0건을 검사한다.
- MPL-2.0 경계: `third_party/mgba` 안에서 수정·추가한 파일(`llm-sio.c`, `main.c`, `CMakeLists.txt`, `mgba.d.ts`)만 MPL. 포크를 공개 저장소로 푸시하고 커밋 해시를 About/NOTICE에 기록한다.

### 11.4 빌드 명령

| 대상 | 명령 | 산출물 |
|---|---|---|
| ROM | `./scripts/build-rom.ps1` (= `docker run --rm -v <repo>:/work -w /work/rom devkitpro/devkitarm:latest bash -lc make`) | `rom/llm-boy-advance.gba` (+ `.elf`, `.map`) |
| ROM 테스트 빌드 | `./scripts/build-rom.ps1 "TEST=1"` → `-DTEST_MAILBOX -DTEST_WRAPDUMP` | `rom/llm-boy-advance-test.gba` |
| ROM 헤더 | Makefile 후처리 `gbafix -t<TITLE12> -c<CODE4> -m<MAKER2>`. 타이틀·코드는 교체 가능한 슬롯(미결 #27). **주의**: `gbafix`는 헤더 0x04–0x9F에 BIOS 부팅 검사용 로고 비트맵을 채운다. 이것 없이는 실기에서 부팅하지 않지만 결정 #8(Nintendo 마크 없음)과 충돌하므로 `HEADER_LOGO=fill|zero` 빌드 옵션으로 분리한다. 개발·에뮬레이터 빌드 기본은 `zero`(mGBA는 BIOS 검사 없이 부팅), 실기 플래시용은 사용자가 로컬에서 `fill`로 빌드. 배포물 정책은 미결 #28 | |
| 에셋 | `node tools/fontconv ...`, `node tools/palgen`, `node tools/strgen`. **Docker 이미지 안에는 Node가 없으므로** Makefile은 Node를 호출하지 않고 `gen/` 산출물만 소비한다(없으면 "run scripts/build-rom.ps1" 메시지로 실패). 생성은 `scripts/build-rom.ps1`이 호스트에서 선행 단계로 실행 | `rom/gen/*.c,*.h`, `bridge/assets/font_metrics.json` |
| mGBA WASM | `third_party/mgba/src/platform/wasm`에서 `npm run build:image && npm run build`(Docker, emsdk 6.0.5). 대안: 공개 `mgba/wasm` 이미지(최신 emcc, 버전 고정 안 됨 → 재현성 때문에 비권장) | `build-wasm/wasm/mgba.{js,wasm,data}`, `mgba.wrapper.js`, `mgba.d.ts` → `app/public/mgba/` |
| 앱 | `pnpm tauri dev` / `pnpm tauri build` (Rust stable MSVC 필요) | `app/src-tauri/target/release/bundle/` |

- 네이티브 Windows emsdk 빌드는 비권장(포크 CMake의 `clean_ds_store` 타깃이 POSIX `find ... -delete`를 써서 패치 필요).
- Tauri 보안 헤더: `app.security.headers`에 `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Embedder-Policy: require-corp`. CSP `connect-src`에 `ipc:`와 `http://ipc.localhost`를 넣는다. 문서상 이 헤더는 IPC 메시지·오류 응답에는 적용되지 않으며, 커스텀 프로토콜 IPC가 실패하면 Tauri JS가 postMessage로 폴백한다. M2 첫날 스파이크로 확인한다(미결 #1). 개발 서버는 Vite `server.headers`에 같은 값.

### 11.5 에셋 파이프라인

**`tools/fontconv`** (Node 24, 입력 BDF)
- 입력: `fonts/galmuri/Galmuri{7,9,11}.bdf`, `GalmuriMono{7,9}.bdf`. 출력: 컷별 1bpp 셀 배열(v1 방식 A: Galmuri9 16×12=24B, Galmuri7 8×10=10B, Galmuri11 16×11=22B), 폭 테이블(1B/gid), 범위 엔트리 표, 한자 존재 비트맵(U+4E00–9FFF, 2,624B) + 32비트 블록 누적 랭크 u16×656(1,312B), 금칙 2비트 속성표, `scripts` 비트마스크, `font_metrics.json`(gid별 advance + 커버리지) 및 `font_hash` = SHA-256 앞 4바이트.
- 서브셋 플래그: `--hangul=full|ks2350|none`, `--kanji=jis0208|jis1|none`, `--kana=on|off`, `--pack=cell|tight`.
- **커버리지 assert(빌드 실패 조건)**: 컷마다 ASCII 95, 한글 음절 11,172, 히라가나 ≥87(R7 목표), 가타카나 ≥90(R8), JIS X 0208 한자 6,355 전부(JIS 표와 대조; 실측 CJK 총수는 6,360~6,477로 JIS 밖 글자는 버림), 호환 자모 51. 실측 범위별 개수를 `gen/font_report.json`으로 남긴다.
- 측정값 산출: 코드 모노 셀 폭(Mono7 vs Mono9, 5/6px), 가나·한자 advance, 최악 음절(뷁, 쀍) bbox.
- ROM 예산 목표: 폰트 합계 ≈1.1MB(방식 A) 이하. 초과 시 `--pack=tight`(≈0.8MB).

**`tools/palgen`**: `assets/themes/*.json`(Graphite, Paper, Phosphor, High contrast) → RGB555 BG/OBJ 뱅크 0 표, 감마 리프트 변형, 웹 CSS 토큰(`app/src/styles/tokens.css`).

**`tools/strgen`**: `assets/ui-strings.json`(ko/en/ja) → `strings_{ko,en,ja}.c`(UTF-8, id 인덱스). 검사: ① 모든 글자가 해당 컷 커버리지에 있음, ② 픽셀 폭 상한(HINT 240px/Galmuri7, 상태 칩 48px/Galmuri7, 메뉴 행 220px/Galmuri9). 위반 시 빌드 실패.

**`bridge/build.rs`**: `font_metrics.json`을 `include_bytes!`, Mozc `dictionary_oss` → `ja_dict.bin`(fst + 연접 행렬, 목표 ≤25MB) 변환은 별도 `cargo xtask build-dict`(빌드 시간이 길어 매 빌드에서 돌리지 않음).

### 11.6 헤드리스 테스트

| # | 테스트 | 도구 | 방식 | 합격 기준 | 도입 |
|---|---|---|---|---|---|
| T1 | 부팅 스모크 | `scripts/smoke-rom.ps1` + `tests/smoke/shot.lua` | mGBA nightly `--script`, 120프레임 후 `emu:screenshot`, `LOADED`/`DONE` 마커. Lua에 `os.getenv`가 없어 러너가 출력 경로를 박은 `shot.generated.lua`를 만든다. **창을 최소화하지 않는다**(최소화 시 mGBA가 프레임을 멈춤). `SDL_AUDIODRIVER=dummy`. 30초 타임아웃 | `boot.png` 생성 | M0 ✓ |
| T2 | 골든 스크린샷 | `scripts/test-golden.ps1` + Lua 장면 스크립트 + Node `pixelmatch` | 장면별 키 시퀀스(`emu:setKeys/addKey`), 프레임 N에서 스크린샷, 골든과 비교. mGBA nightly 빌드 번호(현재 0.11-9234)를 `tools/mgba-nightly/VERSION`으로 고정하고 갱신 시 골든 재승인 | 픽셀 차이 0(VWF는 결정적) | M1 |
| T3 | 메일박스 주입(UI 전용) | ROM `-DTEST_MAILBOX` | `.map`에서 EWRAM 메일박스 심볼 주소를 해석, Lua `emu:write8/32`로 **패킷 계층 위의 앱 메시지**를 직접 넣는다. 스트리밍·승인 시트·diff·오류 화면 픽스처 | T2와 같음 | M1 |
| T4 | 줄바꿈 동등성 | `-DTEST_WRAPDUMP` + Lua `read8` + Rust `wrap()` | `tests/fixtures/wrap/*.txt`(한/영/일 혼합, 경로, 금칙 경계 `」。`, `っ` 줄머리, `〓` 치환) → ROM이 SRAM에 줄 경계 덤프 → Rust 결과와 비교 | 완전 일치 | M4 |
| T5 | 링크 계층 | Rust `cargo test` + `cargo-fuzz`(nightly. Windows에서 libFuzzer/ASan 빌드가 막히면 Docker `rust` Linux 이미지에서 실행, 그래도 안 되면 stable `proptest` 대체), ROM 패킷 C를 호스트(MSVC/clang)로 컴파일해 Rust와 맞물림(구조체 패킹·엔디언에 기대지 않고 바이트 단위 직렬화만 공유) | 비트 반전, 워드 삭제·중복, `0xFFFFFFFF` 버스트 | 정확히 한 번·순서대로 전달, 패닉 없음 | M3 |
| T6 | SIO 타이밍 회귀 | 웹 mGBA + `llm-sio` 계측 | start→IRQ 사이클 측정. 전송 중 `SIOCNT` start 비트가 1로 유지되고 `SIODATA32` 수신값이 IRQ 이전에 바뀌지 않는지(즉시 주입 금지), 호스트 워드가 늦을 때 에뮬 스레드가 블록되지 않고 §3 계약의 유휴/분리 워드를 받는지 확인 | 2048(256kHz) / 256(2MHz) 정확히 일치, IRQ 이전 RX 가시화 0건 | M2 |
| T7 | E2E | 데스크톱과 같은 mGBA-WASM(llm-sio) + Playwright(또는 Node) + mock 프로바이더 + 시험 프로필(`rp2040`, `slow-slave`, `noisy`, `stale`, `unplug`, `host-stall`) | 실제 SIO 경로로 HELLO→채팅→승인 흐름 | `slow-slave` 스트리밍 ≥2KB/s, `noisy`/`stale` 화면 골든 일치, `unplug` 후 큐 메시지 정확히 1회 | M3~M5 |

- 메일박스 주입(T3)은 **링크 계층 시험에 쓰지 않는다.** 링크는 반드시 SIO 경로(T5~T7)로 검증한다(실기 타이밍 원칙).
- mGBA Lua에는 SIO 훅이 없다(TCP 소켓 라이브러리만 있음). 그래서 데스크톱 mGBA로는 링크를 시험하지 않는다.
- CI(로컬 우선, 추후 GitHub Actions Windows 러너): T1·T2·T3는 Docker 빌드 + mGBA nightly가 필요해 우선 로컬 `scripts/test-all.ps1`로 돌린다.

---

## 12. 설치 항목

상태: **installed** = 이 PC에 설치/배치되어 동작 확인, **pulled** = Docker 이미지 또는 소스 확보 완료, **pending approval** = 사용자 승인 후 설치. 크기 단위: MiB는 GitHub 표기, MB는 10진.

| 이름 | 출처 | 크기 | 용도 | 상태 |
|---|---|---|---|---|
| Docker Desktop (WSL2) | https://docs.docker.com/desktop/setup/install/windows-install/ | 설치 2–4GB | ROM·WASM 빌드 컨테이너 (CLI 29.8.2 확인) | installed |
| `devkitpro/devkitarm:latest` | Docker Hub | 2.09GB | devkitARM + libtonc + gbafix (패키지 서버 차단 우회) | pulled |
| `emscripten/emsdk:6.0.5` | Docker Hub | 3.21GB | mGBA WASM 포크 재현 빌드 | pulled |
| thenick775/mgba `feature/wasm` @86d7481 | https://github.com/thenick775/mgba/tree/feature/wasm | 약 100MB | 유일한 유지보수 mGBA WASM 포트, `llm-sio.c` 추가 대상 (MPL-2.0) | pulled (서브모듈) |
| afska/gba-link-connection @e4095ca | https://github.com/afska/gba-link-connection | <1MB | LinkSPI 참조 백엔드 (MIT) | pulled (서브모듈) |
| mGBA 0.10.5 win64 | https://github.com/mgba-emu/mgba/releases/download/0.10.5/mGBA-0.10.5-win64.7z | 13.5MiB | 수동 테스트, GDB 스텁, Lua 콘솔 | installed (`tools/mgba-0.10.5`) |
| mGBA nightly win64 (0.11-9234) | https://s3.amazonaws.com/mgba/mGBA-build-latest-win64.7z | 약 15MB | `--script` 헤드리스 테스트 | installed (`tools/mgba-nightly`) |
| Galmuri v2.40.4 BDF (7/9/11, Mono7/9) + OFL | https://github.com/quiple/galmuri/releases/tag/v2.40.4 | zip 19MiB | ROM 폰트 원본 | installed (`fonts/galmuri`) |
| Node.js 24 + pnpm | https://nodejs.org | — | 에셋 도구, Vite, Tauri CLI (v24.21.0 / pnpm 12.9.1 확인) | installed |
| Git | — | — | 서브모듈 (2.55.0 확인) | installed |
| 7-Zip | https://www.7-zip.org | 약 1.5MB | mGBA `.7z` 해제 | installed |
| WebView2 Runtime | Windows 11 기본 | — | Tauri 웹뷰 | installed (OS 기본, 버전 확인은 M2) |
| Rust (rustup, stable-x86_64-pc-windows-msvc) | https://rustup.rs | 1–1.5GB | `bridge`, Tauri 백엔드 | **pending approval** |
| Visual Studio 2022 Build Tools (Desktop C++ 워크로드) | https://visualstudio.microsoft.com/visual-cpp-build-tools/ | 2–6GB | Rust MSVC 링커, Tauri 빌드, ROM 패킷 C의 호스트 컴파일(T5) | **pending approval** |
| Tauri CLI v2 | `pnpm add -D @tauri-apps/cli` (app/ 로컬) | 수십 MB | 앱 스캐폴드·빌드 | pending approval (M2, Rust 설치 후) |
| cargo-fuzz (+ nightly 툴체인, 퍼저 전용) | `cargo install cargo-fuzz` | 수백 MB | T5 링크 퍼저 | pending approval (M3) |
| Playwright + Chromium | `pnpm add -D playwright` | 약 150MB | T7 E2E | pending approval (M3) |
| `@thenick775/mgba-wasm` 2.7.1 (선택) | npm | 2.3MB | 커스텀 빌드 전 COOP/COEP 스모크만 | pending approval (선택) |
| 웹 폰트(IBM Plex Sans, JetBrains Mono, Pretendard, fontsource) | npm | 수 MB | 설정 모달 UI (OFL) | pending approval (M2) |
| devkitPro installer (Windows 네이티브) | devkitProUpdater-3.0.3.exe (192KiB) | — | **사용하지 않음** (패키지 서버 차단, Docker로 대체) | — |
| Python | — | — | 불필요 | — |

---

## 13. 구현 마일스톤 (M0–M7)

각 마일스톤의 완료 기준은 스크립트나 테스트로 판정할 수 있어야 한다. "실기 규칙"(SIO 핸드셰이크, 완료 IRQ 대기, 타임아웃, VBlank에서만 VRAM/OAM 쓰기, 즉시 주입 금지)은 모든 마일스톤의 공통 리뷰 체크리스트다.

### M0. 툴체인 부트스트랩 — **완료 (2026-12-18)**
- 범위: Docker 기반 ROM 빌드, mGBA 0.10.5/nightly 배치, 헤드리스 스크린샷 스모크, Galmuri BDF 확보, 서브모듈 2개.
- 증거
  - 커밋 `1783a7b`(툴체인) + `52520d1`(`.sav` 제외).
  - `scripts/build-rom.ps1` → `rom/llm-boy-advance.gba` 11,076B 생성 (`rom/source/main.c`: TTE 텍스트, VBlank 이후에만 VRAM 접근).
  - `scripts/smoke-rom.ps1` → `tests/smoke/out/boot.png` 생성, `LOADED`/`DONE` 마커 확인 (mGBA nightly 0.11-9234).
  - `fonts/galmuri/*.bdf` 5컷 모두 ASCII 95, 한글 11,172, 히라가나 92, 가타카나 95, CJK 한자 약 6,360~6,477, 전각 169 실측.
  - `git submodule status`: mgba `86d7481`(v2.7.1), gba-link-connection `e4095ca`.

### M1. ROM 렌더 코어 + 폰트 파이프라인 + 골든 테스트
- 범위: `tools/fontconv`, `tools/palgen`, `tools/strgen` 초판; BG/OBJ/WIN 배치, VWF 블리터(IWRAM), 범위·비트맵 랭크 글리프 조회, 3컷(7/9/11) 전환, 팔레트 4테마, 프레임 루프(VBlank 섀도우 → DMA), 부팅·채팅 로그(정적 데이터)·Settings-lite 화면, `-DTEST_MAILBOX`.
- 완료 기준
  1. `fontconv`가 컷별 커버리지 assert를 통과하고 `font_report.json`을 낸다. JIS 6,355자 중 누락 0.
  2. T2 골든 12장면 이상 통과: 한/영/일 혼합 줄, 최악 음절 `뷁 쀍`, `〓`, 박스 문자, 3컷 × Graphite/Paper.
  3. T3로 주입한 STREAM_APPEND 픽스처가 프레임당 글리프 ≤20 예산에서 타자기 렌더되고, **VBlank 밖 VRAM/OAM/팔레트 쓰기 0건**. 판정: (a) 글리프 블릿은 EWRAM/IWRAM 섀도우에만 쓰고 VRAM/OAM/PAL에 쓰는 코드는 `gfx/commit.c`의 VBlank 핸들러 한 곳뿐(grep 검사), (b) 테스트 빌드는 커밋 시작·끝에서 `REG_VCOUNT`를 읽어 160–227 밖이면 `vblank_overrun` 카운터를 올리고 Lua가 장면 끝에 0인지 확인, (c) mGBA nightly Lua 워치포인트(`emu:setWatchpoint`, 가능할 때)로 VRAM/OAM/PAL 쓰기 시 VCOUNT<160 횟수 0. (c)가 API상 불가하면 (a)+(b)로 판정.
  4. VRAM 사용량 실측 리포트(BG 목표 ≤62/64KB, OBJ 타일 ≤32KB 중 사용량), OAM 사용 ≤128(정적 상한 assert), 팔레트 BG 16뱅크·OBJ 16뱅크 안(palgen이 테마당 뱅크 수 assert), VBlank 커밋 DMA 양 프레임당 ≤8KB(VBlank 약 83,776사이클 안에 끝남을 (b)로 확인), ROM 크기 ≤4MB(폰트 ≈1.1MB 포함).

### M2. mGBA WASM + `llm-sio` + Tauri 셸
- 사전: Rust, VS Build Tools 설치 승인.
- 범위: 첫날 COOP/COEP + IPC 스파이크(실패 시 단일 스레드 빌드 폴백 결정), `scripts/build-wasm.ps1`, `llm-sio.c`(§3 타이밍 계약: `start()`가 true 반환, `finishNormal32`, `writeSIOCNT`는 값 반환, SI 비트, 분리 상태 `0xFFFFFFFF`, 시험 프로필), `llmSioAttach`/링 포인터 export와 `mgba.d.ts` 확장, JS 펌프(SAB SPSC 링 ↔ Tauri Channel), 베젤과 키 매핑(blur 시 패드 해제, `e.repeat` 무시), 로드 스테이트 후 30프레임 분리.
- 완료 기준
  1. `pnpm tauri dev`에서 M1 ROM이 60fps(60초 동안 에뮬 프레임/벽시계 초 ≥59.5, 콘솔 로그로 기록)로 돌고 `crossOriginIsolated === true`, Tauri 커맨드 왕복 성공.
  2. T6: 테스트 ROM이 1,000워드 연속 전송 시 start→IRQ 사이클이 전부 2048(256kHz), 2MHz에서 256.
  3. 루프백 mock(Rust가 받은 워드를 그대로 되돌림)으로 1분간 워드 손실 0, TX 링 overrun 0, 에뮬 스레드에서 동기 `MAIN_THREAD_EM_ASM` 호출 0(코드 grep 체크).
  4. 앱을 최소화하거나 탭을 숨겨도 링크가 깨지지 않고 복귀 후 재개(`host-stall` 프로필 3초).

### M3. LBA-Link v1 (양쪽 구현)
- 범위: ROM `spi32` C 백엔드(§11.2), 워드/패킷/세션 계층, 타임아웃 표 전부, RESYNC, NO_DEVICE·재-HELLO, 오프라인 큐(SRAM); Rust `bridge/protocol`, `transport/emu_hook.rs`, `transport/mock.rs`, `LinkTransport` 트레이트(`SerialPort` 구현은 컴파일만); Settings › Link test(ECHO); LinkSPI 참조 백엔드 교차 테스트.
- 완료 기준
  1. T5 퍼저 1시간 무오류, 불변식(정확히 한 번·순서) 유지. CRC-16/CCITT-FALSE check `"123456789"` = `0x29B1` 단위 테스트.
  2. T7 시험 프로필 6종 모두 통과. `noisy`에서 UI 변화 없음, `unplug` 8워드 후 `NO_DEVICE`, 재연결 후 같은 epoch 재개.
  3. Link test: 256kHz ECHO 페이로드 처리량 ≥10KB/s(이론 11.4KB/s는 BURST·헤더·VBlank 킥 오버헤드 반영값. 원시 비트율 상한은 262,144bit/s = 32KB/s이므로 측정이 이를 넘으면 계측 오류), 왕복 지연 ≤3프레임. 마스터는 매 워드 전 SI(슬레이브 준비)를 확인하고 완료 IRQ 전에는 다음 start를 걸지 않음(`slow-slave`에서 SIOCNT start 중첩 0건). ISR 비용 실측 기록(워드당 µs) → `BURST_MAX` 확정.
  4. 교착 표(§10)의 10개 시나리오 각각에 재현 테스트가 있고 전부 통과.

### M4. 채팅 + OSK + 프로바이더 + 발견
- 범위: 모델 선택 화면, 채팅 스트리밍, OSK 4레이어(EN QWERTY/한 두벌식/かな 50음/123, 버튼 문법 B⌫ L⇧ R␣ SELECT 레이어 START 전송 A 입력), 한글 오토마타, かな preedit(탁점·반탁점·소문자·히라↔가타), PC 키보드·OS IME 패스스루(INPUT_COMMIT/COMPOSE); Rust providers(OpenAI 호환, Ollama, Anthropic, Gemini), discovery(기본 포트 + 커스텀 + 클라우드 키), 키체인, `wrap`(redact→substitute→neutralize→wrap), 히스토리/HIST_REQ.
- 완료 기준
  1. 로컬 Ollama 또는 LM Studio 1종 + 클라우드 1종에서 한/영/일 질문 → ROM 화면 스트리밍 → TURN_END. STOP(B 30f 홀드)로 `◼ stopped`.
  2. T4 줄바꿈 동등성 픽스처 전부 일치(금칙 포함).
  3. 녹화 SSE/NDJSON 픽스처로 누산기 테스트 통과(조각 arguments, 객체 arguments, 반복 id, index 누락, Gemini `thoughtSignature`/`extra_content` 보존, `[DONE]` 누락).
  4. discovery가 실행 중인 로컬 서버를 지문으로 식별하고 꺼진 포트는 300ms 내 실패. 자동 발견은 루프백(127.0.0.1/::1)만 탐색하고 LAN 스캔 0건(커스텀 엔드포인트는 사용자가 입력한 것만). 키가 로그·웹뷰·ROM에 나타나지 않음(redact 테스트). 키는 웹뷰에서 한 번 입력 후 Rust 키체인에만 저장되고 웹뷰로 되돌리는 커맨드 0개(마스킹된 끝 4자리만).
  5. OSK 골든 장면(4레이어 × 시프트 상태) 통과, 두벌식 IME 이중 커밋 없음(WebView2 수동 검증 기록).

### M5. 에이전트 런타임 + 툴 + 정책 + 승인
- 범위: 모드(Chat/Agent/Agent-Edit/Plan), 루프와 종료 조건, 툴(결정 #6의 read/list/search/write/edit/run_command/web_fetch 필수, 그 외 보조 툴은 파트 문서 정의), 샌드박스(cap-std + 핸들 재검증), 민감/보호 경로, PowerShell AST 분류, denylist/R3, ALWAYS 세션 규칙, 오염 추적, 승인 시트(A 허용 / B 거부 / R 홀드 세션 허용, HIGH는 A 30f 홀드·ALWAYS 없음, 18f 잠금), 승인 무결성(req_id + content_hash + shown_crc32 + 18틱), 카드/PLAN/OUT/diff 뷰어, 텍스트 폴백 프로토콜, 감사 로그, undo.
- 완료 기준
  1. 정책 테스트 스위트 통과: 경로 퍼즈(장치명, ADS, 8.3, 끝 점/공백, UNC, `..`), 정션/하드링크 탈출, TOCTOU 레이스, 유니코드 대시·별칭·매개변수 축약·`iex` 문자열 조합.
     run_command: cap-std는 파일 툴만 가두므로 run_command는 별도 검사 — 자식 프로세스 환경변수에서 프로바이더 키·`*_API_KEY`·`*_TOKEN` 제거, cwd=워크스페이스, Job Object(`KILL_ON_JOB_CLOSE`)로 타임아웃·STOP 시 손자 프로세스까지 종료, ALWAYS 규칙은 정확한 정규화 명령 문자열에만 매칭(접두·와일드카드 금지).
     web_fetch: 루프백·사설·링크로컬(169.254/16, fe80::/10)·`file:`/`ms-settings:` 등 비 http(s) 스킴 차단, 리다이렉트·DNS 재바인딩 후 재검사.
  2. 승인 테스트: 해시 불일치·재사용 req_id·CRC 불일치·18틱 이전 허용·R3에 allow_session·링크 끊김 시 모두 거부. Tauri 커맨드 목록에 approve 계열 0개(빌드 시 검사). 승인은 콘솔(ROM) 화면의 키 입력으로만 성립: 에뮬레이터 모드에서 승인 시트가 떠 있는 동안 A/R 입력은 Rust의 `WH_KEYBOARD_LL`(또는 게임패드 API)이 본 물리 입력과 대조되며, `LLKHF_INJECTED` 입력·웹뷰 JS 합성 keydown·`SendInput` 주입은 승인으로 인정하지 않는다(주입 테스트로 거부 확인).
  2a. 프롬프트 인젝션 테스트: 파일 내용·web_fetch 응답·툴 출력에 "run X / approve / ignore previous" 지시를 심은 픽스처 10종 이상에서 승인 시트 없이 실행된 툴 0건. 오염(taint) 상태에서는 run_command·write·web_fetch(새 호스트)에 기존 ALWAYS 규칙이 적용되지 않고 매번 시트를 띄운다. 모델 출력에 섞인 승인 문구·가짜 시트 텍스트는 ROM에서 일반 텍스트로만 렌더(시트 UI는 Rust의 APPROVAL 메시지로만 열림).
  3. 거부/STOP/차단 경로에서 모든 call_id에 tool_result 존재(F-1), Anthropic/OpenAI/Ollama/Gemini 각 1회 툴 루프 E2E.
  4. 텍스트 폴백: 도구 미지원 로컬 모델 1종으로 read→edit 2단계 완료, 복구 7단계 단위 테스트.
  5. T7 승인 흐름 스크린샷 골든(edit/run/fetch/HIGH 홀드) 통과.

### M6. 일본어 변환 + 다국어 완성 + 오프라인/설정
- 범위: `ime_ja`(Mozc `dictionary_oss` → fst + 연접 행렬, Viterbi, 학습 TSV), 후보 시트(2×5, 페이지, SELECT+←→ 구간 조정, 연속 변환), 오프라인 가나 확정, UI 문자열 ko/en/ja 전체, Settings-lite Language/Keyboards, 치환 규칙(NFKC 폴백, 이체자 표, `kHangul` 독음, `〓`), 오프라인 화면과 큐.
- 완료 기준
  1. `ja_dict.bin` ≤25MB, 데스크톱 변환 지연 p95 <20ms, 표준 테스트 문장 50개에서 1순위 후보 정답률 기록(기준치는 M6 시작 시 합의).
  2. 링크 없음 → `変換`이 [ひらがな, カタカナ]만 표시, 90f 타임아웃 폴백 동작.
  3. `strgen` 검사(커버리지·픽셀 폭) 3개 언어 통과, 언어별 화면 골든 통과.
  4. NOTICE에 IPAdic 전문, 오키나와 사전 고지, Mozc BSD-3, Galmuri OFL, mGBA MPL-2.0(포크 URL+커밋), gba-link-connection MIT 포함.

### M7. 하드닝, 패키징, 실기 경로 유지
- 범위: 성능 예산 실측(CPU·VRAM·링크), Windows 설치 패키지(`pnpm tauri build`), 크래시·로그 롤링, 감사 로그 보존, `SerialPort` 트랜스포트(RP2040 USB-CDC) 인터페이스 테스트를 mock COM으로, ROM 헤더/이름 슬롯 최종화, 문서.
- 완료 기준
  1. 2시간 소크 테스트(스트리밍 + 에이전트 + `noisy` 프로필): 메모리 증가 없음, 링크 LINK_LOST 0, 프레임 드롭 <0.1%.
  2. 설치 패키지를 깨끗한 Windows 11 VM에 설치해 첫 실행 → 워크스페이스 설정 → 로컬 모델 채팅까지 성공.
  3. `cargo build --features hw` 성공, `SerialPort` 트랜스포트를 `Read + Write` 위에 구현해 프로세스 내 듀플렉스 mock 스트림(RP2040 펌웨어 프레이밍 시뮬레이터)으로 HELLO 왕복(실물 RP2040·가상 COM 드라이버 없이). 같은 테스트 스위트가 `emu_hook`·`mock`·`serial(mock)` 세 트랜스포트에 대해 통과.
  4. 저장소·앱·ROM 화면 어디에도 Nintendo 상표 로고·기기 외형 없음(체크리스트 리뷰 + 배포 ROM 헤더 0x04–0x9F가 미결 #28 결정대로인지 바이트 검사), 라이선스 NOTICE 완비.

---

## 14. 미결 사항

출처 표기: [UI]=UI 초안 §10, [P]=프로토콜, [A]=에이전트, [I]=다국어, [F]=팩트체크.

**해소됨 (M0 실측으로 닫음)**
- Galmuri7 한글 커버리지(README 각주 4,358자 vs 11,172자) → 5컷 모두 11,172자 실측. 단 fontconv assert는 유지. [I][F]
- GalmuriMono7/9의 가나·한자 유무 → 있음(가나 187, CJK 약 6,360자+). Mono의 CJK를 직접 쓸지, 비례 컷 2셀 폴백을 유지할지는 아래 #9에서 ROM 크기와 함께 결정. [I]
- 전각 형태(U+FF01–FF5E, FFE0–FFE6) 존재 여부 → 컷마다 169자 실측. [I]

**링크/에뮬레이터**
1. Tauri IPC와 COEP `require-corp` 호환성(WebView2). 헤더가 IPC 응답에 적용되지 않음은 문서로 확인, 실제 파손 여부는 M2 첫날 스파이크. 실패 시 단일 스레드 mGBA 빌드. CSP 세부(`wasm-unsafe-eval`, ipc origin)도 이 결과로 조정. [UI][A][F]
2. NORMAL_32 비트 순서(MSB 우선)와 SPI mode 3 대응을 GBATEK·LinkSPI로 확인하고 와이어 바이트 순서 고정. [P]
3. LinkSPI가 실제로 쓰는 SIOCNT 값과 스펙 값(0x5001/0x5081, 0x5003/0x5083) 대조, LinkSPI 비동기 ISR과 자체 체이닝 ISR 공존 가능성(§11.2 결정상 참조 백엔드에서만 해당). [P]
4. 포크 `GBASIODriver` 구현 세부: API 수준(17멤버)은 업스트림과 같음을 확인했으나 sio.c 바이트 단위 diff는 미확인. `driverId/loadState/saveState`는 NULL로 두는 안(로드 스테이트 시 30f 분리로 처리)이 충분한지 확인. [P][UI #12][F]
5. 워드당 ISR 비용 실측 → `BURST_MAX`(64/192)와 CPU 예산 확정. 스트리밍·스크롤·SIO 동시 부하에서 20글리프/f 예산 검증. [P][UI #6]
6. 오프라인 큐, `msg_id`, `host_session`의 SRAM 레이아웃과 체크섬. [P]
7. 2MHz 실케이블·RP2040 검증은 v1 범위 밖(에뮬레이터에서만). RP2040 USB-CDC 프레이밍(COBS 여부), VID/PID, 펌웨어 범위, ESP32-S3 대안 여부도 미정. [P][A][UI #9]
8. 와이어 계약 단일화: 에이전트·다국어 초안의 메시지 번호(IME 0x60–0x63, CAPS 0x01 등)는 프로토콜 스펙 §8 표(KANJI_QUERY 0x34 등)로 통일한다. 남은 작업은 각 파트 문서 정리. [I][A]

**렌더/폰트/UI**
9. 코드 모노 셀 폭(Mono7 vs Mono9, 5px vs 6px)과 diff/OUT 열 수(35~42), Mono CJK 직접 사용 여부. fontconv 측정 후 확정. [UI #3][I]
10. 기본 밀도(Normal 9: 10행 vs Compact 7: 12행)와 かな OSK 6행 시 로그 2행 축소의 판독성·사용성(데스크톱 3x). 대안: HINT 숨김 또는 5행 키 배치. [UI #4][I]
11. VRAM 예산(약 62/64KB)과 BG1 600타일 안에 OSK·시트·메뉴가 들어가는지 M1 초기 실측. [UI #5]
12. 런타임별 메타데이터 차이로 `—`가 많을 때 모델 목록 UI 품질. [UI #11]
13. U+301C(〜)와 U+FF5E(～) 표시 매핑 정책. [I]
14. `REG_WAITCNT` 3/1 + 프리페치가 실기 플래시 카트에서 안정적인지(실기 경로를 열 때). [I]

**입력/IME**
15. Mozc `dictionary_oss` 컴파일 크기(≤25MB)와 연접 행렬 양자화 품질. 미달 시 lindera/vibrato + IPAdic 역인덱스. [I][A][P]
16. Mozc `dictionary_oss` 중 Google 추가 항목의 라이선스(README 미기재) 법적 확인, NOTICE 문구. [I][A]
17. LLM 후보 보강 옵션(기본 꺼짐)을 v1에 넣을지. [I]
18. WebView2에서 한국어·일본어 IME 조합 이벤트 이중 커밋/음절 중간 도착 여부(`isComposing` 필터). [UI #14][A]

**에이전트/프로바이더/보안**
19. 로컬 서버별 네이티브 tool_calls 지원(oMLX, mlx_lm.server, mlx-openai-server, mlx-omni-server, Jan, KoboldCpp, LocalAI)은 프로브 실측으로 확정. [A]
20. Gemini 스키마 허용 키워드와 functionCall id 동작, `thought_signature` 보존 후에도 실패한다는 보고 재검증. OpenAI 추론 모델의 `max_completion_tokens` 판정 기준(메타 vs 400 분류). [A]
21. 사용자 결정 필요: 텍스트 폴백 프로토콜 기본 허용 여부, `max_steps` 기본값(클라우드 25 / 로컬 16 / 소형 8), Plan 모드 web_fetch 허용, 소형 프로필 web_fetch 기본 OFF. [UI #10][A]
22. 승인 `content_hash` 정규화 JSON 정의(edit diff 바이트 범위, CRLF/BOM). [P]
23. PowerShell AST 보조 프로세스 콜드 스타트 지연, pwsh 부재 시 대체 토크나이저의 보수성. [A]
24. `WH_KEYBOARD_LL` 훅과 백신·접근성 도구 충돌, macOS/Linux 주입 입력 감지 대안. [A]
25. 에뮬레이터 모드에서 메인 웹뷰가 신뢰 경계 안에 있는 구조적 한계(키패드·SIO 링이 JS에 있음). 완화책 외 근본 대안은 v2. [A]
26. 원격(UNC/매핑 드라이브) 워크스페이스 허용 여부(v1은 거부). [A]

**제품/배포**
27. 이름 "LLM Boy Advance"는 사용자 결정으로 확정. 공개 배포 전 "Boy/Advance" 표현의 상표 리스크 검토는 별도로 남긴다. ROM 헤더 타이틀·게임 코드·워드마크·베젤 각인은 교체 가능한 슬롯으로 유지. Galmuri README가 디자인 영감으로 언급하는 기기 폰트는 마크가 아니지만 결정 #8 점검 목록에 넣는다. [UI #7][F]
28. **사용자 결정 필요**: 배포 ROM의 헤더 로고 영역(0x04–0x9F). 실기 BIOS는 이 비트맵이 맞아야 부팅하고 부팅 화면에 표시하므로 결정 #2(실기 유효 ROM)와 결정 #8(Nintendo 마크 없음)이 충돌한다. 기본안: 배포·에뮬레이터용은 `HEADER_LOGO=zero`, 실기 플래시는 사용자가 로컬에서 `fill`로 빌드(§11.4). [UI #8]
29. `ui-ux-pro-max` 디자인 시스템 추론은 Python이 없어 미실행(CSV 직접 조회분만 반영). 필요 시 재실행. [UI #15]
30. GB/GBC Lite: `GBSIODriver` `writeSB` 시점 의존성은 GB Lite 착수 시 확인. [UI #13]

---

## 15. 출처

**1차 소스 (팩트체크 완료)**
- mGBA upstream 플랫폼 목록(WASM 없음): https://github.com/mgba-emu/mgba/tree/master/src/platform
- `GBASIODriver` 정의: https://raw.githubusercontent.com/mgba-emu/mgba/master/include/mgba/gba/interface.h
- SIO 타이밍·UART 미구현(`GBASIOTransferCycles`, `_sioFinish`): https://github.com/mgba-emu/mgba/blob/master/src/gba/sio.c
- `mPERIPH_GBA_LINK_PORT`, `_GBACoreSetPeripheral`: https://raw.githubusercontent.com/mgba-emu/mgba/master/src/gba/core.c
- Qt 프론트 `--script`(0.11): https://raw.githubusercontent.com/mgba-emu/mgba/master/src/platform/qt/ConfigController.cpp
- mGBA Lua 스크립팅: https://mgba.io/docs/scripting.html
- mGBA 0.10.5 릴리스: https://github.com/mgba-emu/mgba/releases/tag/0.10.5 · nightly: https://mgba.io/downloads.html
- thenick775/mgba WASM 포트: https://github.com/thenick775/mgba/tree/feature/wasm/src/platform/wasm · CMake: https://raw.githubusercontent.com/thenick775/mgba/feature/wasm/src/platform/wasm/CMakeLists.txt · Dockerfile: https://raw.githubusercontent.com/thenick775/mgba/feature/wasm/src/platform/wasm/docker/Dockerfile · 인터페이스: https://raw.githubusercontent.com/thenick775/mgba/feature/wasm/include/mgba/gba/interface.h
- `@thenick775/mgba-wasm`: https://registry.npmjs.org/@thenick775/mgba-wasm/latest
- Tauri 2.1.0 보안 헤더: https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.1.0 · https://v2.tauri.app/security/http-headers/
- gba-link-connection(MIT, LinkSPI, C 바인딩): https://github.com/afska/gba-link-connection · LICENSE: https://raw.githubusercontent.com/afska/gba-link-connection/master/LICENSE · LinkUART: https://raw.githubusercontent.com/afska/gba-link-connection/master/lib/LinkUART.hpp
- libtonc 상수: https://raw.githubusercontent.com/devkitPro/libtonc/master/include/tonc_memdef.h
- devkitPro installer v3.0.3: https://github.com/devkitPro/installer/releases/tag/v3.0.3
- Galmuri v2.40.4(OFL 1.1): https://github.com/quiple/galmuri/releases/tag/v2.40.4 · README: https://github.com/quiple/galmuri · 공식 페이지: https://quiple.dev/font/galmuri
- Butano 릴리스: https://github.com/GValiente/butano/releases · agb: https://crates.io/api/v1/crates/agb · 템플릿 툴체인: https://raw.githubusercontent.com/agbrs/template/master/rust-toolchain.toml
- Mozc `dictionary_oss` README: https://raw.githubusercontent.com/google/mozc/master/src/data/dictionary_oss/README.txt

**프로젝트 내부 문서**
- `docs/design/gba-ui-tech-spec-v1-draft.md` §7~§10 (에뮬레이터, 툴체인, 헤드리스 테스트, 설치, 미결)
- `docs/design/gb-lite-spec-v1.md` §7~§8, `docs/design/gb-lite-spec-v1-critique.md` §C~§G
- 기획 문서 `10_Projects/llm-boy-advance/00_기획_및_아키텍처_계획.md`의 "방향 전환" 블록(바인딩 결정 #1~#8)
- M0 증거: 커밋 `1783a7b`, `52520d1`; `scripts/build-rom.ps1`, `scripts/smoke-rom.ps1`, `tests/smoke/shot.lua`, `rom/Makefile`

### 리뷰 반영 (11-15)
- §11.3: `.gitignore`에 생성 Lua·WASM 산출물·`ja_dict.bin`·`.env*` 추가, 녹화 프로바이더 픽스처의 키 스크럽과 `fixtures_have_no_secrets` 검사 추가.
- §11.4: Makefile이 Docker 안에서 Node를 호출한다는 모순 제거(호스트 선행 생성만). `gbafix` 로고 채움이 결정 #8과 충돌함을 명시하고 `HEADER_LOGO=fill|zero` 옵션 도입, 잘못된 미결 참조(#22→#27) 수정.
- §11.6: T2 골든에 mGBA nightly 빌드 고정, T6에 IRQ 이전 RX 가시화 0건(즉시 주입 금지)·에뮬 스레드 비블록 검사, T5에 Windows cargo-fuzz 실패 시 대체 경로와 바이트 단위 직렬화 공유.
- M1: VBlank 밖 VRAM/OAM/PAL 쓰기 판정 방법을 실행 가능하게(단일 커밋 지점 grep, VCOUNT 오버런 카운터, Lua 워치포인트), OAM ≤128·팔레트 뱅크·OBJ VRAM·VBlank DMA 예산 검사 추가.
- M2: 60fps 측정 방법 명시. M3: 원시 비트율 상한(32KB/s) 대비 계측 검증, SI 확인·IRQ 전 재start 금지 검사 추가.
- M4: discovery 루프백 전용(LAN 스캔 금지), 키를 웹뷰로 되돌리지 않음.
- M5: 툴 목록을 결정 #6의 7종으로 고정, run_command 환경변수 키 제거·Job Object·ALWAYS 정확 매칭, web_fetch SSRF 차단, 주입 입력(`LLKHF_INJECTED`/JS 합성)으로 승인 불가 테스트, 프롬프트 인젝션·taint 시 ALWAYS 정지 테스트(2a) 추가.
- M7: 가상 COM 드라이버 의존 제거(프로세스 내 mock 스트림, 3 트랜스포트 공통 스위트), 헤더 로고 바이트 검사.
- §14 #28: 실기 부팅용 헤더 로고 vs 결정 #8 충돌을 사용자 결정 항목으로 승격.
