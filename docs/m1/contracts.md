# M1 계약서 (병렬 빌드용 인터페이스)

> 기준: `docs/spec/llm-boy-advance-spec-v1.md` §3, §4.0–4.3, §4.13, §5.1–5.11, §11.3–11.6, §13 M1.
> 이 문서와 아래 "리드 소유" 파일은 계약이다. 빌더는 읽기만 하고, 바꿔야 하면 리드에게 요청한다.
> 스펙과 이 문서가 다르면 이 문서가 M1 구현 기준이다(스펙 내부 불일치를 정리한 결과다. 예: Galmuri11 셀은 §5.6의 16×13=26B, §11.5의 22B는 오기).

## 0. 소유권과 공통 규칙

| 역할 | 소유 파일 (여기만 만들고 고친다) |
|---|---|
| **리드** | `docs/m1/contracts.md`, `rom/Makefile`, `scripts/build-rom.ps1`, `.gitignore`, `rom/src/core/{budget.h,core.h,test_mailbox.h}`, `rom/src/gfx/{gfx.h,palette_roles.h}`, `rom/src/text/font.h` |
| **A. fontconv** | `tools/fontconv/**` → 산출 `rom/gen/font_gen.h`, `rom/gen/font_tables.c`, `rom/gen/font_g7.c`, `font_g9.c`, `font_g11.c`, `font_mono7.c`, `font_mono9.c`, `rom/gen/font_report.json`, `bridge/assets/font_metrics.json` |
| **B. palgen + strgen** | `tools/palgen/**`, `tools/strgen/**`, `assets/themes/*.json`, `assets/ui-strings.json` → 산출 `rom/gen/palettes.{c,h}`, `rom/gen/strings.h`, `rom/gen/strings.c`, `rom/gen/strings_{ko,en,ja}.c` |
| **C. 렌더 코어** | `rom/src/core/*.c`, `rom/src/gfx/*.c`(`commit.c` 포함), `rom/src/text/*.c` (`glyph_lookup.iwram.c`, `utf8.c`, `vwf.iwram.c`, `text.c`, `textq.c`, `kinsoku.c`) |
| **D. 앱·화면·테스트** | `rom/src/app/**`(`main.c` 교체 포함), `rom/src/ui/**`, `rom/test/**`(`test_mailbox.c`), `tests/golden/**`, `scripts/test-golden.ps1`, `tools/pngdiff/**` |

공통 규칙
- **테스트 정책(사용자 요청)**: 테스트는 마지막 Test 단계에서 한 번만 돈다. 그 전에는 mGBA 실행(`smoke-rom.ps1`, `test-golden.ps1`), 자체 테스트·단위 테스트, 골든 생성 모두 금지. 허용: 에셋 생성기 실행(산출물 생성), `scripts/build-rom.ps1`로 컴파일·링크 오류 수정.
- **VRAM 쓰기 규칙**: VRAM·OAM·팔레트 쓰기와 디스플레이 IO 레지스터 쓰기는 `rom/src/gfx/commit.c` 한 파일에만 있다(§2 "grep 검사"). 글리프는 EWRAM/IWRAM 섀도에만 그린다. 에뮬레이터 관용에 기대지 않는다(VRAM 8비트 쓰기 금지, SRAM은 8비트만).
- 핫패스(`glyph_lookup`, VWF 블리터, UTF-8 디코더는 선택, ISR)는 `*.iwram.c` 파일에 둔다. 그 파일의 공개 함수 원형에는 헤더에서 `LBA_IWRAM_FN`(= `long_call`)을 붙인다.
- 커밋하지 않는다. `docs/spec`, `docs/design`은 건드리지 않는다.
- 소스 파일 이름은 `rom/` 전체에서 유일해야 한다(오브젝트가 평면 이름이라 Makefile이 중복을 에러로 막는다). gen 이름 예약: `font_gen.h font_tables.c font_g7.c font_g9.c font_g11.c font_mono7.c font_mono9.c palettes.c palettes.h strings.c strings.h strings_ko.c strings_en.c strings_ja.c`.

## 1. 빌드

- `scripts/build-rom.ps1 [Target] [-Test] [-SkipAssets]`
  1. 호스트에서 저장소 루트를 cwd로 `node tools/fontconv` → `node tools/palgen` → `node tools/strgen` 순서로 실행. 폴더가 없으면 경고 후 건너뜀. 종료 코드 ≠ 0이면 빌드 중단.
  2. Docker `devkitpro/devkitarm:latest`에서 `make [Target] [TEST=1]`.
  - `-Test` 또는 `"TEST=1"` → `rom/llm-boy-advance-test.gba` (+`.elf`, `.map`). `clean`은 생성기를 돌리지 않는다.
- 생성기 공통 계약(A, B)
  - 각 폴더에 `package.json`(`"type": "module"`, `"main": "index.js"`)과 `index.js`. 인자 없이 `node tools/<tool>`로 기본 동작. 의존성 설치 없음(Node 24 내장 모듈만).
  - 결정적 출력(타임스탬프·절대경로 없음, LF, UTF-8 BOM 없음). **내용이 같으면 파일을 다시 쓰지 않는다**(mtime 유지 → make 재컴파일 방지).
  - 생성 C 소스는 **ASCII만** 쓴다(비ASCII 바이트는 3자리 8진 이스케이프 `\352\260\200`). 큰 테이블은 `const` + `__attribute__((aligned(4)))`로 ROM에 둔다.
  - 생성 C는 `#include <tonc_types.h>`와 필요한 계약 헤더(`"text/font.h"`, `"gfx/palette_roles.h"`)를 포함하고, 계약 헤더의 타입을 그대로 쓴다.
