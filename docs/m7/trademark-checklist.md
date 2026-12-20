# M7 상표 체크리스트 (완료 기준 4)

- 날짜: 2026-12-20, macOS에서 검토
- 기준: 저장소·앱·ROM 화면 어디에도 Nintendo 상표 로고와 기기 외형이 없어야 한다(결정 #8). 배포 ROM 헤더 0x04–0x9F는 미결 #28 기본안(`HEADER_LOGO=zero`)을 따른다.
- 이 문서는 법률 검토가 아니다. 공개 배포 전에 미결 #27의 별도 상표 검토가 여전히 필요하다.

## 1. ROM 헤더 바이트 검사

`node scripts/lib/rom-header-check.mjs`를 실행한다. `scripts/test-all.sh`와 `test-all.ps1`의 "ROM header check (#28)" 단계에서도 돈다.

| 파일 | 0x04–0x9F | 0xB2 | 보수 체크섬 0xBD | 타이틀 / 코드 / 메이커 / 버전 |
|---|---|---|---|---|
| `rom/llm-boy-advance.gba` | 156바이트 전부 0 | 0x96 | 유효 | `LLMBA` / `0LBA` / `00` / 1 |
| `rom/llm-boy-advance-test.gba` | 156바이트 전부 0 | 0x96 | 유효 | `LLMBA` / `0LBA` / `00` / 1 |
| 앱 번들 안의 ROM(`LLM Boy Advance.app/Contents/Resources/llm-boy-advance.gba`) | 전부 0 | 0x96 | 유효 | 위와 같음 |

- 빌드 옵션은 `rom/Makefile`에 있다. `HEADER_LOGO=zero`(기본값)는 gbafix를 실행한 뒤 0x04–0x9F를 0으로 덮어쓴다. `fill`은 실기 플래시용이고, 사용자가 로컬에서 직접 빌드한다. 배포하지 않는다.
- 헤더 슬롯(미결 #27)은 `LBA_TITLE`, `LBA_CODE`, `LBA_MAKER`, `LBA_VERSION` make 변수로 바꿀 수 있다. 이전 ROM은 gbafix 기본값 그대로였다. 로고 비트맵이 채워져 있었고, 타이틀은 파일 이름에서 온 `llm-boy-adva`였다.
- 보수 체크섬은 0xA0–0xBC만 덮으므로 로고를 0으로 만들어도 깨지지 않는다.
- mGBA는 BIOS 로고 검사 없이 부팅한다. 로고를 0으로 만든 ROM으로 골든 테스트, T7, 소크가 모두 돌았다.

## 2. 체크리스트

| # | 항목 | 결과 | 근거 |
|---|---|---|---|
| 1 | ROM 헤더에 Nintendo 로고 비트맵이 없음 | PASS | 위 바이트 검사 |
| 2 | ROM 화면에 Nintendo 로고나 기기 그림이 없음 | PASS | 골든 PNG(`tests/golden/*.png`)를 훑어봤다. 부팅 화면은 자체 워드마크 "LLM BOY / ADVANCE"와 로봇 아이콘, 창 UI다. 기기 실루엣은 없다 |
| 3 | 앱 베젤에 Nintendo 마크나 기기 외형 복제가 없음 | PASS(주의) | `app/src/styles/bezel.css`: 차콜 단색 본체, 둥근 모서리, 인쇄된 마크 없음. 다만 "왼쪽 십자키 / 가운데 화면 / 오른쪽 A·B / 위쪽 L·R"인 가로형 배치는 휴대용 게임기의 일반적인 배치라 실루엣이 연상될 수 있다(아래 위험 2) |
| 4 | 앱 아이콘 | PASS | `app/src-tauri/icons/icon.png`: 32×32 파란 단색 사각형(임시 아이콘) |
| 5 | 저장소 텍스트에 상표명을 제품명처럼 쓴 곳이 없음 | PASS | `git ls-files`에 대해 `nintendo|game ?boy|gameboy|AGB`를 검색했다. 코드에는 "No Nintendo marks"라는 주석 2곳만 있다(`bezel.css`, `rom/Makefile`). 나머지는 설계 문서(`docs/`) 안의 기술 참조다(GBATEK, 하드웨어 이름) |
| 6 | UI 문자열의 "GBA" | 주의 | `assets/ui-strings.json`의 `settings.desc.lcd_gamma`와 `val.gamma.hardware`가 "GBA 실기 / GBA hardware / GBA実機"라고 쓴다. 호환 대상을 설명하는 지명적 사용이고 로고는 아니다. 공개 배포 전 검토 대상으로 남긴다 |
| 7 | 폰트 | PASS | Galmuri(OFL 1.1). README가 영감으로 언급하는 기기 폰트는 마크가 아니다(미결 #27의 점검 항목) |
| 8 | 번들 리소스 | PASS | `.app`의 Resources에는 ROM(로고 0), `ja_dict.bin`, `NOTICE`, 아이콘만 있다 |
| 9 | 라이선스 NOTICE | PASS(조건부) | 아래 3절 |

## 3. NOTICE 완비 여부

저장소 루트의 `NOTICE`에 있는 것(앱 번들에도 `Contents/Resources/NOTICE`로 들어간다):

1. Mozc 사전 데이터, IPAdic 전문, 오키나와 사전 안내
2. Mozc BSD-3
3. Galmuri OFL 1.1 전문
4. mGBA MPL-2.0(포크 URL과 커밋)
5. gba-link-connection MIT
6. Unihan(Unicode License v3)
7. **libtonc MIT(M7 추가)**: ROM이 `-ltonc`로 링크한다. 로컬 devkitPro 설치에는 라이선스 파일이 없다. 그래서 상류 저장소가 밝힌 MIT로 적었다. 상류 LICENSE 원문과 대조하는 일이 남아 있다
8. **devkitARM 런타임(M7 추가)**: crt0와 링커 스크립트, libgcc(GCC Runtime Library Exception), newlib
9. **Rust 크레이트 306개와 npm 1개(M7 추가, 생성물)**: `scripts/gen-notice-deps.mjs`가 `cargo metadata --offline`과 `pnpm licenses list`로 만든다. 크레이트별 이름, 버전, SPDX가 들어 있다. GPL 계열은 없다. MPL-2.0이 5개 있다(cssparser, cssparser-macros, dtoa-short, option-ext, selectors). 소스는 crates.io에 공개되어 있다. CDLA-Permissive-2.0이 1개 있다

남은 것:
- Windows 전용 크레이트는 소스가 로컬에 없어서 목록에서 빠졌다. NOTICE에 "NOT covered: x86_64-pc-windows-msvc"라고 적혀 있다. 처리 방법은 `docs/m7/windows-checklist.md` W7에 있다.
- MIT/Apache 크레이트의 저작권 고지 원문은 크레이트마다 옮겨 적지 않았다. 원문까지 넣으려면 `cargo-about` 같은 도구가 필요하다. 새 도구 설치라서 하지 않았다.

## 4. 위험 (공개 배포 전 검토)

1. **워드마크**: 부팅 화면의 "LLM BOY"(굵은 이탤릭) 위에 "ADVANCE"를 얹은 배치는 이름(미결 #27)과 함께 기존 제품 로고의 구성을 떠올리게 할 수 있다. 워드마크는 교체 가능한 슬롯이다. 공개 배포 전에 서체와 배치를 바꿀지 검토할 것을 권한다.
2. **베젤 배치**: 가로형 휴대 기기 배치 자체는 일반적이다. 하지만 이름과 결합되면 트레이드 드레스 문제가 제기될 수 있다.
3. **"GBA" 문자열**: 위 6번 항목.
