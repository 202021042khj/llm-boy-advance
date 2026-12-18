## 5. 팔레트/폰트/다국어

> 범위: ROM 팔레트와 웹 토큰, Galmuri 폰트 파이프라인(컷, 코드포인트 범위, ROM 크기), 줄바꿈·금칙, `scripts` caps 비트마스크, 표시용 치환, 가나→한자 변환기, ko/en/ja UI 문자열.
> 전제: 링크는 NORMAL_32이고 ROM이 내부 클록 마스터다. IME 메시지도 일반 패킷·크레딧 계층을 지나며 전송 완료 IRQ 대기, 타임아웃, RESYNC 규칙을 그대로 따른다. IME 때문에 두는 타이밍 예외는 없다.

### 5.1 ROM 팔레트 (BG 뱅크 0, OBJ 뱅크 0 미러)

RGB555 u16 = `r | g<<5 | b<<10`. 팔레트 교체는 VBlank ISR에서만 한다.

| idx | 역할 | Graphite(기본) rgb5 → hex → u16 | Paper(비백라이트/주간) rgb5 → hex → u16 |
|---|---|---|---|
| 0 | paper / backdrop | 4,3,3 #211818 0x0C64 | 28,27,24 #E7DEC6 0x637C |
| 1 | paper-2 (상태 바, 시트, 카드, 키캡) | 6,5,5 #312929 0x14A6 | 25,24,21 #CEC6AD 0x5719 |
| 2 | paper-3 (선택, 눌린 키) | 9,8,7 #4A4239 0x1D09 | 22,20,17 #B5A58C 0x4696 |
| 3 | rule | 12,10,9 #635248 0x254C | 18,16,14 #948473 0x3A12 |
| 4 | ink-dim (메타, 힌트, 완료) | 19,17,15 #9C8C7B 0x3E33 | 12,10,9 #635248 0x254C |
| 5 | ink (본문, 모델) | 27,26,23 #DED6BD 0x5F5B | 5,4,4 #292121 0x1085 |
| 6 | ink-hi (사용자, 제목, 포커스, IME preedit) | 30,29,27 #F7EFDE 0x6FBE | 2,2,2 #101010 0x0842 |
| 7 | accent 앰버 | 31,22,6 #FFB531 0x1ADF | 20,10,0 #A55200 0x0154 |
| 8 | accent-dim (진행선) | 20,13,3 #A56B18 0x0DB4 | 24,15,4 #C67B21 0x11F8 |
| 9 | add | 13,24,12 #6BC663 0x330D | 4,14,4 #217321 0x11C4 |
| 10 | add-bg | 5,9,5 #294A29 0x1525 | 22,27,20 #B5DEA5 0x5376 |
| 11 | del (오류, 거부) | 29,10,9 #EF524A 0x255D | 22,4,3 #B52118 0x0C96 |
| 12 | del-bg | 9,4,4 #4A2121 0x1089 | 29,21,20 #EFADA5 0x52BD |
| 13 | stderr | 25,16,14 #CE8473 0x3A19 | 18,6,5 #943129 0x14D2 |
| 14 | code-dim (문맥 행) | 16,14,13 #847363 0x35D0 | 13,12,10 #6B6352 0x298D |
| 15 | 예약 (테마별) | — | — |

- **Phosphor**(선택): paper #0B0F0C, paper-2 #16201A, rule #2E4A38, ink-dim #6E8F78, ink #D8F0DC, accent #7CFC8A, add #3FBF5A, del #FF4D4D.
- **High contrast**: 배경 흑, 텍스트 백, accent (31,31,0), del (31,8,8).
- Phosphor·High contrast에서 적지 않은 슬롯(paper-3, ink-hi, accent-dim, add-bg, del-bg, stderr, code-dim)은 빌드 도구가 인접 역할 사이를 보간해 채운다. 모든 테마는 16엔트리 전체를 정의해야 하며, 빈 슬롯이 있으면 빌드 실패다.
- 테마 전환은 새 16색을 WRAM에 준비해 두었다가 VBlank ISR에서 BG 뱅크 0과 OBJ 뱅크 0에 32B씩 복사한다(총 64B). OBJ 뱅크 0의 idx 0은 하드웨어상 투명이므로 OBJ에서는 색으로 쓰지 않는다.
- **LCD gamma = GBA hardware**: 현재 테마에 `c' = 31·(c/31)^0.6` 리프트를 적용한 복사본. 빌드 도구가 테마마다 생성해 ROM에 넣는다(런타임 계산 없음).
- 대비(Graphite): ink/paper 약 12:1, ink-dim/paper 약 5.6:1, 앰버/paper 약 9:1, del/paper 약 4.8:1(항상 `!`/`−` 글리프 동반).
- `[L]`/`[C]`는 글자로 구분하고 색은 같은 ink-dim을 쓴다(포커스 시 앰버). 의미를 색에만 의존하지 않는다.

### 5.2 웹 토큰 (베젤 및 설정 모달, 같은 역할 이름)

`--color-paper oklch(17% .008 50)` · `--color-paper-2 oklch(21% .009 50)` · `--color-paper-3 oklch(29% .014 60)` · `--color-rule oklch(36% .014 55)` · `--color-ink-dim oklch(64% .022 70)` · `--color-ink oklch(88% .025 85)` · `--color-ink-hi oklch(95% .02 85)` · `--color-accent oklch(81% .15 75)` · `--color-accent-dim oklch(56% .11 65)` · `--color-add oklch(75% .15 145)` · `--color-del oklch(64% .19 27)` · `--color-shell oklch(26% .01 60)` · `--color-shell-edge oklch(33% .012 60)` · Day shell `oklch(86% .015 80)` · LED: off `#33405A`, data `#3CE0B4`, approval `#FFB531`, error `#EF524A`.

베젤은 오리지널 디자인이다. Nintendo 상표·로고·기기 외형을 쓰지 않는다.

### 5.3 폰트 출처와 라이선스

- **Galmuri v2.40.4** (github.com/quiple/galmuri), **SIL OFL 1.1**, © 2019–2025 Lee Minseo. 레포의 `fonts/galmuri/`에 Galmuri7 / 9 / 11 / Mono7 / Mono9 BDF가 있다.
- OFL 의무: ROM 임베딩과 재배포 가능, 폰트 단독 판매 불가. `OFL.md`와 저작권 줄을 레포, 앱 NOTICE, ROM About 화면(`about.font`)에 넣는다. 글리프를 수정하면 결과물도 OFL로 배포하고 예약 폰트명(RFN) "Galmuri"를 쓰지 않는다(수정 시 파생 이름 사용).

