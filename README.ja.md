<div align="center">

<img src="docs/readme/icon.png" width="112" alt="LLM Boy Advance のロボットアイコン">

# LLM Boy Advance

**本物のゲームボーイアドバンス ROM から LLM と会話し、コーディングエージェントまで動かします。**

C で書かれたネイティブ GBA ROM が、小さなデスクトップアプリの中の mGBA(WebAssembly)エミュレーターで
動きます。アプリの Rust ブリッジが GBA のシリアルリンクを通して、ローカルモデルとクラウドモデルに接続します。

[![Release](https://img.shields.io/github/v/release/202021042khj/llm-boy-advance?style=flat-square&color=3A56B5)](https://github.com/202021042khj/llm-boy-advance/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/202021042khj/llm-boy-advance/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/202021042khj/llm-boy-advance/actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/202021042khj/llm-boy-advance/total?style=flat-square&color=2e7d32)](https://github.com/202021042khj/llm-boy-advance/releases)
![Platforms](https://img.shields.io/badge/macOS%20·%20Windows%20·%20Linux-lightgrey?style=flat-square)
![GBA](https://img.shields.io/badge/ROM-C%20%2B%20libtonc-8a2be2?style=flat-square)
![Bridge](https://img.shields.io/badge/bridge-Rust%20%2B%20Tauri%202-orange?style=flat-square)

[English](README.md) · [한국어](README.ko.md) · **日本語**

[**ダウンロード**](#-ダウンロード) · [機能](#-機能) · [仕組み](#-仕組み) · [実機で動かす](docs/real-hardware.ja.md) · [ビルド](#-ソースからビルド)

<br>

<img src="docs/readme/screens.png" alt="起動画面、チャット、コマンド承認、会話一覧、日本語キーボード、モデル選択" width="100%">

<sub>上の画面はすべて、ROM のゴールデンテストの 240×160 実フレームを 2 倍に拡大したものです。</sub>

</div>

---

## ✨ 機能

|  |  |
|---|---|
| 💬 **GBA でチャット** | ストリーミング応答、韓国語・英語・日本語の折り返しと禁則処理、折りたためる「思考中」ブロック、名前の変更と削除ができる複数の会話。 |
| 🤖 **GBA で承認するコーディングエージェント** | モデルが指定した作業フォルダでファイルを読み、編集を提案し、コマンドを実行します。危険な手順はすべて GBA の **Allow / Deny** 画面で止まります。デスクトップに承認ボタンはありません。 |
| 🛡️ **標準でサンドボックス** | パスとシンボリックリンク/ジャンクションの脱出チェック、TOCTOU に安全な書き込み、シェルコマンドの危険度分類(POSIX と PowerShell AST)、子プロセス環境からの秘密情報の除去、停止時のプロセスツリー終了。 |
| 🔌 **ローカルとクラウドのモデル** | Ollama、LM Studio、oMLX、OpenAI 互換サーバー、そして Claude、OpenAI、Gemini。ローカルサーバーは自動で見つけます。 |
| ⌨️ **十字キーで使える本物の入力方式** | ハングル合成、かな、Mozc ベースの辞書によるかな漢字変換ができる画面キーボード。 |
| 🎵 **携帯ゲーム機らしい音** | DirectSound BGM(5 声、FIFO A + DMA)、PSG 効果音、動く起動画面、テーマ 5 種。 |
| 🔐 **キーはデスクトップだけに** | API キーは OS のキーチェーンにだけ保存され、伏せ字で表示されます。ROM、エミュレーター、ログには一切渡りません。 |
| 🕹️ **本物の GBA で動く** | ROM をフラッシュカートに入れ、約 600 円の Raspberry Pi Pico リンクアダプターで PC につなぎます。ファームウェアは毎回のリリースに含まれます([ガイド](docs/real-hardware.ja.md)、実機テストは進行中)。 |
| 🧠 **ROM の中のモデル** | PC がなくても使えます。*This GBA* の **stories260K** を選ぶと、26 万パラメーターの物語モデルが GBA 自身の 16.8 MHz CPU で動きます(整数演算だけの Llama、ROM 内の int8 重み、毎秒約 2〜3 トークン)。物語の書き出しを入力すると続きを書きます。英語のみで、小さな子どもくらいの文章です。 |
| 🔄 **自動アップデート** | アプリが GitHub Releases を確認し、先に確認を取ってから、プロジェクトの鍵で署名されたファイルだけをインストールします。 |

## 📦 ダウンロード

最新版は **[Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest)** から入手できます。

| プラットフォーム | ファイル |
|---|---|
| macOS — Apple Silicon | `LLM-Boy-Advance_<バージョン>_aarch64.dmg` |
| macOS — Intel | `LLM-Boy-Advance_<バージョン>_x64.dmg` |
| Windows 10/11 | `LLM-Boy-Advance_<バージョン>_x64-setup.exe` |
| Linux | `LLM-Boy-Advance_<バージョン>_amd64.AppImage` または `.deb` |
| GBA ROM のみ | `LLM-Boy-Advance_<バージョン>.gba` — 他のエミュレーターや[フラッシュカート](docs/real-hardware.ja.md)用 |
| リンクアダプターのファームウェア | `LLM-Boy-Advance-Link_<バージョン>_pico.uf2` — Raspberry Pi Pico 用、[本物の GBA でチャット](docs/real-hardware.ja.md)するとき |

`SHA256SUMS.txt` にすべてのファイルのチェックサムがあります。

> [!NOTE]
> インストーラーはまだ Apple や Windows の証明書で署名されていません。
> **macOS:** 「開けません」と表示されたら、*システム設定 → プライバシーとセキュリティ → このまま開く* を押してください
> (または `xattr -cr "/Applications/LLM Boy Advance.app"` を実行)。
> **Windows:** SmartScreen の画面で *詳細情報 → 実行* を押してください。

### 初めての起動

1. ローカルモデルのサーバーを起動します(例: `ollama serve`)。またはアプリの **設定** でクラウドの API キーを入れます。
2. 起動画面で **START** を押します。モデル画面にブリッジが見つけたモデルが並びます。
3. モデルを選んで会話します。エージェントを使うには、先に設定で作業フォルダを指定してください。

| GBA | キーボード |
|---|---|
| 十字キー | 矢印キー |
| A / B | X / Z(Backspace も B) |
| L / R | A / S |
| START / SELECT | Enter / 右 Shift |

画面キーボードの **.,?** キーは素早く続けて押すと `.` → `,` → `?` の順に切り替わります。**F1** を押すと、
画面キーボードの代わりに PC のキーボードと OS の入力方式で入力できます。

## 🧩 仕組み

```mermaid
flowchart LR
    subgraph App["デスクトップアプリ (Tauri 2)"]
        direction LR
        ROM["GBA ROM<br/><sub>C · libtonc</sub>"] -- "シリアルリンク<br/>NORMAL_32" --> EMU["mGBA<br/><sub>WebAssembly</sub>"]
        EMU -- "LBA-Link ワード" --> BR["Rust ブリッジ<br/><sub>チャット · エージェント · 入力方式 · ポリシー</sub>"]
    end
    BR --> LOCAL["ローカルモデル<br/><sub>Ollama · LM Studio · oMLX · OpenAI 互換</sub>"]
    BR --> CLOUD["クラウドモデル<br/><sub>Claude · OpenAI · Gemini</sub>"]
    BR --> WS[("作業フォルダ<br/><sub>サンドボックス内のファイルとコマンド</sub>")]
```

- **ROM は本物の GBA プログラムです。** リンクケーブルのクロックマスターとして動き、実機のタイミング規則を
  守ります。SI ハンドシェイク、完了 IRQ、すべての待機にタイムアウトを設け、VRAM は VBlank 中にだけ書きます。
  エミュレーターだからといって甘くしている部分はありません。
- **LBA-Link** は 32 ビットのシリアルワード上の小さなフレームプロトコルです。シーケンス番号、CRC、再送、
  再同期を備えています。折り返しと文字の置き換えはデスクトップ側で行うので、ROM は文字を描くだけです。
- **ブリッジ** は GBA に置いてはいけないものをすべて受け持ちます。モデルへの接続、エージェントのループ、
  サンドボックスのポリシー、日本語辞書、キーチェーン。

実際のゲーム機で動かしたい場合は **[実機で動かす](docs/real-hardware.ja.md)** をご覧ください。

## 🛠️ ソースからビルド

必要なもの: Rust(stable)、Node 24 + pnpm 12 以上、Docker(devkitARM と Emscripten 用)。

```bash
git clone --recursive https://github.com/202021042khj/llm-boy-advance.git
cd llm-boy-advance

./scripts/fetch-tinyllm.sh        # GBA 内で動く物語モデル (~1 MB、任意、SHA-256 固定)
./scripts/build-rom.sh            # GBA ROM     -> rom/llm-boy-advance.gba  (Docker の devkitARM)
./scripts/build-wasm.sh           # mGBA コア   -> app/public/mgba/         (Docker の emsdk)
# 日本語辞書(任意、約 24 MB): .github/workflows/release-please.yml を参照

cd app && pnpm install && pnpm tauri dev
```

Windows では PowerShell 7 で `scripts/build-rom.ps1` を使ってください。テストは `scripts/test-all.sh`
(または `.ps1`)で実行します。

<details>
<summary><b>リポジトリの構成</b></summary>

| パス | 内容 |
|---|---|
| `rom/` | GBA ROM: UI ツールキット、画面キーボードと入力方式、リンクドライバー、サウンド |
| `bridge/` | Rust ブリッジ: LBA-Link、チャットエンジン、エージェント、ツール、サンドボックスのポリシー、モデル接続 |
| `app/` | Tauri 2 デスクトップアプリ: エミュレーター画面、ベゼル、設定、アップデート |
| `firmware/pico-link/` | Raspberry Pi Pico リンクアダプターのファームウェア(PIO SPI スレーブ + USB CDC) |
| `tools/` | アセット生成ツール: フォント、パレット、文字列、音楽 |
| `third_party/` | mGBA(WASM フォーク)と gba-link-connection のサブモジュール |
| `docs/` | 仕様書、マイルストーンのテスト報告、デザインノート |

</details>

## 🤝 コントリビュート

Issue とプルリクエストを歓迎します。[Conventional Commits](https://www.conventionalcommits.org/)
(`feat:`、`fix:` など)を使い、プルリクエストは `dev` ブランチに送ってください。リリースは release-please が
`main` から作ります。

## 📜 注意事項

LLM Boy Advance は独立したホームブリューのプロジェクトであり、Nintendo とは関係がなく、Nintendo の承認を
受けていません。Nintendo のロゴ、商標、BIOS は含まれていません。サードパーティのライセンスは
[`NOTICE`](NOTICE) にあります。フォントは [Galmuri](https://github.com/quiple/galmuri)(SIL OFL 1.1)です。