- `rom/Makefile`
  - `SOURCES := src/core src/gfx src/text src/ui src/app gen` (+ `TEST=1`이면 `test`), `INCLUDES := src gen` → `#include "gfx/gfx.h"`, `#include "font_gen.h"` 형태.
  - `TEST=1`: `-DTEST_MAILBOX -DTEST_WRAPDUMP`, `TARGET=llm-boy-advance-test`, 오브젝트는 `build-test/`(일반 빌드 `build/`와 섞이지 않음).
  - `rom/gen/`이 없으면 "run scripts/build-rom.ps1" 메시지로 실패.
  - `*.iwram.c` → devkitARM `base_rules`가 `-marm -mlong-calls`, `gba_cart.ld`가 `*iwram.*(.text* .data*)`를 IWRAM(0x03000000)에 배치. 리드가 실빌드로 확인함(ARM 명령, 0x030001xx 주소).
  - 링크는 `--gc-sections`다. **참조되지 않은 심볼은 사라진다.** 메일박스·카운터 심볼은 `test_mailbox_poll()`이 반드시 참조해야 `.map`에 남는다.
  - 맵 파일: `rom/<TARGET>.map`.

## 2. 렌더 코어 API (C 구현, D 사용)

헤더: `rom/src/core/core.h`, `rom/src/core/budget.h`, `rom/src/gfx/gfx.h`, `rom/src/gfx/palette_roles.h`, `rom/src/text/font.h`. 시그니처는 헤더가 정본이다.

**메인 루프 (D가 `rom/src/app/main.c`에 작성)**
```c
int main(void) {
    core_init();            // WAITCNT, irq_init, VBlank ISR = g_frame++ + gfx_isr_vblank()
    gfx_init();             // 강제 블랭크 중 VRAM 초기화(commit.c), g_regs 세팅
    text_init();            // LUT, 글리프 큐
    test_mailbox_init();    // 비테스트 빌드에선 빈 inline
    app_init();             // D: 설정 기본값(Graphite, G9, en), 부팅 화면
    for (;;) {
        VBlankIntrWait();
        gfx_vblank_commit(); // OAM → 팔레트 → BG2/3 맵 행 → 타일 업로드 → 더티 타일(≤128, 32타일 청크, VCOUNT 가드)
        key_poll();
        test_mailbox_poll(); // 프레임당 명령 1개
        app_update();        // D: 화면 상태 머신 → 섀도 캔버스/OAM 섀도/g_regs
        render_step();       // 글리프 큐 ≤ GLYPHS_PER_FRAME(20)
    }
}
```
- 캔버스: `CANVAS_LOG`(BG0, CBB0, 30×32 타일, 240×256 링, y는 `&255`), `CANVAS_FIXED`(BG1, CBB2, 30×20). 둘 다 **column-major** `tile = (x>>3)*rows + (y>>3)`, 한 u32 = 타일 한 행, 낮은 니블 = 왼쪽 픽셀. 니블 값 = `PalRole`. BG에서 니블 0은 투명 → backdrop(paper).
- 블릿은 mask-replace: `t = (t & ~m) | (m & PAL_NIBBLE_X8(fg))`. 볼드 = 1px 이중 타격 + 어드밴스 1.
- 정적 화면(부팅·설정·크롬)은 `text_draw*`로 즉시 섀도에 그려도 된다. 스트리밍(채팅 타자기)은 `textq_push` → `render_step`.
- BG2/BG3 맵은 `g_map_chrome`/`g_map_back` 섀도 + `gfx_map_dirty_row`. OBJ·크롬 타일은 `gfx_upload_tiles`. 팔레트는 `gfx_palette_set(g_theme_pal[theme][gamma])`. IO 레지스터는 `g_regs`만 고친다.
- **grep 검사** (M1 완료 기준 3a, Test 단계에서 실행, 출력이 비어야 통과):
```sh
grep -rnE '\b(MEM_VRAM|MEM_PAL|MEM_OAM|vid_mem|m3_mem|m4_mem|tile_mem|tile8_mem|tile_mem_obj|se_mem|pal_bg_mem|pal_obj_mem|pal_bg_bank|pal_obj_bank|oam_mem|obj_mem|obj_aff_mem|tte_[a-z_]+)\b|0x0[567]0[0-9A-Fa-f]{5}|REG_(DISPCNT|BG[0-3](CNT|HOFS|VOFS)|WIN[01][HV]|WININ|WINOUT|BLDCNT|BLDALPHA|BLDY|MOSAIC)\b' rom/src rom/test | grep -v '^rom/src/gfx/commit.c:'
```
  현재 `rom/src/app/main.c`는 M0 TTE 스텁이라 걸린다. D가 교체하면 비어야 한다.

## 3. (a) fontconv

### 3.1 입력과 타깃 세트
- 입력: `fonts/galmuri/Galmuri7.bdf`, `Galmuri9.bdf`, `Galmuri11.bdf`(본문), `GalmuriMono7.bdf`, `GalmuriMono9.bdf`(코드).
- 플래그(기본값): `--hangul=full --kanji=jis0208 --kana=on --pack=cell --mono-cjk=fallback`. M1은 기본값만 구현하면 된다(다른 값은 "unsupported"로 실패해도 됨).
- **본문 타깃 세트 = 세 본문 컷 교집합** ∩ 아래 범위. 같은 코드포인트는 세 컷에서 같은 gid.

