# M2-2 mGBA WASM build

## Command
```
./scripts/build-wasm.sh        # JOBS=N to override parallelism
```
- Uses local `tools/emsdk` (emsdk 6.0.5) + Homebrew cmake 4.5.1 + /usr/bin/make. If `tools/emsdk` is missing, it falls back to the `emscripten/emsdk:6.0.5` Docker image (untested; Docker does not work on this Mac).
- Steps: `embuilder build sdl2-mt`, then
  `emcmake cmake -S third_party/mgba -B build-wasm -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 "-DCMAKE_EXE_LINKER_FLAGS=--pre-js build-config/wasm/sab-shim.pre.js"`
  then `cmake --build build-wasm --target mgba.js`.
- `CMAKE_POLICY_VERSION_MINIMUM=3.5` lets cmake 4.x accept old `cmake_minimum_required` calls. The submodule is not edited.
- Link flags come from the submodule's `src/platform/wasm/CMakeLists.txt`: -O3, --flto, -pthread, PTHREAD_POOL_SIZE=5, USE_SDL=2, INITIAL_MEMORY=256mb, MODULARIZE + EXPORT_ES6 (`export default mGBA`), ENVIRONMENT=web,worker, WebGL2, ALLOW_TABLE_GROWTH, exported FS/cwrap/addFunction/removeFunction, `--pre-js pre.js` (the gbajs3 JS API), and `--preload-file shaders`.

## Outputs (app/public/mgba/, gitignored; build dir /build-wasm/ is gitignored)
| file | bytes |
|---|---|
| mgba.js | 263,346 |
| mgba.wasm | 1,624,133 |
| mgba.wasm.map | 342,365 |
| mgba.data (shaders) | 106,458 |
| mgba.d.ts | 21,057 |
| mgba.wrapper.js | 399 |

## SharedArrayBuffer shim
In the Tauri macOS build, `tauri://` hides the global `SharedArrayBuffer` (see spike-coop-coep.md).
`build-config/wasm/sab-shim.pre.js` restores it from `new WebAssembly.Memory({shared:true}).buffer.constructor`.
It goes in through an extra `--pre-js`, set with `CMAKE_EXE_LINKER_FLAGS` on the command line.
The submodule appends its own flags after ours, so the shim comes before the submodule's `pre.js`.
In the generated mgba.js, the shim sits inside the `mGBA()` factory body. It comes before the runtime's first use of SharedArrayBuffer and before `Module.loadGame`.
How pthread workers start: Emscripten spawns each worker with `name="em-pthread"` and the same mgba.js. The file ends with `isPthread&&mGBA()`, so every worker runs the factory and therefore runs the shim too.
The generated output is never patched by hand.

## Verified
- Build succeeds with only warnings.
- `WebAssembly.compile(mgba.wasm)` in Node succeeds: 448 imports, 76 exports, and an imported shared memory.
- The gbajs3 API is present. That includes `Module.loadGame`, `buttonPress`/`buttonUnpress`, `pauseGame`/`resumeGame`, `quickReload`, `setFastForwardMultiplier`, `saveState`/`loadState`, `FSInit`, `uploadRom` and `screenshot`. Exported C functions include `_loadGame`, `_buttonPress` and `_main`.

## Not yet verified
- The module was never fully instantiated. ENVIRONMENT=web,worker, so it will not run in Node; it needs a browser or Tauri, which is step 2-4.
- The shim has not been tested in the real tauri:// WebKit worker context.
- The Docker fallback path has not been run.
- llm-sio is injected from emu/llm-sio (see llm-sio.md).