#### 5.3.1 실측 커버리지 (M0, `fonts/galmuri/*.bdf` 파싱)

| 블록 | Galmuri7 / 9 / 11 / Mono7 / Mono9 (모든 컷 공통) |
|---|---|
| ASCII U+0020–007E | 95 |
| 한글 음절 U+AC00–D7A3 | **11,172 (전체)** |
| 히라가나 U+3040–309F | 92 |
| 가타카나 U+30A0–30FF | 95 |
| CJK 통합 한자 U+4E00–9FFF | 약 6,360–6,477 (컷마다 다름. JIS X 0208 6,355자 + 컷별 여분) |
| 반각·전각 형식 U+FF00–FFEF | 169 |

- README 각주의 "Galmuri7 한글은 Adobe-KR 4,358자"는 실측으로 **틀렸다**(오래된 각주). 7 / 9 / 11 모두 11,172자다.
- Mono7/9도 한글·가나·한자를 갖고 있다. 그래도 v1은 ROM 절약을 위해 Mono에서 ASCII·박스만 쓴다(5.4).
- Galmuri11 Bold(가나·한자 없음), Galmuri11 Condensed(한자 없음), Galmuri14(15px, 너무 큼)는 쓰지 않는다. 볼드는 1px 이중 타격(+1 어드밴스)으로 처리한다.
- `fontconv`는 빌드 때 아래 5.5 범위별 **최소 개수를 assert**한다. 하나라도 모자라면 빌드 실패다(폰트 버전을 올릴 때의 회귀 방지).

### 5.4 사용 컷과 메트릭

| 역할 | 컷 | 줄 피치 | BODY 행 | 열 (222px) | 가나 | 한자 | 한글 | 용도 |
|---|---|---|---|---|---|---|---|---|
| **Normal (기본)** | Galmuri9 | 12px | 10 | 한 22 / 라틴 ≈37 | ✓ | JIS 6,355+ | 11,172 | 본문, OSK 키캡 라벨, 후보 시트, 메뉴 |
| Compact | Galmuri7 | 10px | 12 | 한 27 / 라틴 ≈44 | ✓ | JIS 6,355+ | 11,172 | 본문 Compact, 그리고 모든 밀도의 STATUS·HINT·칩(Micro) |
| Large | Galmuri11 | 14px | 8 | 한 18 / 라틴 ≈32 | ✓ | JIS 6,355+ | 11,172 | 본문 Large |
| **Code mono** | GalmuriMono7(OUT·diff) / Mono9 선택 | 10px | 13(diff) / 11(OUT) | 35–42열 | 폴백 | 폴백 | 폴백 | Mono 컷에서는 ASCII·박스만 넣는다. CJK(EAW W/F)는 **같은 높이의 비례 컷**(Mono7↔Galmuri7, Mono9↔Galmuri9) 글리프를 2셀(2×CW) 가운데에 배치한다 |

- 어드밴스: Galmuri9 한글 10px, 라틴 주로 6px. Galmuri7 한글 8px, 라틴 2–7(주로 5). Galmuri11 한글 ≈12px, 라틴 ≈7. 가나·한자는 각 컷의 한글 어드밴스와 같다. Mono CW(5 또는 6)는 `fontconv`가 측정한다.
- 워드마크는 본문 컷을 2배 최근접 확대한다(별도 디스플레이 폰트 없음). 이탤릭은 없다. 강조는 ink-hi, 앰버, 1px 밑줄.
- 옵션 플래그 `fontconv --mono-cjk=native`는 Mono 컷의 자체 CJK 글리프를 넣는다(ROM +110–140KB). v1 기본은 꺼짐.

### 5.5 코드포인트 범위 (컷마다 공통 타깃 세트)

| # | 범위 | 내용 | 글리프 수(목표, assert 최소) | 조회 방식 |
|---|---|---|---|---|
| R1 | U+0020–007E | ASCII | 95 | 직접 인덱스 |
| R2 | U+00A0–00FF | Latin-1 보충 | 96 | 범위 엔트리 |
| R3 | U+2010–205E 부분집합 | 일반 문장부호(‐ – — ‘ ’ “ ” † ‡ • … ‰ ′ ″ ※ ‼) | ≈40 | 범위 엔트리 |
| R4 | U+2190–21FF, 2200–22FF, 2500–257F, 2580–259F, 25A0–25FF, 2600–26FF 부분집합 | 화살표, 수학 기호(JIS 행 2), 박스 그리기 128, 블록, 도형(◐◓◑◒ ▼ ▸ ■ □ ○ ●), 기타 | ≈250 | 범위 엔트리 |
| R5 | U+0391–03C9, U+0401–0451 (JIS 부분) | 그리스 48 + 키릴 66 (JIS X 0208 행 6–7) | 114 | 범위 엔트리 |
| R6 | U+3000–303F (JIS 부분) | 　 、 。 〃 々 〆 〇 〈〉《》「」『』【】〒 〓 〔〕 〜 | ≈40 | 범위 엔트리 |
| R7 | U+3041–3096, U+3099–309F 중 폰트에 있는 것 | 히라가나 + ゛゜ゝゞ (실측 블록 92) | ≥87 | 범위 엔트리 |
| R8 | U+30A0–30FF 중 폰트에 있는 것 | 가타카나 + ・ーヽヾ (실측 블록 95) | ≥90 | 범위 엔트리 |
| R9 | U+3131–3163 | 한글 호환 자모(현대 51자, 옛한글 제외) | 51 | 범위 엔트리 |
| R10 | U+AC00–D7A3 | 한글 음절 | 11,172 | 직접 인덱스 |
| R11 | U+4E00–9FFF 중 **JIS X 0208 6,355자 + 세 본문 컷 모두에 있는 여분** | 한자 제1수준 2,965 + 제2수준 3,390 (+여분 수십 자) | ≥6,355 | **비트맵 + 랭크** |
| R12 | U+FF01–FF5E, U+FFE0–FFE6 | 전각 ASCII와 전각 기호 | 101 (실측 블록 169에 포함) | 범위 엔트리 |
| — | U+FF61–FF9F | 반각 가타카나 | 0 | 폰트에는 있지만 **ROM에 넣지 않는다.** Rust가 NFKC로 전각으로 바꾸고 탁점을 합성한다 |
| — | U+F900–FAFF | CJK 호환 한자 | 0 | NFC가 통합 한자로 바꾸므로 와이어에서 도달할 수 없다 |
| | | **컷당 합계** | **≈18,500** | |