| # | 범위 | 포함 규칙 | assert 최소(컷마다 + 교집합) |
|---|---|---|---|
| R1 | U+0020–007E | 전부 | 95 |
| R2 | U+00A0–00FF | 교집합에 있는 것 | (보고만) |
| R3 | U+2010–205E | 교집합에 있는 것 | (보고만) |
| R4 | U+2190–21FF, 2200–22FF, 2500–257F, 2580–259F, 25A0–25FF, 2600–26FF | 교집합에 있는 것 | 박스 U+2500–257F 128 |
| R5 | U+0391–03C9, U+0401–0451 | 교집합에 있는 것 | (보고만, 목표 114) |
| R6 | U+3000–303F | 교집합에 있는 것 | U+3013 `〓` 필수 |
| R7 | U+3041–3096, U+3099–309F | 교집합에 있는 것 | ≥87 |
| R8 | U+30A0–30FF | 교집합에 있는 것 | ≥90 |
| R9 | U+3131–3163 | 전부 | 51 |
| R10 | U+AC00–D7A3 | 전부 | 11,172 |
| R11 | U+4E00–9FFF | JIS X 0208 6,355자 + 세 컷 교집합의 여분 | JIS 6,355 전부(누락 0) |
| R12 | U+FF01–FF5E, U+FFE0–FFE6 | 교집합에 있는 것 | 101 |
- 제외: U+FF61–FF9F(반각 가타카나), U+F900–FAFF.
- **JIS X 0208 한자 표**: 다운로드 금지. Node ICU로 오프라인 유도: Shift_JIS 리드/트레일 바이트로 JIS 행 16–84(구 16–47 = 제1수준 2,965, 48–84 = 제2수준 3,390)를 만들고 `new TextDecoder('shift_jis')`(또는 `'euc-jp'`: 바이트 `0xA0+행`, `0xA0+열`)로 디코드 → 6,355자. 개수가 정확히 6,355가 아니면 실패.
- 하나라도 assert가 깨지면 종료 코드 1(빌드 실패).

### 3.2 gid 배치 (본문 공간, 세 컷 공유)
| gid | 내용 | 조회 |
|---|---|---|
| `GID_ASCII`=0 … 94 | R1 | `cp − 0x20` |
| `GID_RUNS`=95 … `GID_HANGUL`−1 | R2–R9, R12 런(코드포인트 오름차순, 연속 구간마다 런 1개) | `g_runs` 이진 탐색 |
| `GID_HANGUL` … +11,171 | R10 | `cp − 0xAC00` |
| `GID_KANJI` … `GID_COUNT`−1 | R11(코드포인트 오름차순) | 비트맵 + 랭크 |
| `GID_TOFU` = `GID_COUNT` | 두부 박스 셀 | `GID_NONE`(0xFFFF)일 때 |
- 두부: G7 4×6 / G9 5×7 / G11 6×8 외곽선 박스, 베이스라인에 바닥, 어드밴스 5 / 6 / 7. 모노는 해당 CW 셀 안의 박스.
- 조회 알고리즘은 `font.h`의 `glyph_lookup` 주석(스펙 §3.5 코드)과 같다. C가 `glyph_lookup.iwram.c`에 구현, `popcnt32`는 소프트웨어.

### 3.3 모노 gid 공간 (Mono7/9 공유)
- ASCII 0…94 직접, 그 뒤 `g_mono_runs`: U+2500–259F 중 Mono7∩Mono9에 있는 것. `MONO_GID_COUNT`, 두부 = `MONO_GID_COUNT`.
- 모노에 없는 글자(CJK 등)는 `glyph_lookup_mono`가 `GID_NONE`을 내고 호출자가 `pair_cut`(Mono7→G7, Mono9→G9) 본문 글리프를 2셀 가운데(`(2*CW − adv) >> 1`)에 그린다.

### 3.4 셀과 메트릭
- 셀 형식(1bpp, 방식 A): 행 `cell_h`개, 행당 `row_bytes`(최대 잉크 폭 ≤8이면 1, 아니면 2, u16은 리틀엔디언). **bit 0 = 펜 x(가장 왼쪽 픽셀)**. BDF `BBX` x 오프셋을 미리 적용(음수면 실패, `xoff + w > cell_w`면 실패). 행 0 = 셀 위, `baseline` = 셀 안 베이스라인 위쪽 행 수.
  - (fontconv 실측 반영) 음수 x 오프셋 글리프(U+FF3F `＿`, U+FFE3 `￣`: 앞 셀로 1px 겹치는 가로선)는 실패 대신 펜 왼쪽 픽셀을 잘라 넣는다. 어드밴스 0인 결합 탁점 U+3099/309A와 잉크가 `cell_w`를 넘는 글자(G7의 U+2031 `‱`)는 타깃 세트에서 빼고 report `excluded`에 남긴다(assert 범위 개수가 모자라면 여전히 실패). 핵심 세트(ASCII·가나·한글·한자) 밖 글리프가 셀 위아래를 넘으면 잘라 넣고 report `cuts.<cut>.clipped`에 남긴다. `baseline`은 핵심 세트가 들어가는 범위에서 잘리는 픽셀이 가장 적은 값으로 정한다.
