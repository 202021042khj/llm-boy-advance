# M2-1 스파이크: COOP/COEP + Tauri IPC

날짜: 2026-12-18. 플랫폼: macOS 27.3 arm64 (WKWebView). Windows WebView2는 아직 미검증.

## 버전
- tauri 2.13.1 (crate), tauri-build/codegen/macros 2.8.1, tao 0.38.0
- @tauri-apps/cli 2.13.1, @tauri-apps/api 2.13.0, vite 6.4.6, typescript 5.9.3
- Node 20.19.6 + pnpm, Rust 1.100 (Homebrew)

## 설정
`app/src-tauri/tauri.conf.json`의 `app.security`는 스펙 §9.7 그대로다.
```json
"headers": {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp"
},
"csp": { "connect-src": "'self' ipc: http://ipc.localhost", "script-src": "'self' 'wasm-unsafe-eval'", "worker-src": "'self' blob:", ... }
```
`app/vite.config.ts`의 `server.headers`와 `preview.headers`에 같은 COOP/COEP를 넣었다.

## 자동 검증 방법
`app/src/main.ts`가 검사 결과를 JSON으로 만들어 Rust 커맨드 `report_spike`에 보낸다. 이 커맨드는 `SPIKE_RESULT {json}`을 stdout에 찍고 앱을 종료한다.
검사 항목은 다음과 같다.
- `crossOriginIsolated`, 전역 `SharedArrayBuffer`
- 공유 `WebAssembly.Memory` + Atomics
- Worker에 공유 메모리를 넘겨 쓰기 확인
- 페이지 응답 헤더
- `ping(41)`과 200회 왕복 p50/p99
- `Channel<u32>`로 5개 메시지 수신
- postMessage 폴백 경고가 떴는지 (`console.warn` 가로채기)

- dev: `cd app && timeout 300 pnpm tauri dev`
- 빌드: `pnpm tauri build --debug --no-bundle && ./src-tauri/target/debug/llm-boy-advance`

## 결과
dev (`http://localhost:1420`):
```
SPIKE_RESULT {"origin":"http://localhost:1420","crossOriginIsolated":true,"sabType":"function","isSecureContext":true,"sabOk":true,"wasmSharedMemory":true,"wasmSharedAtomicsOk":true,"workerSharedOk":true,"workerSabType":"function","workerCoi":true,"perfNowRes":0.02,"pageCoop":"same-origin","pageCoep":"require-corp","ping":42,"pingP50ms":0.14,"pingP99ms":0.2,"channelCount":5,"channelData":[0,1,2,3,4],"postMessageFallback":false,"warnings":[],"errors":[]}
```
빌드 바이너리 (`tauri://localhost`):
```
SPIKE_RESULT {"origin":"tauri://localhost","crossOriginIsolated":true,"sabType":"undefined","isSecureContext":true,"sabOk":false,"wasmSharedMemory":true,"wasmSharedBufferCtor":"[object SharedArrayBuffer]","wasmSharedAtomicsOk":true,"sabPolyfillOk":true,"workerSharedOk":true,"workerSabType":"undefined","workerCoi":true,"perfNowRes":1,"pageCoop":"same-origin","pageCoep":"require-corp","ping":42,"pingP50ms":0,"pingP99ms":1,"channelCount":5,"channelData":[0,1,2,3,4],"postMessageFallback":false,"warnings":[],"errors":["sab: ReferenceError: Can't find variable: SharedArrayBuffer"]}
```
(위 두 줄에서 `ua` 필드는 생략했다.)

### 발견: WKWebView + `tauri://`의 SAB 생성자 숨김
`tauri://`에서는 헤더가 적용되고 `crossOriginIsolated === true`가 나온다. 그런데도 WebKit은 **전역 `SharedArrayBuffer` 생성자를 노출하지 않는다.** 메인 스레드와 워커 모두 그렇다.
`performance.now()` 해상도도 1ms로 거칠다. dev의 http에서는 0.02ms다.
다만 공유 `WebAssembly.Memory`는 동작한다. 그 buffer는 진짜 SharedArrayBuffer이고, Atomics와 워커 공유도 정상이다.

동작한 우회책은 다음과 같다. 스크립트 시작 시 아래처럼 생성자를 복구한다. 이렇게 하면 `new SharedArrayBuffer(n)`이 동작한다(`sabPolyfillOk: true`).
```ts
if (typeof SharedArrayBuffer === "undefined")
  globalThis.SharedArrayBuffer = new WebAssembly.Memory({initial:1, maximum:1, shared:true}).buffer.constructor;
```
Emscripten pthread 빌드는 워커 안에서도 `SharedArrayBuffer`를 참조할 수 있다. 그래서 pthread 워커 진입부(또는 `Module` 프리앰블)에도 같은 폴리필을 넣어야 한다.

## 결정
**스레드(pthread) 경로 유지.**
- COOP/COEP 헤더는 dev와 빌드 양쪽에서 실제로 붙는다.
- invoke와 Channel은 커스텀 프로토콜로 동작하고 postMessage 폴백은 없다.
- 공유 wasm 메모리 + 워커 + Atomics도 양쪽에서 동작한다.
- 빌드 경로(macOS)에서는 SAB 생성자 폴리필이 필요하다.
- 단일 스레드 폴백은 아직 필요 없다.

## 미검증
- Windows WebView2 (`http://tauri.localhost`, `http://ipc.localhost`). 스펙의 1차 대상이다.
- 실제 Emscripten pthread 빌드(mGBA)가 폴리필로 뜨는지.
- 워커 쪽 `Atomics.wait`.
- raw 바이너리 invoke 성능과 60Hz 링크 펌프.
- release(최적화) 빌드. 이번에는 debug 빌드만 확인했다.
- `ping`/`stream`/`report_spike`는 스파이크용 커맨드다. 이후 단계에서 정리한다.