- **R11 조회(O(1))**: U+4E00–9FFF 구간 20,992비트 존재 비트맵(2,624B) + 32비트 블록마다 누적 랭크 u16 656개(1,312B). `gid = base_kanji + rank[cp_off>>5] + popcount(bitmap[cp_off>>5] & ((1u<<(cp_off&31))-1))`. 블리터와 같은 `IWRAM_CODE` ARM으로 짠다. R11 집합을 세 본문 컷의 **교집합**으로 정의하므로 테이블 하나(≈3.9KB)를 공유한다.
- 나머지 조회: UTF-8 직접 디코드 → ASCII·한글 음절은 직접 인덱스 → 그 외는 정렬된 범위 테이블 이진 탐색(엔트리 `{u32 first, u16 count, u16 gid_base}`). 미지 글리프는 5×7 두부 박스로 그린다(정상 경로에서는 Rust가 미리 치환하므로 그려지지 않는다).
- **금칙 속성 테이블**: gid마다 2비트(`no_start`, `no_end`), ≈18.5k × 2b ≈ 4.6KB, 컷끼리 공유(5.9).
- `fontconv` 출력: `font_<cut>.c`(1bpp 시트, 폭 테이블 1B/gid, 범위 테이블), 공유 `font_tables.c`(한자 비트맵·랭크, 금칙), `font_metrics.json`(gid별 advance, 커버리지 셋, 범위별 실측 개수, `scripts` 비트마스크). 이 묶음의 해시가 `font_hash`이고 Rust 크레이트가 같은 JSON을 `include_bytes!`로 포함한다.

### 5.6 ROM 크기 (1bpp)

방식 A는 고정 셀이다. 방식 B는 CJK 범위(R7–R11, 약 17.7k자)만 고정 정사각 비트 패킹하고, 나머지(약 0.8k자)는 bbox 크롭 + 메트릭 4B다.

| 컷 | A: 셀 | A: 크기 | B: CJK 셀 | B: 크기 | 폭 테이블(1B/gid) |
|---|---|---|---|---|---|
| Galmuri9 | 16×12 = 24B | 18,500 × 24 ≈ **434KB** | 10×10 = 100b → 13B | 17.7k × 13 + 0.8k × 16 ≈ **243KB** | 18KB |
| Galmuri7 | 8×10 = 10B | 18,500 × 10 ≈ **181KB** | 8×8 = 8B | 17.7k × 8 + 0.8k × 12 ≈ **148KB** | 18KB |
| Galmuri11 | 16×13 = 26B | 18,500 × 26 ≈ **481KB** | 12×12 = 144b → 18B | 17.7k × 18 + 0.8k × 26 ≈ **340KB** | 18KB |
| Mono7/9 (ASCII·박스만) | — | ≈ 2 × 400 × 12B ≈ **10KB** | — | 10KB | 1KB |
| 공유 테이블(범위, 한자 비트맵·랭크, 금칙) | | ≈ **10KB** | | 10KB | |
| **합계** | | **≈1.12MB** (+폭 55KB) | | **≈0.81MB** (+55KB) | |

- 셀 높이는 BDF 실측(ASCII·한글·가나·한자 대상)의 세로 범위다: Galmuri7 8행(상단 7, 하단 −1), Galmuri9 11행(10, −1), Galmuri11 13행(11, −2). 최대 폭은 7 / 9 / 11px이라 16px 행 1개(u16)에 들어간다. 셀이 실측 범위보다 작으면 하강부(g, j, p, y)가 잘리므로 `fontconv`가 셀 높이 ≥ 실측 범위를 assert한다. 초안의 Galmuri11 16×11은 하강부 2행을 잘라 13행으로 고쳤다.
- **결정: v1은 방식 A.** 블리터가 단순하고 기존 1bpp→4bpp LUT(256엔트리 u32, 서브타일 시프트 후 OR)를 그대로 쓴다. 32MB 대비 3.5%다. 방식 B는 `fontconv --pack=tight`로 남긴다.
- 서브셋 플래그: `--hangul=full|ks2350|none`, `--kanji=jis0208|jis1|none`, `--kana=on|off`. 작은 플래시 카트와 GB Lite 공유 자산용이다. 플래그에 따라 `scripts` 비트(5.8)가 자동으로 바뀐다.
- **실기 타이밍**: 폰트는 카트 ROM에서 직접 읽는다. `REG_WAITCNT`는 WS0 3/1 + 프리페치(홈브루 표준). 프레임당 글리프 20개 × 26B는 ROM 대역폭 측면에서 무시할 수준이고 글리프 캐시는 두지 않는다. 남은 글리프는 다음 프레임으로 넘겨 SIO IRQ와 입력 폴링이 굶지 않게 한다.
- **VRAM 반영은 VBlank에서만 한다**: 블리터는 VRAM이 아니라 WRAM의 4bpp 섀도 타일(더러운 타일 목록)에 그린다. VBlank ISR이 더러운 타일만 DMA3로 BG 문자 블록에 복사한다. VBlank 1회당 복사 상한은 VBlank 길이(68라인 × 1232 ≈ 83.8k 사이클)의 절반 이하인 **타일 256개(8KB)**로 두고, 넘으면 다음 VBlank로 미룬다. DMA 중에는 CPU가 멈춰 SIO IRQ가 늦게 처리될 수 있지만 ROM이 클록 마스터라 다음 워드는 ISR이 시작할 때까지 전송되지 않으므로 데이터는 잃지 않는다. 대신 DMA 한 번은 타일 64개(2KB) 단위로 쪼개 IRQ 지연 상한을 둔다. 전체 화면 텍스트 캔버스는 240×160 / 64 = 600타일 × 32B = 18.75KB로 BG VRAM 64KB 안에 들어간다(배치는 UI 절).

### 5.7 NFC 규칙