- 목표값(실측으로 확정, `cell_h ≥` 실측 세로 범위 assert): G7 `cell_w 8, row_bytes 1, cell_h 10, 10B`; G9 `16, 2, 12, 24B`; G11 `16, 2, 13, 26B`. `line_px` G7 10 / G9 12 / G11 14, 모노 10. `cell_y = (line_px − cell_h) >> 1`.
- 어드밴스 = BDF `DWIDTH` x. `cjk_adv` = 그 컷의 한글 `가` 어드밴스(G9 10). 가나·한자 어드밴스가 다르면 경고(report에 기록).
- 모노 `mono_cw` = Mono 컷 ASCII 어드밴스(5 또는 6, 전부 같아야 함).

### 3.5 산출 C 심볼
`rom/gen/font_gen.h` (매크로만, `font.h`가 include):
```c
#define FONT_ID_STR      "galmuri-2.40.4"
#define FONT_HASH        0x????????u     // §3.7
#define FONT_SCRIPTS     0x000?????u     // §3.8
#define GID_HANGUL       <n>
#define GID_KANJI        <n>
#define GID_COUNT        <n>
#define GID_TOFU         GID_COUNT
#define GID_TOTAL        (GID_COUNT + 1)
#define KANJI_COUNT      <n>
#define RUN_COUNT        <n>
#define MONO_GID_COUNT   <n>
#define MONO_GID_TOTAL   (MONO_GID_COUNT + 1)
#define MONO_RUN_COUNT   <n>
// 컷별: X = G7, G9, G11, MONO7, MONO9
#define FONT_X_CELL_W / _ROW_BYTES / _CELL_H / _CELL_BYTES / _BASELINE / _LINE_PX / _CELL_Y / _CJK_ADV / _MONO_CW
```
`rom/gen/font_tables.c`:
```c
const GlyphRun g_runs[RUN_COUNT];           const u16 g_run_count = RUN_COUNT;
const u8       g_run_class[RUN_COUNT];      // LineBreakClass
const u32      g_kanji_bm[656];             // bit (cp-0x4E00)&31 of word (cp-0x4E00)>>5
const u16      g_kanji_rank[656];           // 블록 i 앞까지의 누적 개수
const u8       g_kinsoku[(GID_TOTAL+3)/4];  // gid g: (byte g>>2 >> ((g&3)*2)) & 3; bit0 no_start, bit1 no_end
const GlyphRun g_mono_runs[MONO_RUN_COUNT]; const u16 g_mono_run_count = MONO_RUN_COUNT;
const u32      g_font_hash = FONT_HASH;     const u32 g_font_scripts = FONT_SCRIPTS;
const FontCut  g_font_cuts[FONT_CUT_COUNT] = { /* 순서 = FontCutId: G7, G9, G11, MONO7, MONO9 */ };
```
`rom/gen/font_g7.c` 등 컷마다 (X = g7, g9, g11, mono7, mono9):
```c
const u8 font_X_cells[<total> * FONT_X_CELL_BYTES] __attribute__((aligned(4)));  // total = GID_TOTAL 또는 MONO_GID_TOTAL
const u8 font_X_adv[<total>];
```
- 금칙 문자 집합: §5.9 목록 그대로(행두 `、。，．・：；？！゛゜ーヽヾゝゞ々〻ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ）」』】〕〉》］｝”’〜…‥` + ASCII `)]},.!?:;%`, 행말 `（「『【〔〈《［｛“‘` + ASCII `([{`). 목록 중 타깃 세트에 없는 글자는 report에 기록.
- `g_run_class`: R2 기호·R3–R4 → `LBC_SYMBOL`(R3 문장부호는 `LBC_PUNCT`), R5 → `LBC_LATIN`, R6–R8, R12 → `LBC_CJK`, R9 → `LBC_HANGUL`. ASCII·한글·한자 클래스는 C의 `glyph_class()`가 gid 구간으로 정한다.

### 3.6 `bridge/assets/font_metrics.json` (Rust `include_bytes!`, strgen 폭 계산)
`JSON.stringify(obj) + "\n"`(들여쓰기 없음), 키 순서는 아래 그대로, 시간·경로 없음.
```json
{
  "schema": 1,
  "font_id": "galmuri-2.40.4",
  "generator": "fontconv/1",
  "flags": {"hangul":"full","kanji":"jis0208","kana":"on","pack":"cell","mono_cjk":"fallback"},
  "scripts": 489471,
  "gid": {"ascii":0,"runs":95,"hangul":0,"kanji":0,"count":0,"tofu":0,"total":0},
  "runs": [{"first":160,"count":96,"gid_base":95,"lbc":5}],
  "kanji": {"base":0,"count":0,"cps":[19968]},
  "kinsoku_b64": "<g_kinsoku 바이트 base64>",
  "cuts": [
    {"id":0,"name":"galmuri7","line_px":10,"cell_w":8,"cell_h":10,"row_bytes":1,"baseline":8,"cell_y":0,"cjk_adv":8,"adv_b64":"<GID_TOTAL 바이트 base64>"},
    {"id":1,"name":"galmuri9", "...": "..."},
    {"id":2,"name":"galmuri11","...": "..."}
  ],
  "mono": {
    "gid": {"ascii":0,"runs":95,"count":0,"tofu":0,"total":0},
    "runs": [{"first":9472,"count":128,"gid_base":95,"lbc":5}],
    "cuts": [
      {"id":3,"name":"galmurimono7","pair_cut":0,"mono_cw":5,"line_px":10,"cell_w":8,"cell_h":0,"row_bytes":1,"baseline":0,"cell_y":0,"adv_b64":"..."},
      {"id":4,"name":"galmurimono9","pair_cut":1,"...": "..."}
    ]
  }
}
```
(예시 숫자는 자리표시다.) 글자 폭 = `adv[gid]`(UTF-8 → `glyph_lookup`과 같은 규칙으로 gid, 없으면 `tofu`).

