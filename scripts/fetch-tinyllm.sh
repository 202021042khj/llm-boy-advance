#!/usr/bin/env bash
# Downloads the offline story model that the ROM bundles (rom/src/llm, tools/tinyllm):
# stories260K + its 512-token tokenizer from karpathy/tinyllamas (MIT), pinned to one
# revision and checked against SHA-256. Output: tools/downloads/tinyllm/ (gitignored).
# Without these files the ROM still builds; the on-GBA model is then left out.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
dir="$repo/tools/downloads/tinyllm"
rev=0bd21da7698eaf29a0d7de3992de8a46ef624add
base="https://huggingface.co/karpathy/tinyllamas/resolve/$rev/stories260K"
mkdir -p "$dir"
fetch() {
  local name=$1 sum=$2 f="$dir/$1"
  if [ -f "$f" ] && echo "$sum  $f" | shasum -a 256 -c - >/dev/null 2>&1; then echo "tinyllm: $name ok"; return; fi
  echo "tinyllm: downloading $name"
  curl -fsSL -o "$f.part" "$base/$name"
  echo "$sum  $f.part" | shasum -a 256 -c - >/dev/null || { rm -f "$f.part"; echo "tinyllm: $name checksum mismatch" >&2; exit 1; }
  mv "$f.part" "$f"
}
fetch stories260K.bin b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696
fetch tok512.bin      037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312