- 와이어의 모든 텍스트는 **NFC**다. 송신 측(Rust와 ROM 모두)이 보장하고 수신 측은 NFC 여부를 검증하지 않는다.
- 다만 **UTF-8 유효성은 양쪽 모두 검사한다.** ROM 디코더는 잘못된 바이트, overlong, 서로게이트(U+D800–DFFF), U+10FFFF 초과, 페이로드 끝에서 잘린 시퀀스를 각각 두부 박스 1개로 처리하고 페이로드 길이 밖을 읽지 않는다. Rust는 ROM에서 받은 잘못된 UTF-8 텍스트를 버리고 `ERROR`로 응답하며 모델·도구로 넘기지 않는다.
- 결합 탁점 U+3099/309A는 NFC 합성으로 が 같은 완성형이 된다. 단독 ゛゜(U+309B/309C)는 별개 글자다. ROM의 `゛`·`゜`·`小` 키는 완성형 코드포인트를 직접 만든다(빌드 때 생성하는 ROM 테이블 약 256B).
- 첫가끝 한글은 NFC로 음절이 된다. 호환 자모는 합성되지 않고 그대로 둔다(단독 자모 커밋 규칙과 일치).
- NFC는 CJK 호환 한자(U+F900–FAFF)를 통합 한자로 바꾼다. 그래서 KS 호환 268자를 ROM에 넣지 않는다.
- NFKC는 와이어에 쓰지 않는다(사용자 원문을 바꾸므로). 5.8.2의 표시본에서 **글자 단위로만** 쓴다.

### 5.8 스크립트 caps와 치환

#### 5.8.1 `scripts: u32` 비트마스크 (HELLO와 PING/CAPS에 포함)

| 비트 | 이름 | 의미 |
|---|---|---|
| 0 | `LATIN_BASIC` | R1 |
| 1 | `LATIN1` | R2 |
| 2 | `PUNCT_GEN` | R3 |
| 3 | `SYMBOLS` | R4 |
| 4 | `GREEK_CYRILLIC` | R5 |
| 5 | `HANGUL_JAMO` | R9 |
| 6 | `HANGUL_KS2350` | KS X 1001 2,350 음절 |
| 7 | `HANGUL_FULL` | 11,172음절(6을 포함) |
| 8 | `CJK_PUNCT` | R6 |
| 9 | `HIRAGANA` | R7 |
| 10 | `KATAKANA` | R8 |
| 11 | `KANJI_JIS1` | JIS 제1수준 2,965 |
| 12 | `KANJI_JIS2` | JIS 제2수준 3,390 |
| 13 | `FULLWIDTH_ASCII` | U+FF01–FF5E |
| 14 | `FULLWIDTH_SYM` | U+FFE0–FFE6 |
| 15 | — | 예약(반각 가타카나는 항상 0, Rust가 매핑) |
| 16 | `IN_HANGUL` | 한 OSK 레이어 있음 |
| 17 | `IN_KANA` | かな OSK 레이어 있음 |
| 18 | `IN_KANJI_CONV` | ROM이 `KANJI_QUERY` 후보 시트를 지원 |
| 19–31 | 예약 | 0으로 보내고 수신 측은 무시 |

- GBA v1 기본값: **`0x0007_7FFF`**(비트 0–14 + 16–18). 초안의 `0x0007_3FFF`는 전각 기호(비트 14)를 미확인으로 뺀 값이었는데, 실측(반각·전각 블록 169자)으로 비트 13·14가 모두 서므로 바꾼다. 최종값은 `fontconv`가 실측으로 계산해 `font_metrics.json`과 ROM 상수에 같이 쓴다. 손으로 적지 않는다.
- GB Lite(나중): `0x0000_0001`(+선택적으로 `HANGUL_KS2350`), caps `text_px:160, line_px:8`.
- **우선순위**: `font_hash`가 Rust의 `font_metrics.json`과 일치하면 **gid 단위 정확 커버리지**를 쓴다. 불일치하면 비트마스크를 쓰고, 비트가 서 있으면 그 범위 전체가 있다고 본다. 기존 `hangul:"full11172"|"ks2350"|"none"` 필드는 호환용으로 남기고 비트 6·7에서 파생한다.
- CAPS 페이로드: `{proto, rom_ver, font_id, font_hash, scripts, text_px:222, line_px:12, rows:10, code_cell_px, code_line_px:10, code_cols, code_rows:13, hangul, theme, motion, keyboard:"osk"|"pc", ui_lang:"ko"|"en"|"ja"}`. 예시 값은 Normal(Galmuri9) 기준이고, `line_px`·`rows`는 글자 크기에 따라 Compact 10/12, Large 14/8로 바뀌며 바뀔 때마다 ROM이 CAPS를 다시 보낸다. 해시 불일치 시 Rust는 가장 큰 컷 기준 고정 셀(라틴 8px / CJK 12px)로 보수적으로 줄바꿈하고 ROM이 재줄바꿈한다(초안의 라틴 6px는 Galmuri11 라틴 ≈7px보다 작아 보수적이지 않았다).
- CAPS_ACK(PONG) 추가 필드: `ime_ja:"full"|"kana_only"|"off"`, `ui_lang_hint`(데스크톱 OS 로캘에서 ko/en/ja로 매핑, 그 외는 en).

#### 5.8.2 표시용 치환 (Rust, **표시본에만** 적용)

원문은 Rust가 모델 컨텍스트와 기록용으로 그대로 보관하고, ROM에는 치환된 표시본만 보낸다. 글자마다 아래 순서로 처리한다.

1. NFC 정규화.
2. 제거: ZWSP/ZWJ/ZWNJ/BOM(U+200B–200D, FEFF), 이체자 선택자(U+FE00–FE0F, U+E0100–E01EF). 탭은 공백 2칸(코드 블록은 코드 규칙).
3. 커버리지에 있으면 그대로.
4. **글자 단위 NFKC 폴백**: NFKC 분해 결과가 모두 커버되면 그것으로. 예: 반각 ｶﾞ → ガ(합성), ① → 1, ㈱ → (株), Ⅱ → II, ﬁ → fi.
5. **한자 이체자 표**: 상용한자 중 JIS X 0208 밖의 4자 𠮟→叱, 塡→填, 剝→剥, 頰→頬 + Unihan `kSemanticVariant`/`kZVariant`에서 추린 표(髙→高, 﨑→崎 등). Unicode License라 동봉 가능.
6. 그래도 없는 한자: `ui_lang=ko`이고 Unihan `kHangul` 독음이 있으면 한글 독음, 아니면 **`〓`**(U+3013).
7. 이모지: `:short:` 또는 `?`.
8. 옛한글·첫가끝이 NFC로 음절이 되지 않으면: 호환 자모로 분해 가능하면 분해, 아니면 `〓`.
9. 나머지(간체 전용자, 데바나가리 등): `〓`. 한 줄에서 3자 넘게 치환되면 줄 끝에 ink-dim `≈`를 붙여 손실을 표시한다.