### 3.7 `font_hash`
`font_hash = SHA-256(font_metrics.json 파일 바이트)`의 앞 4바이트를 **빅엔디언 u32**로 읽은 값. 파일 안에는 해시를 넣지 않는다(순환 방지). `FONT_HASH`, `g_font_hash`, report에 같은 값.

### 3.8 `scripts` 비트마스크
비트 0–14는 실측: 해당 범위가 assert 최소를 채우면 1(§5.8.1 표; 비트 6은 비트 7이 서면 같이 1, 비트 11 = JIS 행 16–47 전부, 12 = 행 48–84 전부, 13 = U+FF01–FF5E 94자 전부, 14 = U+FFE0–FFE6 7자 전부). 비트 15 = 0. 비트 16–18(ROM 입력 기능)은 상수 `0x70000`을 OR. 기대값 `0x00077FFF`, 다르면 경고.

### 3.9 `rom/gen/font_report.json`
```json
{
  "schema": 1, "ok": true,
  "font_hash": "0x1234abcd", "scripts": "0x00077fff",
  "gid": {"...": "font_metrics.json gid와 같음"},
  "ranges": {"R1": {"min":95,"count":95,"ok":true}, "R11": {"min":6355,"count":6400,"jis_missing":[],"extra":45,"ok":true}},
  "cuts": {
    "galmuri9": {
      "bdf_counts": {"ascii":95,"hangul":11172,"hiragana":92,"katakana":95,"cjk":6400,"fullwidth":169},
      "measured": {"ascent":10,"descent":1,"max_ink_w":9},
      "cell": {"w":16,"h":12,"row_bytes":2,"bytes":24},
      "adv": {"latin_mode":6,"hangul":10,"kana":10,"kanji":10,"mismatch":[]},
      "worst_syllables": {"U+BDC1": {"bbox":[9,11,0,-1]}, "U+C00D": {"bbox":[9,11,0,-1]}},
      "rom_bytes": {"cells":0,"adv":0}
    }
  },
  "mono": {"galmurimono7": {"cw":5,"count":0}, "galmurimono9": {"cw":6,"count":0}},
  "kinsoku_missing": [],
  "rom_bytes_total": 0,
  "asserts": [{"name":"galmuri9.hangul>=11172","ok":true}]
}
```
폰트 합계가 1.1MB를 넘으면 경고(실패 아님). `뷁`=U+BDC1, `쀍`=U+C00D.

## 4. (b) palgen

### 4.1 입력 `assets/themes/<file>.json`
파일: `graphite.json`(index 0), `paper.json`(1), `phosphor.json`(2), `high-contrast.json`(3) — `ThemeId`와 같다.
```json
{
  "schema": 1,
  "id": "graphite",
  "index": 0,
  "label": "Graphite",
  "roles": {
    "paper": [4,3,3],
    "paper-2": [6,5,5],
    "paper-3": "#4A4239",
    "rule": [12,10,9],
    "...": "...",
    "accent-dim": {"mix": ["accent", "paper", 0.5]},
    "reserved": {"ref": "paper"}
  }
}
```
- 역할 키 16개 전부 필수(`paper paper-2 paper-3 rule ink-dim ink ink-hi accent accent-dim add add-bg del del-bg stderr code-dim reserved`, `PalRole` 순서). 빠지거나 모르는 키가 있으면 실패.
- 값 형식: `[r,g,b]` RGB555 성분(0–31) / `"#RRGGBB"`(성분 `c5 = c8 >> 3`) / `{"ref": role}` / `{"mix": [a, b, t]}`(rgb5 성분별 `round(a + (b − a)·t)`). ref/mix는 다른 역할을 참조(순환 시 실패). Phosphor·High contrast의 미지정 슬롯은 mix로 채운다(§5.1).
- Graphite·Paper 값은 §5.1 표의 rgb5 그대로(u16 표값과 일치해야 함 — palgen이 표의 u16과 대조하는 자체 검사를 둔다).
### 4.2 산출
`rom/gen/palettes.h`:
```c
#include <tonc_types.h>
#include "gfx/palette_roles.h"
#define PALGEN_THEME_COUNT 4
extern const u16 g_theme_pal[THEME_COUNT][GAMMA_COUNT][PAL_ROLE_COUNT];  // RGB555 r | g<<5 | b<<10
```
`rom/gen/palettes.c`: 위 배열(`aligned(4)`) + `_Static_assert(PALGEN_THEME_COUNT == THEME_COUNT, ...)`. `[t][GAMMA_EMULATOR]` = 원본, `[t][GAMMA_HARDWARE]` = 성분별 `round(31·(c/31)^0.6)`.
- assert: 테마당 BG 뱅크 1개 + OBJ 뱅크 1개(같은 16색, idx 0은 OBJ에서 투명) ≤ 16뱅크. 커밋은 같은 32B를 BG 뱅크 0과 OBJ 뱅크 0에 복사(C의 `gfx_palette_set`).
- 웹 토큰 `app/src/styles/tokens.css`는 `app/`이 있을 때만 쓴다(M1에선 없음 → 건너뜀).

## 5. (c) strgen

