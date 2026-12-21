# Changelog

## [0.4.0](https://github.com/202021042khj/llm-boy-advance/compare/v0.3.0...v0.4.0) (2026-12-21)


### Features

* extended provider timeout / openAI model filter ([b972200](https://github.com/202021042khj/llm-boy-advance/commit/b972200d57de405e927929463f52b383d1677666))
* on-GBA story model, VBlank-driven sound, Gemini fixes ([ab6540f](https://github.com/202021042khj/llm-boy-advance/commit/ab6540fea37904e01623f592795cc288d208dd90))
* **rom:** mix sound at the end of the VBlank IRQ, nested ([7cb3337](https://github.com/202021042khj/llm-boy-advance/commit/7cb33370fe371934c34f32997ac7d43e498c24d0))
* **rom:** model list holds 80 entries with shared provider labels ([0a29916](https://github.com/202021042khj/llm-boy-advance/commit/0a29916177cf76b83dfcbdb4dcca07be190c41f4))
* **rom:** offline story model that runs on the GBA itself ([32c4c8c](https://github.com/202021042khj/llm-boy-advance/commit/32c4c8cc71606691e52dde0710ac8dbae05cefd4))


### Bug Fixes

* **bridge:** answer MODEL_LIST_REQ with up to 40 models ([7bfe35b](https://github.com/202021042khj/llm-boy-advance/commit/7bfe35bd3c5346334fa2f1b23bfc130bcbc79e41))
* **bridge:** hide non-chat Gemini models from the model list ([7c1f92d](https://github.com/202021042khj/llm-boy-advance/commit/7c1f92de84cdce047e11fb219c40127ef51018d5))
* **bridge:** keep provider error text, log it, stream Gemini thoughts ([20f257d](https://github.com/202021042khj/llm-boy-advance/commit/20f257d623b520b1770ecd8265acdd915e20c90f))
* **bridge:** OpenAI cloud list keeps chat models, newest first ([70b0d1f](https://github.com/202021042khj/llm-boy-advance/commit/70b0d1f762064c4bea3bdf912ed8dc856393299d))
* **bridge:** stream thoughts for Gemini aliases too ([767f268](https://github.com/202021042khj/llm-boy-advance/commit/767f2680d46e5311a17e3f78d7a09dc6b18dd78f))
* **bridge:** wait 120 s for the first token, 60 s between chunks ([f05359d](https://github.com/202021042khj/llm-boy-advance/commit/f05359d6e88567cd139350ff1bef08263c752dce))
* macOS-schema.json ([7563b5d](https://github.com/202021042khj/llm-boy-advance/commit/7563b5d93c3891c1fa52351b3523808592df38ea))
* **rom:** list up to 40 models and guard the EWRAM result area ([5218954](https://github.com/202021042khj/llm-boy-advance/commit/5218954c2296f94dd16eff8643c715e5ab9f48f2))

## [0.3.0](https://github.com/202021042khj/llm-boy-advance/compare/v0.2.0...v0.3.0) (2026-12-21)


### Features

* **app:** connect a real GBA through the USB link adapter ([caa649b](https://github.com/202021042khj/llm-boy-advance/commit/caa649bf8b1aea3044c0e5c58c5ce0835496bc1f))
* **firmware:** Raspberry Pi Pico link adapter for a real GBA ([6676e09](https://github.com/202021042khj/llm-boy-advance/commit/6676e0974cdfa00a143e83ee78831389bbf91fd1))
* publish the GBA ROM in every release ([82569dd](https://github.com/202021042khj/llm-boy-advance/commit/82569ddc80406cf214e3877dc67a0dc54b4ff420))
* Real GBA support (Pico link adapter, ROM in releases, docs in 3 languages) ([0e759a0](https://github.com/202021042khj/llm-boy-advance/commit/0e759a02a358ceffdee65cfba32d97939ef692d4))


### Bug Fixes

* **app:** open the settings window from an async command ([8aebe62](https://github.com/202021042khj/llm-boy-advance/commit/8aebe625017c3bbd8ea085eea70cec2477c34c63))

## [0.2.0](https://github.com/202021042khj/llm-boy-advance/compare/v0.1.0...v0.2.0) (2026-12-21)


### Features

* in-app updates, Intel Mac and Linux builds, release checksums ([28e2def](https://github.com/202021042khj/llm-boy-advance/commit/28e2def1625671604147454634d497c0816249d2))
* in-app updates, Intel Mac and Linux builds, release checksums ([af60728](https://github.com/202021042khj/llm-boy-advance/commit/af6072815e4ca9d410984d893c252b84ff96900c))

## 0.1.0 (2026-12-21)


### Features

* DirectSound 샘플 BGM, 조작 효과음, 부팅 애니메이션 ([f26bb57](https://github.com/202021042khj/llm-boy-advance/commit/f26bb57c298993832387a333b5baae2a0fd84025))
* M1 1~2단계 — 계약 헤더, 에셋 생성기, 골든 하네스, 통합 스펙 ([140bc12](https://github.com/202021042khj/llm-boy-advance/commit/140bc12887fac2cd4fb14e5fffc7b90b049b87e7))
* M1 롬 렌더 코어 — VBlank 커밋, VWF 블리터, 글리프 조회, 화면 3종 ([18bacd7](https://github.com/202021042khj/llm-boy-advance/commit/18bacd786838815124296b114aaa71d226761930))
* M2-1 Tauri v2 COOP/COEP·IPC 스파이크 — 멀티스레드 경로 확정 ([aca17ec](https://github.com/202021042khj/llm-boy-advance/commit/aca17ecda85074f4416a9762cc3a81b2b6676275))
* M2-2 mGBA WASM 코어 빌드 스크립트와 SAB 우회 ([1949aab](https://github.com/202021042khj/llm-boy-advance/commit/1949aab0b17daecc34e0c01eb0f5edaf9e34d650))
* M2-3 llm-sio NORMAL_32 드라이버 — 정확한 전송 타이밍과 SPSC 링 ([6a6efa7](https://github.com/202021042khj/llm-boy-advance/commit/6a6efa7a8bee678e73f588baea10c2bd3ba90755))
* M2-4 Tauri 앱에서 mGBA 실행, JS 펌프·Rust 루프백 링크 연결 ([78739de](https://github.com/202021042khj/llm-boy-advance/commit/78739de1522b874d4eb6f886127a12e056a48503))
* M2-5 오리지널 베젤과 키 매핑 ([7cf1ee6](https://github.com/202021042khj/llm-boy-advance/commit/7cf1ee64a91d1cbb5d8fdf975cd1d446fd06f9cb))
* M3 LBA-Link v1 — ROM·Rust 프로토콜, 오프라인 큐, Link test ([5c785d0](https://github.com/202021042khj/llm-boy-advance/commit/5c785d08519a0242496c1fe10412864aae38fa2b))
* M4 채팅·화면 키보드 — 채팅 엔진, 모델 선택, OSK 4레이어, 설정 창 ([d80f9a8](https://github.com/202021042khj/llm-boy-advance/commit/d80f9a81b2a17a603d4860f2a90bda18adb2d0a8))
* M4-a 프로바이더·스트리밍 누산기·로컬 서버 발견·키체인 ([8c2fd63](https://github.com/202021042khj/llm-boy-advance/commit/8c2fd639571745fc26a07bae3785c77c0e93aee0))
* M5 에이전트 런타임 — 도구·정책·승인·생각 카드 ([4e9a0de](https://github.com/202021042khj/llm-boy-advance/commit/4e9a0de63057a28059208e0fc9879af6d108a2d0))
* M6 일본어 한자 변환·다국어·오프라인·대화 목록 ([71bdfe2](https://github.com/202021042khj/llm-boy-advance/commit/71bdfe23e162c317cefe96380943c795c88c5c50))
* M7 하드닝·패키징(macOS) — 효과음, 베젤 창 크기, 앱 아이콘, 시리얼 트랜스포트 ([b402791](https://github.com/202021042khj/llm-boy-advance/commit/b402791a0f81d6276abee97547d88fb47818bda0))
* PSG 칩튠 BGM 2곡과 효과음 보강 ([dc54078](https://github.com/202021042khj/llm-boy-advance/commit/dc540785ca054b4820516254836581ae3751e0e2))
* rename and delete conversations from the chat list ([d47368a](https://github.com/202021042khj/llm-boy-advance/commit/d47368af46d067edab24da8635a9b507040b2a9e))
* Windows port — bridge tests green, Job Object, junction/hardlink guard, pwsh AST, LL keyboard hook ([725e0d2](https://github.com/202021042khj/llm-boy-advance/commit/725e0d22e173789c0619de47535c6e1903027fe8))
* 디자인 리뉴얼 적용 — Pocket OS 롬 테마와 차콜 미니멀 베젤 ([cd1fedd](https://github.com/202021042khj/llm-boy-advance/commit/cd1fedd33175a6e8964cb510f4eebcf5b9744950))
* 롬 화면 디자인 정리 — 채팅·설정·모델·화면 키보드를 Pocket OS 시안대로 ([09aac99](https://github.com/202021042khj/llm-boy-advance/commit/09aac991bd2d7b0fd59f95f4b6198bf32a1592ba))


### Bug Fixes

* **app:** keep vite from watching src-tauri (EBUSY on Windows) ([d87fd4f](https://github.com/202021042khj/llm-boy-advance/commit/d87fd4fef293696820d9c14e3b5eed05a97cb946))
* M1 테스트 완료 — 연속 DMA가 앞 전송을 끊던 버그 수정, 골든 19장 추가 ([361f5e7](https://github.com/202021042khj/llm-boy-advance/commit/361f5e75c17b9a161cd25ef156abda8f33f28a20))
* M3 T7 완료 — 자동 세이브스테이트 차단, 호스트 재시작·재연결 복구 ([e6b6f27](https://github.com/202021042khj/llm-boy-advance/commit/e6b6f273b855333abce82e5716bb1f679c0119ac))
* 추론 모델이 본문 없이 끝나던 문제 — 토큰 한도 상향, 빈 답 안내 ([67b8638](https://github.com/202021042khj/llm-boy-advance/commit/67b8638faece5766a7cb585c6e722e66c0561632))