- **제어·서식 문자**: C0(U+0000–001F, `\n` 제외), DEL, C1(U+0080–009F)은 `␛`(ESC) 또는 ink-dim `\xNN` 표기로 바꾸고 원시 값을 ROM에 보내지 않는다. 양방향 서식 문자(U+200E–200F, U+202A–202E, U+2066–2069)는 ROM이 양방향 렌더링을 하지 않으므로 일반 화면에서는 제거한다.
- **승인 화면 예외(보안)**: `APPROVAL_REQ`의 명령, 경로, URL, diff 헤더에는 2단계 제거와 4–9단계 치환을 **적용하지 않는다.** 대신 ASCII 출력 가능 문자 밖의 모든 글자를 `\u{XXXX}` 이스케이프로 보이고(한글·가나·한자 경로는 그대로 표시하되 해당 글자에 밑줄), 이스케이프가 하나라도 있으면 승인 헤더에 del 색 `!` 경고를 붙인다. 숨김 문자, 동형 문자(키릴 `а` 대 라틴 `a`), 양방향 문자로 실제와 다른 명령·경로를 보여 주는 승인 우회를 막기 위해서다. 표시본이 잘리면 `…`와 전체 길이를 표시하고 ↑↓로 나머지를 볼 수 있어야 하며(R은 길게 누르기 '항상'에 쓰이므로 스크롤에 쓰지 않는다), 다 보지 않아도 승인은 가능하지만 HIGH 위험은 끝까지 스크롤한 뒤에만 A 길게 누르기가 활성화된다.
- 데스크톱 패스스루(`keyboard:"pc"`, OS IME): Rust가 입력 버퍼의 진실 원본이다. ROM에는 치환된 `INPUT_COMPOSE`/`INPUT_COMMIT` 표시본만 보낸다. pc 모드의 `SEND`는 텍스트를 싣지 않고 Rust가 자기 원문 버퍼를 보낸다(표시본이 원문을 오염시키지 않게).
- CI 픽스처: 치환 결과와 ROM 두부 박스 경로 둘 다 검증한다.

### 5.9 줄바꿈과 금칙(kinsoku)