### 5.1 입력 `assets/ui-strings.json`
```json
{
  "schema": 1,
  "langs": ["ko", "en", "ja"],
  "fit_rules": [
    {"prefix": "hint.",          "cut": "galmuri7", "max_px": 240},
    {"prefix": "chip.",          "cut": "galmuri7", "max_px": 48},
    {"prefix": "menu.",          "cut": "galmuri9", "max_px": 220},
    {"prefix": "boot.row.",      "cut": "galmuri9", "max_px": 60},
    {"prefix": "boot.tagline",   "cut": "galmuri9", "max_px": 216},
    {"prefix": "settings.desc.", "cut": "galmuri9", "max_px": 222},
    {"prefix": "val.",           "cut": "galmuri9", "max_px": 110}
  ],
  "strings": {
    "boot.tagline": {"ko": "…", "en": "…", "ja": "…"},
    "hint.chat":    {"ko": "…", "en": "…", "ja": "…", "fit": {"cut": "galmuri7", "max_px": 240}}
  }
}
```
- 모든 id에 세 언어 모두 필수. `fit`(문자열별)이 있으면 `fit_rules`보다 우선, 여러 prefix가 맞으면 가장 긴 prefix.
- 스펙 §5.11 표의 슬래시 묶음 id는 펼친다: `chip.think … chip.error`, `approval.title.write/edit/run/fetch`, `risk.low/med/high`.
- 검사: ① 모든 글자가 본문 커버리지(font_metrics.json gid)에 있음(`\n` 제외), ② 폭 = Σ`adv`(해당 컷) ≤ `max_px`. 위반은 종료 코드 1. `bridge/assets/font_metrics.json`이 없으면 **경고 후 ①②를 건너뛴다**(병렬 개발용).
### 5.2 M1 필수 id (D가 쓰는 것, B가 반드시 제공)
- §5.11 표 전체.
- 추가: `status.chat`, `settings.title`, `settings.lcd_gamma`, `settings.typing_speed`, `settings.motion`, `settings.sound`, `settings.hints`, `settings.key_repeat`, `settings.kb_start`, `settings.approvals`, `hint.settings`,
  `settings.desc.text_size`, `settings.desc.language`, `settings.desc.theme`, `settings.desc.lcd_gamma`, `settings.desc.typing_speed`, `settings.desc.motion`, `settings.desc.sound`, `settings.desc.hints`,
  `val.size.compact`, `val.size.normal`, `val.size.large`, `val.theme.graphite`, `val.theme.paper`, `val.theme.phosphor`, `val.theme.high_contrast`, `val.gamma.emulator`, `val.gamma.hardware`, `val.speed.natural`, `val.speed.fast`, `val.speed.instant`, `val.motion.full`, `val.motion.reduced`, `val.sound.off`, `val.sound.quiet`, `val.sound.all`, `val.on`, `val.off`, `val.approvals.reads_auto`, `val.approvals.ask_all`, `lang.ko`, `lang.en`, `lang.ja`.
- 값 지침: `lang.*`은 모든 언어에서 자기 이름(`한국어`/`English`/`日本語`). `val.size.*` = `Compact 7`/`Normal 9`/`Large 11` 계열. 크롬 상태어(`status.chat`, `settings.title`, `models.title` en)는 대문자.
### 5.3 산출
- id → enum: `STR_` + 대문자, `.`과 `-`는 `_` (`chip.think` → `STR_CHIP_THINK`). 순서 = JSON 파일 순서.
`rom/gen/strings.h`:
```c
#include <tonc_types.h>
typedef enum UiLang { UI_LANG_KO = 0, UI_LANG_EN = 1, UI_LANG_JA = 2, UI_LANG_COUNT = 3 } UiLang;
typedef enum StrId { STR_BOOT_TAGLINE, /* ... */ STR_COUNT } StrId;
extern const char *const g_strings_ko[STR_COUNT];   // UTF-8, NUL 종료, NFC
extern const char *const g_strings_en[STR_COUNT];
extern const char *const g_strings_ja[STR_COUNT];
extern const char *const *const g_strings[UI_LANG_COUNT];
static inline const char *str_get(UiLang lang, StrId id) { return g_strings[lang][id]; }
```
`rom/gen/strings_{ko,en,ja}.c`: 각 표. `rom/gen/strings.c`: `g_strings`. 메일박스 `MB_CMD_SET_LANG`의 arg0 = `UiLang`.

## 6. (d) TEST_MAILBOX

헤더 `rom/src/core/test_mailbox.h`가 정본(오프셋은 `_Static_assert`로 고정). 저장소와 명령 처리는 D의 `rom/test/test_mailbox.c`:
```c
EWRAM_BSS volatile LbaTestMailbox  lba_test_mailbox;    // .sbss: crt0가 0으로 지우지 않음 → init에서 직접 지움
EWRAM_BSS volatile LbaTestCounters lba_test_counters;
```
`test_mailbox_init()`: 둘 다 0, `version/size` 기록, `lba_test_counters.magic = LBA_TC_MAGIC`, 마지막에 `lba_test_mailbox.magic = LBA_MB_MAGIC`. 첫 `test_mailbox_poll()`에서 `ready = 1`.

**`lba_test_mailbox` (0x460B, EWRAM)**

