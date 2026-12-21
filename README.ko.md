<div align="center">

<img src="docs/readme/icon.png" width="112" alt="LLM Boy Advance 로봇 아이콘">

# LLM Boy Advance

**진짜 게임보이 어드밴스 롬에서 LLM과 대화하고, 코딩 에이전트까지 부립니다.**

C로 작성한 GBA 네이티브 롬이 작은 데스크톱 앱 안의 mGBA(WebAssembly) 에뮬레이터에서 실행됩니다.
앱의 Rust 브리지가 GBA 시리얼 링크를 통해 로컬 모델과 클라우드 모델에 연결합니다.

[![Release](https://img.shields.io/github/v/release/202021042khj/llm-boy-advance?style=flat-square&color=3A56B5)](https://github.com/202021042khj/llm-boy-advance/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/202021042khj/llm-boy-advance/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/202021042khj/llm-boy-advance/actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/202021042khj/llm-boy-advance/total?style=flat-square&color=2e7d32)](https://github.com/202021042khj/llm-boy-advance/releases)
![Platforms](https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-lightgrey?style=flat-square)
![GBA](https://img.shields.io/badge/ROM-C%20%2B%20libtonc-8a2be2?style=flat-square)
![Bridge](https://img.shields.io/badge/bridge-Rust%20%2B%20Tauri%202-orange?style=flat-square)

[English](README.md) · **한국어** · [日本語](README.ja.md)

[**다운로드**](#-다운로드) · [기능](#-기능) · [동작 원리](#-동작-원리) · [실기에서 실행](docs/real-hardware.ko.md) · [빌드](#-소스에서-빌드)

<br>

<img src="docs/readme/screens.png" alt="부팅 화면, 채팅, 명령 승인, 대화 목록, 일본어 키보드, 모델 선택" width="100%">

<sub>위 화면은 모두 롬 골든 테스트의 240×160 실제 프레임을 2배로 키운 것입니다.</sub>

</div>

---

## ✨ 기능

|  |  |
|---|---|
| 💬 **GBA에서 채팅** | 스트리밍 답변, 한국어·영어·일본어 줄바꿈과 금칙 처리, 접을 수 있는 "생각 중" 블록, 이름 변경과 삭제가 되는 여러 대화 저장. |
| 🤖 **GBA에서 승인하는 코딩 에이전트** | 모델이 지정한 작업 폴더에서 파일을 읽고, 수정을 제안하고, 명령을 실행합니다. 위험한 단계는 모두 GBA의 **Allow / Deny** 화면에서 멈춥니다. 데스크톱에는 승인 버튼이 없습니다. |
| 🛡️ **기본이 샌드박스** | 경로와 심볼릭 링크/정션 탈출 검사, TOCTOU에 안전한 쓰기, 셸 명령 위험도 분류(POSIX와 PowerShell AST), 자식 프로세스 환경에서 비밀 값 제거, 중지 시 프로세스 트리 종료. |
| 🔌 **로컬과 클라우드 모델** | Ollama, LM Studio, oMLX, OpenAI 호환 서버, 그리고 Claude, OpenAI, Gemini. 로컬 서버는 자동으로 찾습니다. |
| ⌨️ **십자키로 쓰는 진짜 입력기** | 한글 조합, 가나, Mozc 기반 사전을 쓰는 가나→한자 변환이 되는 화면 키보드. |
| 🎵 **휴대용 게임기 같은 소리** | DirectSound BGM(5성부, FIFO A + DMA), PSG 효과음, 움직이는 부팅 화면, 테마 5종. |
| 🔐 **키는 데스크톱에만** | API 키는 OS 키체인에만 저장되고 가려진 채로 표시됩니다. 롬, 에뮬레이터, 로그 어디에도 가지 않습니다. |
| 🕹️ **진짜 GBA에서 실행** | 롬을 플래시 카트에 넣고, 약 5천 원짜리 Raspberry Pi Pico 링크 어댑터로 PC에 연결합니다. 펌웨어는 릴리스마다 함께 배포됩니다([가이드](docs/real-hardware.ko.md), 실기 시험 진행 중). |
| 🧠 **롬 안에 든 모델** | PC가 아예 없어도 됩니다. *This GBA* 아래 **stories260K**를 고르면 파라미터 26만 개짜리 이야기 모델이 GBA 자체의 16.8 MHz CPU에서 돕니다(정수 연산만 쓰는 Llama, 롬에 든 int8 가중치, 초당 약 2~3토큰). 이야기 첫머리를 쓰면 이어서 써 줍니다. 영어만, 그리고 어린아이 수준입니다. |
| 🔄 **스스로 업데이트** | 앱이 GitHub Releases를 확인하고, 먼저 물어본 뒤, 프로젝트 키로 서명된 파일만 설치합니다. |

## 📦 다운로드

**[Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest)**에서 최신 버전을 받으세요.

| 플랫폼 | 파일 |
|---|---|
| macOS — Apple Silicon | `LLM-Boy-Advance_<버전>_aarch64.dmg` |
| macOS — Intel | `LLM-Boy-Advance_<버전>_x64.dmg` |
| Windows 10/11 | `LLM-Boy-Advance_<버전>_x64-setup.exe` |
| Linux | `LLM-Boy-Advance_<버전>_amd64.AppImage` 또는 `.deb` |
| GBA 롬만 | `LLM-Boy-Advance_<버전>.gba` — 다른 에뮬레이터나 [플래시 카트](docs/real-hardware.ko.md)용 |
| 링크 어댑터 펌웨어 | `LLM-Boy-Advance-Link_<버전>_pico.uf2` — Raspberry Pi Pico용, [진짜 GBA로 채팅](docs/real-hardware.ko.md)할 때 |

`SHA256SUMS.txt`에 모든 파일의 체크섬이 있습니다.

> [!NOTE]
> 설치 파일은 아직 Apple이나 Windows 인증서로 서명되지 않았습니다.
> **macOS:** 앱이 "열 수 없다"고 나오면 *시스템 설정 → 개인정보 보호 및 보안 → 그래도 열기*를 누르세요
> (또는 `xattr -cr "/Applications/LLM Boy Advance.app"` 실행).
> **Windows:** SmartScreen 창에서 *추가 정보 → 실행*을 누르세요.

### 처음 실행

1. 로컬 모델 서버를 켭니다(예: `ollama serve`). 또는 앱의 **설정**에서 클라우드 API 키를 넣습니다.
2. 부팅 화면에서 **START**를 누릅니다. 모델 화면에 브리지가 찾은 모델이 나옵니다.
3. 모델을 고르고 대화합니다. 에이전트를 쓰려면 먼저 설정에서 작업 폴더를 지정하세요.

| GBA | 키보드 |
|---|---|
| 십자키 | 방향키 |
| A / B | X / Z (Backspace도 B) |
| L / R | A / S |
| START / SELECT | Enter / 오른쪽 Shift |

화면 키보드에서 **.,?** 키를 빠르게 연달아 누르면 `. → , → ?` 순서로 바뀝니다. **F1**을 누르면 화면
키보드 대신 PC 키보드와 OS 입력기로 입력합니다.

## 🧩 동작 원리

```mermaid
flowchart LR
    subgraph App["데스크톱 앱 (Tauri 2)"]
        direction LR
        ROM["GBA 롬<br/><sub>C · libtonc</sub>"] -- "시리얼 링크<br/>NORMAL_32" --> EMU["mGBA<br/><sub>WebAssembly</sub>"]
        EMU -- "LBA-Link 워드" --> BR["Rust 브리지<br/><sub>채팅 · 에이전트 · 입력기 · 정책</sub>"]
    end
    BR --> LOCAL["로컬 모델<br/><sub>Ollama · LM Studio · oMLX · OpenAI 호환</sub>"]
    BR --> CLOUD["클라우드 모델<br/><sub>Claude · OpenAI · Gemini</sub>"]
    BR --> WS[("작업 폴더<br/><sub>샌드박스 안의 파일과 명령</sub>")]
```

- **롬은 진짜 GBA 프로그램입니다.** 링크 케이블의 클록 마스터로 동작하고 실기 타이밍 규칙을
  지킵니다. SI 핸드셰이크, 완료 IRQ, 모든 대기에 타임아웃을 두고, VRAM은 VBlank에만 씁니다.
  에뮬레이터라고 봐주는 부분은 없습니다.
- **LBA-Link**는 32비트 시리얼 워드 위의 작은 프레임 프로토콜입니다. 순번, CRC, 재전송, 재동기화를
  갖췄습니다. 줄바꿈과 글자 치환은 데스크톱에서 하므로 롬은 글자를 그리기만 합니다.
- **브리지**는 GBA에 두면 안 되는 일을 모두 맡습니다. 모델 연결, 에이전트 루프, 샌드박스 정책,
  일본어 사전, 키체인.

실제 게임기에서 돌리고 싶다면 **[실기에서 실행하기](docs/real-hardware.ko.md)**를 보세요.

## 🛠️ 소스에서 빌드

필요한 것: Rust(stable), Node 24 + pnpm 12 이상, Docker(devkitARM과 Emscripten용).

```bash
git clone --recursive https://github.com/202021042khj/llm-boy-advance.git
cd llm-boy-advance

./scripts/fetch-tinyllm.sh        # GBA 안에서 도는 이야기 모델 (~1 MB, 선택, SHA-256 고정)
./scripts/build-rom.sh            # GBA 롬      -> rom/llm-boy-advance.gba  (Docker의 devkitARM)
./scripts/build-wasm.sh           # mGBA 코어   -> app/public/mgba/         (Docker의 emsdk)
# 일본어 사전(선택, 약 24MB): .github/workflows/release-please.yml 참고

cd app && pnpm install && pnpm tauri dev
```

Windows에서는 PowerShell 7에서 `scripts/build-rom.ps1`을 쓰세요. 테스트는 `scripts/test-all.sh`
(또는 `.ps1`)로 돌립니다.

<details>
<summary><b>저장소 구조</b></summary>

| 경로 | 내용 |
|---|---|
| `rom/` | GBA 롬: UI 툴킷, 화면 키보드와 입력기, 링크 드라이버, 사운드 |
| `bridge/` | Rust 브리지: LBA-Link, 채팅 엔진, 에이전트, 도구, 샌드박스 정책, 모델 연결 |
| `app/` | Tauri 2 데스크톱 앱: 에뮬레이터 화면, 베젤, 설정, 업데이트 |
| `firmware/pico-link/` | Raspberry Pi Pico 링크 어댑터 펌웨어(PIO SPI 슬레이브 + USB CDC) |
| `tools/` | 에셋 생성기: 폰트, 팔레트, 문자열, 음악 |
| `third_party/` | mGBA(WASM 포크)와 gba-link-connection 서브모듈 |
| `docs/` | 사양서, 마일스톤 테스트 보고서, 디자인 노트 |

</details>

## 🤝 기여하기

이슈와 풀 리퀘스트를 환영합니다. [Conventional Commits](https://www.conventionalcommits.org/)
(`feat:`, `fix:` 등)를 쓰고, 풀 리퀘스트는 `dev` 브랜치로 보내 주세요. 릴리스는 release-please가
`main`에서 만듭니다.

## 📜 고지

LLM Boy Advance는 독립 홈브루 프로젝트이며 Nintendo와 관계가 없고 Nintendo의 보증을 받지
않았습니다. Nintendo 로고, 상표, BIOS를 포함하지 않습니다. 서드파티 라이선스는
[`NOTICE`](NOTICE)에 있습니다. 폰트는 [갈무리](https://github.com/quiple/galmuri)(SIL OFL 1.1)입니다.
