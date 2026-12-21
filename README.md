<div align="center">

<img src="docs/readme/icon.png" width="112" alt="LLM Boy Advance robot icon">

# LLM Boy Advance

**Chat with LLMs — and drive a coding agent — from a real Game Boy Advance ROM.**

A native GBA ROM written in C, running in an mGBA (WebAssembly) emulator inside a small desktop
app. The app's Rust bridge talks to local and cloud models over the GBA serial link.

[![Release](https://img.shields.io/github/v/release/202021042khj/llm-boy-advance?style=flat-square&color=3A56B5)](https://github.com/202021042khj/llm-boy-advance/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/202021042khj/llm-boy-advance/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/202021042khj/llm-boy-advance/actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/202021042khj/llm-boy-advance/total?style=flat-square&color=2e7d32)](https://github.com/202021042khj/llm-boy-advance/releases)
![Platforms](https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-lightgrey?style=flat-square)
![GBA](https://img.shields.io/badge/ROM-C%20%2B%20libtonc-8a2be2?style=flat-square)
![Bridge](https://img.shields.io/badge/bridge-Rust%20%2B%20Tauri%202-orange?style=flat-square)

**English** · [한국어](README.ko.md) · [日本語](README.ja.md)

[**Download**](#-download) · [Features](#-features) · [How it works](#-how-it-works) · [Real hardware](docs/real-hardware.md) · [Build](#-build-from-source)

<br>

<img src="docs/readme/screens.png" alt="Boot screen, chat, command approval, chat list, Japanese keyboard and model picker" width="100%">

<sub>Every screen above is a pixel-exact 240×160 frame from the ROM's golden tests, scaled 2×.</sub>

</div>

---

## ✨ Features

|  |  |
|---|---|
| 💬 **Chat on a GBA** | Streaming answers, word wrap and kinsoku for Korean, English and Japanese, collapsible "thinking" blocks, multiple saved conversations you can rename and delete. |
| 🤖 **Coding agent, approved on the GBA** | The model can read files, propose edits and run commands in a workspace you choose. Every risky step stops on an **Allow / Deny** screen on the GBA — the desktop has no approve button. |
| 🛡️ **Sandboxed by default** | Path and symlink/junction escape checks, TOCTOU-safe writes, shell command risk classification (POSIX and PowerShell AST), secrets stripped from child environments, process trees killed on stop. |
| 🔌 **Local and cloud models** | Ollama, LM Studio, oMLX and any OpenAI-compatible server, plus Claude, OpenAI and Gemini. Local servers are found automatically. |
| ⌨️ **Real input methods on a D-pad** | On-screen keyboard with Hangul composition, kana, and kana→kanji conversion from a Mozc-based dictionary. |
| 🎵 **Sounds like a handheld** | DirectSound BGM (5 voices, FIFO A + DMA), PSG UI sound effects, an animated boot screen, five themes. |
| 🔐 **Keys stay on the desktop** | API keys live only in the OS keychain and are shown masked. They never reach the ROM, the emulator or a log. |
| 🕹️ **Runs on a real GBA** | Flash the ROM to a cart and connect the console through a ~$4 Raspberry Pi Pico link adapter. The firmware ships with every release ([guide](docs/real-hardware.md); hardware testing still under way). |
| 🧠 **A model inside the ROM** | No PC at all? Pick **stories260K** under *This GBA*: a 260K-parameter story model runs on the GBA's own 16.8 MHz CPU (integer-only Llama, int8 weights in ROM, about 2–3 tokens per second). Type the start of a story and it continues it — in English, and like a small child. |
| 🔄 **Updates itself** | The app checks GitHub Releases, asks first, and installs only files signed with the project key. |

## 📦 Download

Grab the latest build from **[Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest)**.

| Platform | File |
|---|---|
| macOS — Apple Silicon | `LLM-Boy-Advance_<version>_aarch64.dmg` |
| macOS — Intel | `LLM-Boy-Advance_<version>_x64.dmg` |
| Windows 10/11 | `LLM-Boy-Advance_<version>_x64-setup.exe` |
| Linux | `LLM-Boy-Advance_<version>_amd64.AppImage` or `.deb` |
| GBA ROM only | `LLM-Boy-Advance_<version>.gba` — for other emulators or a [flash cart](docs/real-hardware.md) |
| Link adapter firmware | `LLM-Boy-Advance-Link_<version>_pico.uf2` — Raspberry Pi Pico, to [chat from a real GBA](docs/real-hardware.md) |

`SHA256SUMS.txt` lists the checksum of every file.

> [!NOTE]
> The installers are not signed with an Apple or Windows certificate yet.
> **macOS:** if the app "can't be opened", allow it under *System Settings → Privacy & Security → Open Anyway*
> (or run `xattr -cr "/Applications/LLM Boy Advance.app"`).
> **Windows:** in the SmartScreen dialog choose *More info → Run anyway*.

### First run

1. Start a local model server (for example `ollama serve`) — or open **Settings** in the app and add a cloud API key.
2. Press **START** on the boot screen. The models screen lists what the bridge found.
3. Pick a model and chat. For the agent, set a workspace folder in Settings first.

| GBA | Keyboard |
|---|---|
| D-pad | Arrow keys |
| A / B | X / Z (Backspace also works as B) |
| L / R | A / S |
| START / SELECT | Enter / Right Shift |

On the on-screen keyboard, tap **.,?** quickly to cycle `.` → `,` → `?`. Press **F1** to type with your PC keyboard and system IME instead.

## 🧩 How it works

```mermaid
flowchart LR
    subgraph App["Desktop app (Tauri 2)"]
        direction LR
        ROM["GBA ROM<br/><sub>C · libtonc</sub>"] -- "serial link<br/>NORMAL_32" --> EMU["mGBA<br/><sub>WebAssembly</sub>"]
        EMU -- "LBA-Link words" --> BR["Rust bridge<br/><sub>chat · agent · IME · policy</sub>"]
    end
    BR --> LOCAL["Local models<br/><sub>Ollama · LM Studio · oMLX · OpenAI-compatible</sub>"]
    BR --> CLOUD["Cloud models<br/><sub>Claude · OpenAI · Gemini</sub>"]
    BR --> WS[("Workspace<br/><sub>sandboxed files and commands</sub>")]
```

- **The ROM is a real GBA program.** It runs as the link-cable clock master. It follows real-hardware
  timing rules: SI handshakes, completion IRQs, a timeout on every wait, and VRAM writes only during VBlank.
  The emulator is not given any special treatment.
- **LBA-Link** is a small framed protocol over 32-bit serial words, with sequence numbers, CRC,
  retransmission and resync. Text is wrapped and substituted on the desktop, so the ROM only draws glyphs.
- **The bridge** owns everything that must not live on a GBA: providers, the agent loop, the sandbox
  policy, the Japanese dictionary and the keychain.

Want it on an actual console? See **[Running on real hardware](docs/real-hardware.md)**.

## 🛠️ Build from source

Requirements: Rust (stable), Node 24 + pnpm ≥ 12, Docker (for devkitARM and Emscripten).

```bash
git clone --recursive https://github.com/202021042khj/llm-boy-advance.git
cd llm-boy-advance

./scripts/fetch-tinyllm.sh        # on-GBA story model (~1 MB, optional; SHA-256 pinned)
./scripts/build-rom.sh            # GBA ROM  -> rom/llm-boy-advance.gba   (devkitARM in Docker)
./scripts/build-wasm.sh           # mGBA core -> app/public/mgba/          (emsdk in Docker)
# Japanese dictionary (optional, ~24 MB): see .github/workflows/release-please.yml

cd app && pnpm install && pnpm tauri dev
```

On Windows use `scripts/build-rom.ps1` from PowerShell 7. Run the tests with `scripts/test-all.sh`
(or `.ps1`).

<details>
<summary><b>Repository layout</b></summary>

| Path | What |
|---|---|
| `rom/` | GBA ROM: UI toolkit, OSK and IMEs, link driver, sound |
| `bridge/` | Rust bridge: LBA-Link, chat engine, agent, tools, sandbox policy, providers |
| `app/` | Tauri 2 desktop app: emulator page, bezel, settings, updater |
| `firmware/pico-link/` | Raspberry Pi Pico link adapter firmware (PIO SPI slave + USB CDC) |
| `tools/` | Asset generators: fonts, palettes, strings, music |
| `third_party/` | mGBA (WASM fork) and gba-link-connection, as submodules |
| `docs/` | Spec, milestone test reports, design notes |

</details>

## 🤝 Contributing

Issues and pull requests are welcome. Use [Conventional Commits](https://www.conventionalcommits.org/)
(`feat:`, `fix:`, …) and open pull requests against `dev`. Releases are cut from `main` by
release-please.

## 📜 Notices

LLM Boy Advance is an independent homebrew project. It is not affiliated with or endorsed by
Nintendo. It contains no Nintendo logo, trademark or BIOS. Third-party licenses are listed in
[`NOTICE`](NOTICE). The fonts are [Galmuri](https://github.com/quiple/galmuri) (SIL OFL 1.1).