| off | 형 | 필드 | 쓰는 쪽 |
|---|---|---|---|
| 0x00 | u32 | magic `0x4D41424C` | ROM |
| 0x04 | u16 | version = 1 | ROM |
| 0x06 | u16 | size = 0x460 | ROM |
| 0x08 | u8 | ready | ROM |
| 0x09 | u8 | cmd (`MbCmd`, Lua가 마지막에 씀, ROM이 완료 후 0) | 양쪽 |
| 0x0A | u8 | status (`MbStatus`) | ROM |
| 0x0C | u16 | seq | Lua |
| 0x0E | u16 | ack_seq | ROM |
| 0x10 | u32 | arg0 | Lua |
| 0x14 | u32 | arg1 | Lua |
| 0x18 | u16 | len (≤1024) | Lua |
| 0x1A | u16 | snap_seq | ROM |
| 0x20 | 0x40B | snap (`LbaTestCounters` 스냅숏) | ROM |
| 0x60 | 1024B | payload (UTF-8) | Lua |

**명령** (`MbCmd`): 1 `SET_SCENE`(arg0 `MbScene`: 1 BOOT, 2 CHAT, 3 SETTINGS, 4 TEXT_PAGE) · 2 `LOG_CLEAR` · 3 `LOG_APPEND`(arg0 `MbRole` 0 user/1 model/2 system/3 code, arg1 `MB_APPEND_LINE_END 1 | NEW_TURN 2 | INSTANT 4`, payload UTF-8, `\n` = 강제 줄바꿈; 기본은 타자기 경로 = STREAM_APPEND 픽스처) · 4 `SET_THEME`(arg0 `ThemeId`, arg1 `GammaId`) · 5 `SET_CUT`(arg0 0/1/2 = G7/G9/G11) · 6 `KEYS`(arg0 `KEY_*` 마스크, arg1 홀드 프레임 → `key_inject`) · 7 `SNAPSHOT`(카운터 → `snap`, `snap_seq = seq`) · 8 `RESET_COUNTERS`(`vblank_overrun`과 모든 `*_max` 0) · 9 `SET_LANG`(arg0 `UiLang`) · 10 `SET_TITLE`(payload = STATUS 모델명) · 11 `SET_SPEED`(0 natural, 1 fast, 2 instant) · 12 `TEXT_PAGE`(TEXT_PAGE 장면 전용: payload를 BODY에 arg0 컷, arg1 fg 역할로 그림).

**핸드셰이크**: Lua는 `cmd == 0`일 때만, 한 프레임 콜백 안에서 payload → arg0 → arg1 → len → seq(+1) → **cmd 마지막** 순서로 쓴다. ROM은 프레임마다 `test_mailbox_poll()`에서 하나 실행 후 `ack_seq = seq`, `status`, `cmd = 0`. Lua는 `cmd == 0 && ack_seq == seq`로 완료를 보고 `status == 0`을 확인한다.

**`lba_test_counters` (0x40B, EWRAM)**

| off | 필드 | 갱신 주체(파일) |
|---|---|---|
| 0x00 | magic `0x4341424C` | D test_mailbox.c |
| 0x04 | frame | C core VBlank ISR (`TC_SET(frame, g_frame)`) |
| 0x08 | vblank_overrun | C commit.c: 커밋 시작·끝 `REG_VCOUNT`가 [160,227] 밖이면 +1(커밋당 최대 1) |
| 0x0C | commit_count | C commit.c |
| 0x10/0x12 | oam_used / oam_used_max | C commit.c (`g_oam_used`) |
| 0x14 | vram_bg_bytes | C commit.c, `gfx_init`에서 `VRAM_BG_BYTES_USED`(63,488) |
| 0x18 | vram_obj_bytes | C commit.c, 업로드된 최고 OBJ 타일 +1 × 32 |
| 0x1C/0x20 | dma_bytes_last / dma_bytes_max | C commit.c (VRAM+OAM+PAL 바이트, ≤8192) |
| 0x24/0x26 | glyphs_last / glyphs_max | C textq.c `render_step` (≤20) |
| 0x28 | glyphs_pending | C textq.c |
| 0x2A | dirty_pending | C commit.c, 커밋 후 남은 더티 타일 |
| 0x2C/0x2E | commit_vcount_start / end | C commit.c |
| 0x30 | scene | D app |
| 0x34 | busy | D app: 장면 전환·페이드·재렌더 중 ≠ 0 |
- 갱신은 `TC_SET/TC_ADD/TC_INC/TC_MAX` 매크로로만(비테스트 빌드에서 사라짐).
- "정착(idle)" = `glyphs_pending == 0 && dirty_pending == 0 && busy == 0`.

## 7. (e) 골든 하네스