- 엔진: Rust는 `unicode-linebreak`(UAX #14, Apache-2.0) + 맞춤 규칙. ROM은 같은 규칙을 gid별 2비트(`no_start`, `no_end`)와 스크립트 클래스로 구현한다(입력줄 다행 성장, `font_hash` 불일치 시 재줄바꿈에 사용). 두 구현은 **줄바꿈 동등성 CI**로 묶는다.
- **한국어**: CSS `word-break: keep-all`처럼 어절(공백) 단위. 어절이 줄보다 길면 음절 사이에서 끊는다.
- **라틴**: 단어 경계. 경로/URL은 `/ . - _ ? &` 뒤에서 끊는다.
- **일본어**: 공백이 없으므로 가나·한자 사이 어디서나 끊을 수 있다. 단 CSS `line-break: strict` 수준 금칙을 지킨다.
  - **행두 금칙(`no_start`)**: `、 。 ， ． ・ ： ； ？ ！ ゛ ゜ ー ヽ ヾ ゝ ゞ 々 〻 ぁぃぅぇぉっゃゅょゎ ァィゥェォッャュョヮヵヶ ） 」 』 】 〕 〉 》 ］ ｝ ” ’ 〜 … ‥` 그리고 ASCII `) ] } , . ! ? : ; %`.
  - **행말 금칙(`no_end`)**: `（ 「 『 【 〔 〈 《 ［ ｛ “ ‘` 그리고 ASCII `( [ {`.
  - **분리 금지**: `……`, `‥‥`, 연속 숫자, 일본어 문장 안의 라틴 단어 런.
  - **밀어내기(追い出し)만 쓴다.** 직전 글자를 다음 줄로 보내며 최대 2회 반복한다. **매달기(ぶら下げ)는 쓰지 않는다.** 오른쪽 여백(x232–235)이 4px라 10px `、`를 매달 수 없다. 금칙 런이 한 줄보다 길면 강제로 끊는다.
- 스크립트 경계(한↔일, CJK↔라틴)에서는 끊을 수 있다. 경계의 문장부호에는 금칙이 우선한다.
- 코드는 리플로하지 않는다(diff는 팬, OUT은 `↳` 하드랩). 코드 블록 안의 CJK는 2셀(EAW W/F).
- CI 픽스처 추가분: 일본어 순수 문장, 한·일·영 혼합 문장, 금칙 경계(`」。` 연속, 줄머리 `っ`), 긴 가타카나 런, 치환 결과(`〓`, `≈`).

### 5.10 가나→한자 변환

ROM은 かな OSK 레이어의 preedit(히라가나 읽기, 최대 32자)를 보내고, Rust가 후보를 돌려주며, 후보 시트는 GBA 화면에 그린다(OSK·후보 시트 화면 배치는 OSK 절). 데스크톱 패스스루에서는 OS IME가 변환하므로 이 경로를 쓰지 않는다.

#### 5.10.1 메시지 (IME 블록)

타입 번호의 정본은 프로토콜 스펙 §8 표다(`KANJI_QUERY` = 0x34 등). 초안의 0x60–0x63은 폐기했으며 이 절은 이름과 페이로드만 정의한다.

| 타입 | 이름 | 방향 | 페이로드 |
|---|---|---|---|
| §8 (0x34) | `KANJI_QUERY` | ROM→Rust | `u8 qid, u8 flags(b0 prefer_katakana, b1 resegment, b2 continue), u8 seg_len(0 = 자동), u8 page, utf8 reading`(NFC 히라가나. 가타카나 모드면 가타카나 그대로 + b0. 최대 32자 / 96B) |
| §8 | `KANJI_CANDIDATES` | Rust→ROM | `u8 qid, u8 page, u8 pages, u8 part, u8 parts, u8 count(≤10), u8 status(0 ok, 1 kana_only, 2 no_result), u8 seg_len_auto` + 후보 `count`개 `[u8 consumed_kana, u8 flags(b0 phrase, b1 learned, b2 hiragana, b3 katakana, b4 llm), u8 byte_len, utf8 surface(≤63B)]`. 최악 8 + 10 × 66 = 668B이므로 §8 최대 페이로드에 맞춰 `part`로 나눈다(`parts` ≤ 4). `count`는 그 part에 든 후보 수다 |
| §8 | `KANJI_COMMIT` | ROM→Rust | `u8 qid, u8 page, u8 index`(학습용, 확정 후보만) |
| §8 | `KANJI_CANCEL` | ROM→Rust | `u8 qid` |

- **part 조립**: ROM은 같은 `(qid, page)`의 part 0..parts−1을 모두 받은 뒤에만 시트를 갱신한다. part가 빠진 채 타임아웃이 되면 그 페이지는 버리고 아래 타임아웃 규칙을 따른다. 링크 계층의 ACK·재전송이 part 누락을 다루므로 IME 계층은 따로 재요청하지 않는다.
- **동시 질의**: 미응답 `KANJI_QUERY`는 최대 1개다. 새 질의가 필요하면 먼저 `KANJI_CANCEL{이전 qid}`를 보내고 qid를 1 올린다(u8 순환). 질의는 `変換`·쪽 넘김·구간 변경 때만 보내며 키 입력마다 보내지 않는다(크레딧 소모 억제).
- **후보 커버리지**: Rust는 표층형의 모든 글자가 ROM 커버리지(5.8.1 우선순위 규칙)에 있는 후보만 보낸다. 확정 텍스트가 표시본과 달라지지 않게 하려는 것이며, 커버리지 밖 한자(예: 𠮟)를 포함한 후보는 5.8.2로 치환하지 않고 **제외**한다(③④ 가나 후보는 항상 남는다).

- **후보 순서(페이지 0)**: ① 전체 읽기의 Viterbi 최적 문(`consumed` = 전체, `phrase`), ② 첫 세그먼트 단어 후보(비용순 + 학습 보너스), 마지막에 ③ 히라가나 그대로, ④ 가타카나. ③④는 항상 포함한다.
- **stale**: ROM은 마지막 qid만 받는다. qid가 다르면 버린다.
- **타임아웃(실기 기준)**: 90f(1.5초) 안에 응답이 없으면 ROM이 로컬 후보 [ひらがな, カタカナ]를 보여 주고 헤더에 `…`를 표시한다. 늦은 응답은 시트가 열려 있고 사용자가 포커스를 옮기지 않았을 때만 목록을 교체한다.
- 처리량: 프레임당 최대 64워드(원시 256B, 헤더·CRC·ACK를 빼면 실효는 이보다 작다. 정확한 값은 프로토콜 절)라 최악 668B 한 페이지는 약 3–4f에 도착하고 90f 타임아웃 안에 충분히 들어간다. 크레딧 윈도, ACK, RESYNC는 링크 계층 규칙 그대로다. 수용 기준: mGBA에서 SIO 실제 타이밍 훅으로 `KANJI_QUERY`→시트 표시가 15f 이내(링크 오류 주입 없음, 사전 로드 완료 상태)(통합 테스트에서 프레임 카운터로 측정).

#### 5.10.2 변환기 선택과 라이선스

| 후보 | 라이선스 | 판정 |
|---|---|---|
| **Mozc `src/data/dictionary_oss`** (`dictionary0*.txt`, `connection_single_column.txt`, `id.def`) | 엔진 코드 BSD-3. 사전 데이터는 IPAdic(mecab-ipadic-2.7.0) 유래 → **IPAdic 라이선스**(사용·복제·배포 허용, 저작권 고지와 무보증 조항 동봉 의무) + 오키나와 사전(퍼블릭 도메인) + Google 추가분 | **채택.** IME 전용 데이터(히라가나 읽기, 좌우 문맥 id, 비용, 표층형, 연접 행렬)라 바로 쓸 수 있고 폐쇄 배포가 가능하다. Google 추가분의 라이선스는 README에 명시가 없으므로 레포 LICENSE로 재확인한다(미결) |
| lindera / vibrato + IPAdic | 코드 MIT/Apache-2.0, 데이터 IPA 라이선스 | **백업안.** 방향이 한자→읽기라 역인덱스를 직접 만들어야 한다. Mozc 데이터 크기·품질이 기준 미달이면 전환 |
| SKK-JISYO.L 등 | GPL-2.0+ | **동봉 기각**(배포물 전체 GPL 위험). 사용자가 가진 SKK 사전을 런타임에 가져오는 **사용자 사전 슬롯**은 허용(배포물에 포함되지 않음) |
| jawiki 계열 SKK | 불명확(CC BY-SA 계열 추정) | 기각 |
| UniDic | BSD-3 / LGPL / GPL 선택 | 기각(분석용, 대용량, 방향) |
| akaza | 코드 MIT, 데이터 라이선스 미확인 | 보류 |
| libkkc / anthy | GPL-3 / LGPL(+사전 GPL) | 기각 |
| Mozc 엔진 자체(C++) | BSD-3 | 기각(bazel 빌드 + 서버 프로세스, 과함) |
| LLM 변환 | 제공자 약관 | **기본 변환기로 쓰지 않는다**(지연, 비결정성, 오프라인 불가, 입력 중 텍스트 외부 유출). 데스크톱 설정 `LLM 후보 보강`(기본 꺼짐)은 활성 모델이 루프백 주소(127.0.0.1/::1/localhost)의 로컬 엔드포인트일 때만 켤 수 있다. 클라우드 제공자에는 입력 중 텍스트를 보내지 않는다(권장이 아니라 강제). 켜면 긴 읽기에 한해 후보를 최대 2개 덧붙이고 flags b4로 표시 |

#### 5.10.3 구현 (`bridge/ime_ja`)

- 빌드 단계(`tools/` 또는 `build.rs`): `dictionary0*.txt`(읽기, lid, rid, cost, 표층)를 `fst::Map`(MIT/Unlicense)으로 만든다(읽기 → 엔트리 오프셋). 연접 행렬은 i16 그대로 두거나 버킷 양자화한다. 산출물 `ja_dict.bin`을 앱 번들에 넣는다. **크기 목표: 설치 기준 25MB 이하.** 넘으면 비용 임계치로 엔트리를 줄이고 행렬을 양자화한다(실측해서 확정).
- 런타임: 읽기(≤32자)로 래티스를 만들고(위치마다 fst 접두 탐색) Viterbi로 전체 최적 경로를 구한다. 첫 세그먼트 후보는 `reading[0..seg_len]`과 정확히 일치하는 엔트리를 비용순 정렬. 데스크톱 지연 목표 < 20ms.
- 학습: `KANJI_COMMIT`을 앱 데이터의 `ja_user_dict.tsv`(읽기, 표층, 횟수)에 누적해 순위 보너스로 쓴다. 로컬에만 두고 데스크톱 설정에서 지울 수 있다. 사용자 사전(SKK 형식 포함) 가져오기 지원.
- NOTICE와 About에 IPAdic 저작권·라이선스 전문, 오키나와 사전 고지, Mozc BSD-3 고지를 넣는다.

#### 5.10.4 오프라인 동작

| 상황 | 동작 |
|---|---|
| 링크·브리지 정상 | 전체 변환. 사전이 앱에 들어 있어 **인터넷 없이도** 동작 |
| 브리지 정상, `ime_ja` 로드 실패 | Rust가 `KANJI_CANDIDATES{status:kana_only}`로 히라가나·가타카나만 보낸다. CAPS_ACK `ime_ja:"kana_only"`면 ROM이 `変換` 키에 dim 점 표시 |
| 링크 끊김(Offline 화면) | ROM은 질의를 보내지 않는다. `変換`은 ROM 로컬 후보 [ひらがな, カタカナ] 시트를 열고 헤더에 `ime.kana_only` 표시. 대기열 메시지는 가나 그대로 보내며 나중에 재변환하지 않는다 |
| 응답 타임아웃 | 5.10.1과 같음 |

### 5.11 UI 언어와 문자열 (ko / en / ja)

- 설정: Settings-lite `Language: 한국어 / English / 日本語`. 최초 부팅은 링크가 맺어지기 전까지 en으로 표시하고, 첫 CAPS_ACK `ui_lang_hint`를 받으면 그 언어로 바꾼 뒤 SRAM에 저장한다(이후 부팅은 SRAM 값). SRAM은 8비트 단위로만 접근한다(실기 버스 폭). `ui_lang`은 CAPS로 Rust에 전달한다. Rust가 만드는 시스템 줄(`warming up`, 오류 문구 등)은 Rust가 같은 언어로 지역화한다. 모델 시스템 프롬프트에는 "사용자 UI 언어: xx" 힌트만 넣고 답변 언어를 강제하지 않는다.
- 파이프라인: `ui-strings.json` → `tools/strgen` → `strings_{ko,en,ja}.c`(UTF-8 테이블, id 인덱스, 언어 전환은 포인터 테이블 교체). **빌드 검사**: ① 모든 문자열 글리프가 해당 컷 커버리지에 있음, ② 픽셀 폭 제한 — HINT 240px / Galmuri7, 상태 칩 48px / Galmuri7, 메뉴 행 220px / Galmuri9. 하나라도 넘으면 빌드 실패.
- 버튼명(`A B L R START SELECT ST SEL`)과 기호(`⌫ ␣ ⇧`)는 번역하지 않는다. OSK 레이어 칩(`EN · 한 · かな · 123`)은 모든 언어에서 같다.

| id | ko | en | ja |
|---|---|---|---|
| `boot.tagline` | 링크 포트로 잇는 채팅·코딩 에이전트 | chat + coding agent over the link port | 通信ポートでつなぐチャット・エージェント |
| `boot.row.link` | 링크 | link | リンク |
| `boot.row.bridge` | 브리지 | bridge | ブリッジ |
| `boot.row.local` | 로컬 | local | ローカル |
| `boot.row.cloud` | 클라우드 | cloud | クラウド |
| `boot.row.workspace` | 작업폴더 | workspace | 作業フォルダ |
| `boot.update_app` | 앱을 업데이트하세요 | update app | アプリを更新してください |
| `hint.boot` | START 시작  SELECT 설정 | START go  SELECT setup | START 開始  SELECT 設定 |
| `models.title` | 모델 | MODELS | モデル |
| `models.empty` | 모델이 없습니다. Ollama·LM Studio 등을 켜거나 데스크톱에서 추가하세요. | No models found. Start Ollama, LM Studio… or add one on the desktop. | モデルがありません。Ollama等を起動するかデスクトップで追加してください。 |
| `models.no_tools` | 도구 호출 미지원 — 에이전트는 채팅만 | no tool calling — agent will be chat only | ツール非対応 — チャットのみ |
| `hint.models` | A 선택  B 뒤로  L/R 그룹  ST 재탐색 | A use  B back  L/R group  ST rescan | A 選択  B 戻る  L/R グループ  ST 再検索 |
| `chat.placeholder` | A로 입력 | Press A to type | Aで入力 |
| `chat.sent` | 보냄 | Sent | 送信済 |
| `chat.stopped` | ◼ 중지됨 | ◼ stopped | ◼ 停止 |
| `chat.new_chip` | ▼ 새 글 | ▼ new | ▼ 新着 |
| `chat.queued` | ◌ 대기열 | ◌ queued | ◌ 送信待ち |
| `hint.chat` | A 입력  ST 보내기  ↑↓ 스크롤  SEL 메뉴 | A type  ST send  ↑↓ scroll  SEL menu | A 入力  ST 送信  ↑↓ スクロール  SEL メニュー |
| `hint.streaming` | B 길게 중지  ↑↓ 스크롤 | hold B stop  ↑↓ scroll | B長押し 停止  ↑↓ スクロール |
| `chip.think/tool/wait/paused/done/offline/error` | 생각 / 도구 / 대기 / 일시정지 / 완료 / 오프라인 / 오류 | think / tool / wait / paused / done / offline / error | 思考 / ツール / 待機 / 一時停止 / 完了 / オフライン / エラー |
| `hint.osk` | A 키  B ⌫  L ⇧  R ␣  SEL 언어  ST 보내기 | A key  B ⌫  L ⇧  R ␣  SEL lang  ST send | A キー  B ⌫  L ⇧  R ␣  SEL 切替  ST 送信 |
| `hint.osk_kana` | A 키  B ⌫  L カナ  R ␣  SEL 123  ST 보내기 | A key  B ⌫  L カナ  R ␣  SEL 123  ST send | A キー  B ⌫  L カナ  R ␣  SEL 123  ST 送信 |
| `ime.convert` | 변환 | conv | 変換 |
| `hint.ime_sheet` | A 확정  B 취소  L/R 쪽  SEL+←→ 구간 | A pick  B back  L/R page  SEL+←→ split | A 確定  B 戻る  L/R ページ  SEL+←→ 区切り |
| `ime.kana_only` | 오프라인: 가나만 | offline: kana only | オフライン：かなのみ |
| `approval.title.write/edit/run/fetch` | 쓰기 허용? / 편집 허용? / 실행 허용? / 가져오기 허용? | Allow write? / Allow edit? / Allow run? / Allow fetch? | 書き込みを許可？ / 編集を許可？ / 実行を許可？ / 取得を許可？ |
| `risk.low/med/high` | 낮음 / 보통 / 높음 | low / med / HIGH | 低 / 中 / 高 |
| `hint.approval` | A 허용  B 거부  R 길게 항상 | A allow  B deny  hold R always | A 許可  B 拒否  R長押し 常に許可 |
| `hint.approval_high` | A 길게 허용  B 거부 | hold A allow  B deny | A長押し 許可  B 拒否 |
| `menu.mode` | 모드: 채팅/에이전트 | Mode: Chat/Agent | モード：チャット/エージェント |
| `menu.new_chat` | 새 대화 | New chat | 新しいチャット |
| `menu.models` | 모델 | Models | モデル |
| `menu.plan` | 계획 | Plan | プラン |
| `menu.stop_agent` | 에이전트 중지 | Stop agent | エージェント停止 |
| `menu.stop_confirm` | 에이전트를 멈출까요? A 예 B 아니오 | Stop agent? A yes B no | 停止しますか？ A はい B いいえ |
| `menu.send_desktop` | 데스크톱으로 보내기 | Send to desktop | デスクトップへ送る |
| `menu.settings` | 설정 | Settings | 設定 |
| `menu.about` | 정보 | About | 情報 |
| `settings.language` | 언어 | Language | 言語 |
| `settings.keyboards` | 키보드 | Keyboards | キーボード |
| `settings.text_size` | 글자 크기 | Text size | 文字サイズ |
| `settings.theme` | 테마 | Theme | テーマ |
| `settings.more` | 더 많은 설정은 데스크톱 앱에서 | More in desktop app | 詳細はデスクトップアプリで |
| `err.link_lost` | 링크 끊김 — 재연결 중 | link lost — reconnecting | リンク切断 — 再接続中 |
| `err.bridge_down` | 브리지 응답 없음 | bridge not responding | ブリッジ応答なし |
| `offline.title` | 오프라인 | Offline | オフライン |
| `about.font` | 글꼴: Galmuri (SIL OFL 1.1) | Font: Galmuri (SIL OFL 1.1) | フォント：Galmuri (SIL OFL 1.1) |

### 5.12 이 절의 미결 사항

- Mozc `dictionary_oss`의 Google 추가분 라이선스를 레포 LICENSE로 재확인한다.
- `ja_dict.bin` 실측 크기(목표 ≤25MB)와 양자화 수준.
- R11 여분 한자(JIS 밖, 세 컷 교집합)의 실제 개수와 그에 따른 `KANJI_*` 외 `scripts` 정의(현재 비트 11·12는 JIS만 뜻함).
- Mono 컷 CJK를 네이티브로 넣을지(`--mono-cjk=native`, +110–140KB): 코드 화면 가독성 비교 후 결정.

### 리뷰 반영 (5)

- 5.1: Phosphor·High contrast 테마의 빈 팔레트 슬롯을 보간으로 채우도록 하고 16엔트리 미정의 시 빌드 실패로 정함. 테마 전환을 VBlank ISR 64B 복사로 명시하고 OBJ idx 0 투명 규칙을 적음.
- 5.6: Galmuri11 셀 16×11 → 16×13(BDF 실측 세로 범위 11/−2, 하강부 잘림 수정). 합계 1.08MB → 1.12MB. 셀 높이 ≥ 실측 범위를 `fontconv`가 assert.
- 5.6: 글리프 블리팅을 WRAM 섀도 타일에 하고 VBlank에서만 DMA3로 VRAM에 반영하도록 명시(VBlank당 256타일 상한, DMA 2KB 분할로 SIO IRQ 지연 상한). 전체 캔버스 600타일 18.75KB가 BG VRAM 64KB에 들어감을 확인.
- 5.7: NFC는 검증하지 않되 UTF-8 유효성(overlong, 서로게이트, 잘린 시퀀스)은 양쪽에서 검사하고 ROM 디코더가 페이로드 경계를 넘지 않도록 함.
- 5.8.1: CAPS 예시 값이 Normal 기준임을 밝히고 밀도별 `line_px`/`rows`를 적음. 해시 불일치 시 보수 셀을 라틴 6px → 8px로(Galmuri11 라틴 ≈7px보다 작았음).
- 5.8.2: C0/C1/DEL 제어 문자와 양방향 서식 문자 처리를 추가함. 승인 화면에서는 제거·치환을 하지 않고 비ASCII를 `\u{XXXX}`로 이스케이프하고 경고를 붙여 동형 문자·숨김 문자 승인 우회를 막음. 스크롤은 ↑↓(R 길게 누르기 '항상'과 충돌 방지). HIGH는 끝까지 본 뒤에만 승인됨.
- 5.9: `unicode-linebreak` 라이선스를 Apache-2.0으로 정정.
- 5.10.1: IME 타입 번호를 프로토콜 §8(KANJI_QUERY 0x34)로 통일하고 0x60–0x63을 폐기함. 최악 668B 후보 페이지에 맞춰 parts ≤ 4로 고치고, part 조립 규칙, 미응답 질의 1개 제한(CANCEL 후 재질의), 키 입력마다 질의 금지를 추가함. 커버리지 밖 표층형 후보는 치환하지 않고 제외(확정문 = 표시문). 처리량을 3–4f로 정정하고 측정 가능한 수용 기준(15f 이내)을 추가함.
- 5.10.2: LLM 후보 보강은 루프백 로컬 엔드포인트일 때만 켤 수 있도록 강제함(입력 중 텍스트의 클라우드 유출 방지).
- 5.11: 링크 전 최초 부팅은 en으로 표시하도록 하고 SRAM 8비트 접근 규칙을 적음.
