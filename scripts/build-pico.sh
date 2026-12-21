#!/usr/bin/env bash
# Builds and tests the link adapter firmware (firmware/pico-link) in Docker.
#   1. host tests: link_core + the assembled PIO program in an interpreter against a GBA model
#   2. firmware:   firmware/pico-link/build/lba-pico-link.uf2
# Usage: scripts/build-pico.sh [--test-only]
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
image=lba-pico-sdk:2.1.1
docker build -q -t "$image" "$repo/firmware/pico-link" >/dev/null
build_fw=1; [ "${1:-}" = --test-only ] && build_fw=0
docker run --rm -e BUILD_FW=$build_fw -v "$repo:/work" -w /work/firmware/pico-link "$image" bash -c '
  set -euo pipefail
  mkdir -p build/test
  pioasm -o hex src/gba_spi.pio build/test/gba_spi.hex
  cc -std=c11 -O1 -Wall -Wextra -Werror -Isrc test/test_link.c src/link_core.c -o build/test/test_link
  build/test/test_link build/test/gba_spi.hex
  if [ "$BUILD_FW" = 1 ]; then
    cmake -S . -B build -DPICO_BOARD=pico -DCMAKE_BUILD_TYPE=Release >/dev/null
    cmake --build build -j
    ls -l build/lba-pico-link.uf2
  fi
'