### 7.1 장면 파일 `tests/golden/scenes/<name>.lua`
Lua 청크가 테이블 하나를 반환한다. 장면마다 mGBA를 새로 띄운다(리셋 상태에서 시작 → 결정적).
```lua
return {
  timeout_frames = 1800,            -- 생략 시 1800
  steps = {
    {op="cmd", cmd="SET_THEME", arg0=0, arg1=0},
    {op="cmd", cmd="SET_CUT", arg0=1},
    {op="cmd", cmd="SET_SCENE", arg0=2},
    {op="cmd", cmd="SET_TITLE", text="qwen2.5-coder:7b"},
    {op="cmd", cmd="RESET_COUNTERS"},
    {op="append", role="user",  text="この関数、なんでこんなに遅いの？", flags={"line_end","new_turn"}},
    {op="append", role="model", text="parse()가 루프마다 Vec을 새로 만들어서 느려.", flags={"line_end","new_turn"}},
    {op="wait_idle"},                 -- counters 정착까지 (timeout_frames 안)
    {op="frames", n=10},
    {op="keys", keys={"DOWN"}, hold=4},
    {op="shot", name="chat_mixed_g9_graphite"},
    {op="expect", counter="vblank_overrun", cmp="==", value=0},
    {op="expect", counter="glyphs_max",     cmp="<=", value=20},
  },
}
```
- `op`: `cmd`(`cmd`는 `MbCmd` 이름에서 `MB_CMD_` 뺀 것, `arg0/arg1/text`), `append`(LOG_APPEND 단축형, role = user/model/system/code), `wait_idle`, `frames`, `keys`(MB_CMD_KEYS, 키 이름 = libtonc `KEY_` 뒤: A B SELECT START RIGHT LEFT UP DOWN R L), `shot`, `expect`(`counter`는 `LbaTestCounters` 필드명, cmp ∈ `== <= < >= >`).
- 시작 전 하네스가 자동으로 `magic == LBA_MB_MAGIC && ready == 1`을 기다린다. 장면이 끝나면 하네스가 자동으로 `vblank_overrun == 0`, `glyphs_max <= 20`, `oam_used_max <= 128`, `dma_bytes_max <= 8192`를 검사한다(M1 기준 3, 4).
- 샷 이름은 전 장면에서 유일. 골든 경로 = `tests/golden/<shot>.png`.

### 7.2 Lua 런타임
- `tests/golden/lib/harness.lua`(D): 프레임 콜백(`callbacks:add("frame", fn)`)에서 카운터로 진행하는 상태 기계. `emu:read8/16/32`, `emu:write8/16/32`, `emu:screenshot(path)`, `io.open`만 쓴다(`os.getenv` 없음).
- 러너가 만드는 `tests/golden/out/<scene>/run.generated.lua` = 프렐류드 + `harness.lua` + `local SCENE = (function() <장면 파일> end)()` + `lba_run(SCENE)`. 프렐류드 상수:
```lua
LBA_OUT_DIR    = "C:/.../tests/golden/out/<scene>"   -- 슬래시
LBA_SCENE_NAME = "<scene>"
LBA_MB_ADDR    = 0x02xxxxxx   -- lba_test_mailbox
LBA_TC_ADDR    = 0x02xxxxxx   -- lba_test_counters
```
- 출력(`tests/golden/out/<scene>/`): `LOADED`, `<shot>.png`, `result.json`(`{"scene","ok","frames","failures":[...],"counters":{필드명: 값}}`), 마지막에 항상 `DONE`(실패해도).

### 7.3 `scripts/test-golden.ps1`
```
scripts/test-golden.ps1 [-Scene <wildcard>] [-Update] [-NoBuild] [-TimeoutSec 60]
```
1. `-NoBuild`가 아니면 `scripts/build-rom.ps1 -Test`.
2. `rom/llm-boy-advance-test.map`에서 심볼 주소 해석: 정규식 `^\s+0x([0-9a-fA-F]+)\s+lba_test_mailbox\s*$`(카운터도 같은 방식). 주소가 0x02000000–0x0203FFFF 밖이거나 없으면 실패("symbol missing — gc'd? test_mailbox_poll must reference it").
3. `tests/golden/scenes/*.lua` 중 `-Scene`과 맞는 것마다: out 폴더 비우기 → generated Lua 생성 → `mGBA.exe --script <gen> <rom>`(창 최소화 금지, `SDL_AUDIODRIVER=dummy`) → `DONE` 또는 타임아웃 대기 → 프로세스 종료.
4. 샷마다 `node tools/pngdiff <actual.png> <golden.png> <diff.png>`(종료 코드 0 동일, 1 다름, 2 오류; Node 내장 `zlib`만으로 PNG 디코드, RGB 비교, **차이 0픽셀이어야 통과**). 골든이 없으면 실패("run with -Update"). `-Update`면 actual을 `tests/golden/<shot>.png`로 복사하고 픽셀 비교 실패는 무시(expect 실패는 그대로 실패).
5. `result.json`의 `ok`와 expect 결과를 합쳐 요약 출력. 하나라도 실패면 종료 코드 1.
- mGBA는 `tools/mgba-nightly/**/mGBA.exe`(0.11-9234). 빌드 폴더 이름을 요약에 출력한다.

### 7.4 M1 필수 장면 (≥12, 기준 2)
`boot_g9_graphite`, `chat_mixed_{g7,g9,g11}_{graphite,paper}`(6), `text_worst_syllables`(뷁 쀍 × 3컷, TEXT_PAGE), `text_geta_tofu`(`〓` + 잘못된 UTF-8 바이트 → 두부), `text_box_drawing`(박스 문자 프레임), `settings_g9_graphite`, `settings_g9_paper_ja`, `chat_stream_typewriter`(타자기 중간 샷 + 끝 샷, `glyphs_max <= 20`, `vblank_overrun == 0`), `theme_phosphor_hc`(Phosphor, High contrast 각 1샷).

## 8. Test 단계 체크리스트 (마지막에 한 번)
1. `scripts/build-rom.ps1` + `-Test` 빌드, fontconv report `ok: true`, JIS 누락 0.
2. §2 grep 검사 출력 없음.
3. `scripts/smoke-rom.ps1` 통과.
4. `scripts/test-golden.ps1 -Update`로 골든 1회 생성 → 사람이 PNG 확인 → `scripts/test-golden.ps1`로 재실행해 전부 통과(결정성).
5. ROM 크기 ≤ 4MB, `.map`의 `__iwram_end__` 기준 IWRAM 여유 기록.
