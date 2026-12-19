# M4 (a) 프로바이더 · 누산기 · 발견 · 키체인

상태: (a) 완료. (b)~(d)는 아직 시작하지 않음.

## 추가한 크레이트 (bridge, 사용자 승인 목록 안)
reqwest 0.12 (rustls-tls, stream, json, default-features off), tokio, tokio-util, futures, async-trait,
eventsource-stream 0.2, keyring 3 (macOS apple-native / Windows windows-native), secrecy 0.10, zeroize,
그리고 보조 크레이트 serde, serde_json, thiserror, bytes, url. rand는 아직 쓸 곳이 없어 넣지 않음.
regex는 승인 목록에 없어서 레드액터 매처는 직접 작성함.

## 모듈
- `bridge/src/providers/`: types, errors(§10.4.7 분류), http(타임아웃 10s/30s/15s, 재시도는 연결 실패와 429/503만, 최대 3회,
  키는 https나 루프백일 때만 전송), sse(SSE/NDJSON 프레이밍, `<think>`·특수 토큰 분리기), accumulator,
  openai_compat, ollama, anthropic, gemini, `HttpProvider` + `ChatProvider` 트레이트, `guard_stream`(첫 토큰·정지 타임아웃, 취소)
- `bridge/src/discovery/`: 루프백 전용 대상(127.0.0.1, ::1, 루프백인 `OLLAMA_HOST`만), 프로브당 300ms, TCP 연결로 빠르게 실패 판정,
  지문 판별: Ollama `/api/version`, **oMLX `/health`의 `engine_pool`**, LM Studio `/api/v0/models`, llama.cpp `/props`,
  KoboldCpp `/api/extra/version`, vLLM `owned_by:"vllm"`, 그 밖은 generic. `/v1/models`가 401이면 `needs_key`
- `bridge/src/security/`: secrets(`keyring`, 서비스 `llm-boy-advance`, 계정 화이트리스트, 바깥으로는 `KeyStatus{key_set, last4_masked}`만 반환),
  redact(전체 문자열과 스트리밍 처리, 보류 길이 256자, PEM 블록은 8192자)
- `bridge/examples/lba_discover.rs`: 이 Mac에서 실제로 발견을 돌려 보는 예제

## 시험 (`cargo test --features romsim`, 전부 통과)
- `tests/providers_fixtures.rs` (11개): 픽스처 14개를 8가지 청크 크기(UTF-8 바이트 중간 분할 포함)로 넣어도 결과가 같음.
  다룬 경우: 조각난 arguments, 객체 arguments, 반복되는 id, index 누락, id·index 둘 다 누락, Gemini `thoughtSignature`,
  OpenAI 호환 경유 `extra_content`, `[DONE]` 누락, 잘린 스트림, `<think>`와 특수 토큰, Anthropic thinking 서명과 빈 input, Ollama 완성형 tool call
- `tests/discovery_http.rs` (6개): 가짜 서버로 지문 판별(Ollama/oMLX/llama.cpp/vLLM), 닫힌 포트 5개가 각각 1ms 안에 실패,
  LAN 대상은 연결 시도 0건, 키는 헤더에만 있고 URL·본문·오류 메시지에는 없음, 평문 http로 LAN에 키 전송 거부, 클라우드 키 없음은 `E:NOKEY`,
  실제 키체인 왕복(시험용 서비스 이름 사용, 끝나면 삭제)
- 단위 시험: 레드액션 패턴 10종과 PEM·.env·저장된 값, 1~11자 청크 스트리밍 동등성, 오류 분류, MemoryStore 마스킹

## 실제 발견 결과 (이 Mac)
`127.0.0.1:8000` → oMLX (needs_key=true, default_model=Qwen2.5-Coder-3B-4bit). 나머지 13개 대상은 닫힘, 각각 1ms 미만. 전체 스캔 9ms.

## oMLX
- `/Applications/oMLX.app`, CLI `~/.omlx/bin/omlx`. 이미 실행 중(pid 4675 `omlx-server`), 127.0.0.1:8000
- 모델 디렉터리 `~/.omlx/models/mlx-community`: Qwen2.5-Coder-3B-4bit(기본), Qwen3.5-9B-MLX-4bit, gemma-4-e4b-it-4bit
- `auth.allow_unauthenticated_inference=false`라서 `/v1/*`는 API 키가 필요함. `/health`는 키 없이 열림.
  키 값은 읽지도 다루지도 않았음. 기준 1을 라이브로 확인하려면 다음 둘 중 하나가 필요함:
  (1) 앱 설정에서 oMLX 엔드포인트 키를 한 번 입력해 키체인 계정 `endpoint:<uuid>`에 저장, 또는
  (2) oMLX 설정에서 인증 없는 로컬 추론을 허용
