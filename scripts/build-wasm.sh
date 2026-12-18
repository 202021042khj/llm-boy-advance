#!/usr/bin/env bash
# Build mGBA WASM core (third_party/mgba, thenick775 feature/wasm) -> app/public/mgba/
# Prefers local tools/emsdk; falls back to emscripten/emsdk:6.0.5 Docker image.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/third_party/mgba"
BUILD="$ROOT/build-wasm"
OUT="$ROOT/app/public/mgba"
SHIM="$ROOT/build-config/wasm/sab-shim.pre.js"
LLM_SIO="$ROOT/emu/llm-sio"   # injected via CMAKE_PROJECT_mGBA_INCLUDE (docs/m2/llm-sio.md)
JOBS="${JOBS:-$(sysctl -n hw.ncpu 2>/dev/null || nproc)}"
CMAKE_ARGS=(-DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5
  "-DCMAKE_EXE_LINKER_FLAGS=--pre-js $SHIM"
  "-DCMAKE_PROJECT_mGBA_INCLUDE=$LLM_SIO/inject.cmake")

copy_out() {
  mkdir -p "$OUT"
  cp "$BUILD"/wasm/mgba.js "$BUILD"/wasm/mgba.wasm "$OUT"/
  for f in mgba.data mgba.wasm.map mgba.d.ts mgba.wrapper.js; do
    [ -f "$BUILD/wasm/$f" ] && cp "$BUILD/wasm/$f" "$OUT"/ || true
  done
  # mgba.d.ts comes from the submodule; append the llm-sio declarations (namespace merge).
  cat "$LLM_SIO/llm-sio.d.ts" >> "$OUT/mgba.d.ts"
  ls -l "$OUT"
}

if [ -f "$ROOT/tools/emsdk/emsdk_env.sh" ]; then
  # shellcheck disable=SC1091
  source "$ROOT/tools/emsdk/emsdk_env.sh" >/dev/null 2>&1
  command -v cmake >/dev/null || { echo "cmake not found" >&2; exit 1; }
  embuilder build sdl2-mt
  mkdir -p "$BUILD"
  emcmake cmake -S "$SRC" -B "$BUILD" "${CMAKE_ARGS[@]}"
  cmake --build "$BUILD" --target mgba.js -j "$JOBS"
else
  echo "No local emsdk; using Docker emscripten/emsdk:6.0.5" >&2
  docker run --rm -v "$ROOT:/src" -w /src emscripten/emsdk:6.0.5 bash -c "
    apt-get update -qq && apt-get install -y -qq cmake make >/dev/null &&
    embuilder build sdl2-mt &&
    emcmake cmake -S third_party/mgba -B build-wasm -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
      '-DCMAKE_EXE_LINKER_FLAGS=--pre-js /src/build-config/wasm/sab-shim.pre.js' \
      -DCMAKE_PROJECT_mGBA_INCLUDE=/src/emu/llm-sio/inject.cmake &&
    cmake --build build-wasm --target mgba.js -j $JOBS"
fi
copy_out
