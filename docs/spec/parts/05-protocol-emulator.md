## 8. 시리얼 프로토콜 LBA-Link v1

> 적용 대상: GBA ROM(`rom/`, C + devkitARM + libtonc + gba-link-connection `LinkSPI`), mGBA WASM 드라이버(`third_party/mgba/src/platform/wasm/llm-sio.c`), Rust 브리지(`bridge/src/protocol`, `bridge/src/transport`).
> 이 절은 UI 기술 초안 §7.4 "와이어 프로토콜"과 GB 스펙 §7 "LBC-Link v1"을 **대체**한다. 충돌하면 이 절을 따른다. 에뮬레이터 쪽 타이밍 계약은 §9.4에 있다.

### 8.1 범위, 용어, 확정 결정

| 용어 | 뜻 |
|---|---|
| ROM | GBA `.gba` 프로그램. **항상 클록 마스터**다(NORMAL_32, 내부 클록) |
| 호스트(H) | 링크 반대편 전체. 에뮬레이터에서는 `llm-sio` 드라이버 + JS 펌프 + Rust 브리지, 실기에서는 RP2040 PIO SPI 슬레이브 + USB-CDC + 같은 Rust 브리지 |
| 워드 | NORMAL_32 전송 한 번(32비트, 전이중)으로 양방향에 하나씩 오가는 u32 |
| 프레임(f) | GBA 화면 프레임, 59.73Hz, 약 16.74ms. ROM의 모든 타임아웃 단위 |
| 틱 | 호스트가 받은 ROM `STATUS` 링크 워드의 개수. ROM은 세션 중 프레임마다 최소 1개를 보내므로 호스트의 "시계"로 쓴다(§8.5.6) |
| R→H / H→R | ROM→호스트 / 호스트→ROM |

계층 구조:

```
 앱 메시지 (§8.7~8.8)  CHAT_SEND, STREAM_APPEND, APPROVAL_REQ ...
 세션 (§8.6)           HELLO/HELLO_ACK, epoch, resume, STATE_SYNC
 패킷 (§8.5)           MAGIC|TYPE|SEQ|LEN|payload|CRC16, ACK/NAK, 크레딧, 재전송, RESYNC
 워드 (§8.4)           byte0 헤더(KIND, MORE, WSEQ, SOP, N) + 3바이트
 물리 (§8.3)           SIO NORMAL_32, 내부 클록 256kHz(선택 2MHz), SI 핸드셰이크, 완료 IRQ
```

**확정 결정**
1. **NORMAL_32, ROM 내부 클록 마스터, 기본 256kHz.** UART는 mGBA가 구현하지 않아(사이클 계산, `_sioFinish`, `writeSIOCNT` 모두 STUB/TODO) 기각했고, **나중에 추가할 계획도 없다.** ROM 링크 계층은 백엔드 인터페이스 뒤에 두며 v1 백엔드는 `spi32` 하나다(§8.3.1).
2. **호스트는 클록을 받을 때만 말할 수 있다.** 그래서 ROM은 세션 중 **모든 화면, 모든 상태에서 프레임마다 최소 4워드를 클록한다.** 클록은 VBlank ISR에서 시작하므로 메인 루프가 바빠도 멈추지 않는다(§8.10).
3. H→R 크레딧은 **ROM RX 워드 링(512워드 = 2KB, IWRAM)의 빈 칸 수**다. ACK와 크레딧은 **LINK 워드**로 오가며 데이터 패킷 사이에 끼어들 수 있고 크레딧을 쓰지 않는다. 그래서 ACK가 데이터에 막히지 않는다.
4. 에뮬레이터 드라이버는 **실제 전송 사이클을 그대로 지킨다**(256kHz에서 워드당 2048사이클). 호스트 바이트는 다음 `start()`에서만 보인다. 즉시 주입, 메모리 직접 쓰기, 0사이클 완료는 금지한다(§9.4).
5. 승인은 `req_id(u32) + content_hash(8B) + shown_crc32` 세 값이 모두 맞아야 유효하다. 링크가 끊기면 양쪽이 각자 **거부로 닫는다.**

### 8.2 설계 원칙
- **에뮬레이터의 관대함에 기대지 않는다.** ROM은 실기와 RP2040 어댑터에서 그대로 동작해야 한다. 전송 중에는 SIODATA32와 SIOCNT 모드 비트를 건드리지 않는다. SI 핸드셰이크를 한다. 완료 IRQ를 기다린다. 모든 대기에 타임아웃을 둔다. VRAM/OAM은 VBlank에만 쓴다. 링크 ISR은 VRAM을 건드리지 않는다. **SIO 전송 자체는 VBlank에 묶이지 않는다**(프레임 전체에 IRQ로 분산).
- **마스터는 데이터를 잃지 않는다.** ISR 지연은 처리량만 줄인다. 잃을 수 있는 곳은 슬레이브 쪽(어댑터 재장전 실패, 호스트 링 오버런)뿐이고, WSEQ·CRC·재전송으로 복구한다.
- **구조는 TYPE과 role로만 그린다.** 텍스트 안의 어떤 문자도 박스, 시트, 승인 UI로 해석되지 않는다.
- **Rust가 레이아웃의 권위자다.** ROM은 받은 줄을 그대로 그린다. `font_hash`가 일치하지 않으면 Rust는 보수적인 고정 셀로 줄바꿈하고 ROM이 다시 줄바꿈한다.
- **와이어 텍스트는 NFC로 정규화된 UTF-8이다.** gid는 보내지 않는다. 지원하지 않는 글리프는 Rust가 `scripts` 비트마스크와 `font_hash`로 치환한다.

### 8.3 물리 계층

#### 8.3.1 레지스터 설정 (ROM, 마스터)

| 레지스터 | 주소 | 값 | 의미 |
|---|---|---|---|
| `REG_RCNT` | 0x04000134 | `0x0000` (`R_MODE_NORMAL`) | bit15=0: SIO 모드군을 SIOCNT로 선택. GPIO 모드 해제 |
| `REG_SIOCNT` (설정) | 0x04000128 | `0x5001` (256kHz) / `0x5003` (2MHz) | bit0=1 내부 클록, bit1 256kHz/2MHz, bit3=0, bit7=0(미시작), bit12=1 32비트, bit13=0 Normal, bit14=1 완료 IRQ |
| `REG_SIOCNT` (시작) | 〃 | `0x5081` / `0x5083` | 위 값 + bit7 Start |
| `REG_SIODATA32` | 0x04000120 (L), 0x04000122 (H) | TX 워드 / 완료 후 RX 워드 | 송수신 겸용 |
| `REG_IE` | 0x04000200 | `\|= 0x0080` (IRQ_SERIAL), `\|= 0x0040` (IRQ_TIMER3, SI 재시도) | |
| `REG_TM3CNT` | 0x0400010E | SI 재시도 원샷 타이머(약 32µs). TM0/TM1은 사운드용 | |

- libtonc `tonc_memdef.h` 상수값(확인됨): `R_MODE_NORMAL=0x0000`, `SIO_MODE_32BIT=0x1000`, `SION_CLK_INT=0x0001`, `SION_2MHZ=0x0002`, `SIO_IRQ=0x4000`, `SIO_START=0x0080`. 따라서 `SIO_MODE_32BIT|SION_CLK_INT|SIO_IRQ = 0x5001`. 이 동치를 `static_assert`로 고정한다.
- SIOCNT bit2(SI, 읽기 전용)는 **상대의 SO 레벨**이다. 0이면 슬레이브 준비, 1이면 미준비 또는 장치 없음(풀업).
- **백엔드 인터페이스** `lba_link_backend { init, set_clock, kick, si_ready }`. v1의 `spi32` 백엔드는 두 구현을 갖는다.
  - `spi32_linkspi`: gba-link-connection(MIT) `LinkSPI`를 `MASTER_256KBPS`/`MASTER_2MBPS`, 32비트, `setWaitModeActive(true)`로 쓴다(waitMode는 기본 OFF이므로 명시적으로 켠다). **이 라이브러리는 GCC 확장을 쓰는 C++이다.** C 프로젝트에서는 `lib/c_bindings/C_LinkSPI.{h,cpp}`와 LinkSPI를 C++로 컴파일하고 g++로 링크한다(devkitPro 템플릿은 `CPPFILES`가 있으면 링커를 g++로 바꾼다). LinkSPI는 오용 시 `0xFFFFFFFF`를 반환한다.
  - `spi32_raw`: 위 표의 레지스터를 직접 쓰는 약 150줄의 C 구현.
  - **선택 규칙**: LinkSPI가 SIOCNT에 쓰는 값이 위 표와 다르거나, LinkSPI의 IRQ 처리가 §8.3.5의 ISR 체이닝과 공존할 수 없으면 `spi32_raw`를 쓴다(§8.13 #2). 어느 쪽이든 위 표의 값이 기준이다.

#### 8.3.2 초기화 순서
1. `REG_SIOCNT = 0`(Start 해제), `REG_RCNT = 0`.
2. `REG_SIOCNT = 0x5001`(Start 없이 모드와 클록만).
3. `irq_add(II_SERIAL, lba_sio_isr)`(IWRAM ARM), `irq_add(II_TIMER3, lba_si_retry_isr)`. 시리얼 IRQ를 최고 우선순위로.
4. VBlank ISR 끝에서 `lba_link_kick()` 호출(§8.3.5).

#### 8.3.3 한 워드 전송 절차 (실기 규칙)
```
선행 조건: SIOCNT.Start == 0  (이전 전송 완료)
1. REG_SIODATA32 = tx_word              // Start가 0일 때만 쓴다
2. if (REG_SIOCNT & 0x0004) → SI High:  슬레이브 미준비. TM3 원샷(32µs) 후 2부터 재시도
                                        (워드당 최대 16회 ≈ 0.5ms, 넘기면 이번 버스트 종료)
3. REG_SIOCNT = 0x5081 (또는 0x5083)    // 시작
4. (CPU는 다른 일을 함)
5. 시리얼 IRQ: rx = REG_SIODATA32; 워드 처리(§8.4); 예산·조건이 맞으면 다음 워드 1부터
```
- **ISR 안에서 SI를 바쁘게 기다리지 않는다.** 재시도는 TM3 IRQ로.
- 전송 중(Start=1)에는 SIODATA32와 SIOCNT bit0/1/12/13을 쓰지 않는다. 클록 변경은 버스트 사이(Start=0)에만.
- 완료는 반드시 IRQ(또는 Start 비트 복귀)로 확인한다. **"고정 시간이 지났으니 끝났다"고 가정하는 코드는 금지.**

#### 8.3.4 클록: 기본 256kHz, 2MHz는 선택

| 클록 | 비트 주기 | 워드당 시간 | 워드당 사이클(16.78MHz) |
|---|---|---|---|
| 256kHz (2^18Hz) | 3.81µs | **122.07µs** | 2048 |
| 2MHz (2^21Hz) | 0.477µs | **15.26µs** | 256 |

256kHz가 기본인 이유
1. **실기 신호 무결성**: 2MHz는 일반 링크 케이블 길이에서 신뢰성이 떨어진다는 것이 알려진 주의사항이다.
2. **CPU 비용**: 2MHz에서는 전송 시간(15µs)이 ISR 진입·디스패치 비용(약 2~5µs)과 같은 자릿수가 되어 VWF 글리프 예산(20/f)과 경쟁한다.
3. **대역폭 충분**: 256kHz, 64워드/f면 페이로드 약 11.4KB/s. 토큰 스트림(로컬 100tok/s ≈ 0.3~1KB/s)의 10배 이상.
4. **에뮬레이터와 실기 동일성**: 에뮬레이터에서도 256kHz를 써서 타이밍 버그가 데스크톱에서 먼저 드러나게 한다.

2MHz 사용 조건(모두 만족): ROM 설정 `Link speed: Fast` ON, `HELLO_ACK.bridge_flags.fastclk_ok = 1`(에뮬레이터 트랜스포트이거나 어댑터가 2MHz 지원을 선언), 세션 링크 품질 양호.
**폴백**: 2MHz에서 60f 동안 CRC 실패나 NAK가 3회 이상이면 그 세션은 256kHz로 내리고 토스트 `Link speed lowered`. 슬레이브는 마스터 클록에 맞춰 샘플링하므로 따로 알릴 필요가 없다.
**2MHz 이점**: 26행 diff 페이지(약 1.6KB)가 256kHz에서 약 9f, 2MHz에서 약 3f. 256kHz에서는 2뷰포트 선읽기 캐시로 숨긴다.

#### 8.3.5 프레임당 교환 예산 (버스트 스케줄)

`lba_link_kick()`이 VBlank ISR 끝에서 버스트를 시작하고, 이후 워드는 시리얼 ISR이 체이닝한다. **64워드(256kHz 기준 약 7.8ms)는 VBlank(약 1.23ms, 256kHz로 약 10워드) 안에 들어가지 않는다.** 버스트는 VBlank에서 시작해 프레임 전체(VDraw 포함)에 IRQ로 분산된다. VBlank에 묶이는 것은 VRAM/OAM 쓰기뿐이다.

| 파라미터 | 256kHz | 2MHz | 설명 |
|---|---|---|---|
| `POLL_MIN` | 4워드 | 4워드 | 세션 상태에서는 보낼 것이 없어도 반드시 클록(호스트 응답 지연 ≤ 1f) |
| `BURST_MAX` | 64워드 | 192워드 | 프레임당 상한 |
| 선(wire) 시간 상한 | 7.8ms (프레임의 47%) | 2.9ms | 백그라운드 전송, CPU는 ISR 비용만 |
| ISR CPU 추정 | 64 × 약 4µs ≈ 0.26ms/f | 192 × 약 4µs ≈ 0.77ms/f | IWRAM ARM ISR 기준. M1 실측으로 확정 |
| 페이로드 상한 | 64×3B×59.73 ≈ **11.4KB/s** | ≈ 34KB/s | 패킷 오버헤드·패딩 제외 전 |

계속 여부 규칙(시리얼 ISR이 워드마다 판단):
```
continue = sent_this_frame < BURST_MAX
        && ( sent_this_frame < POLL_MIN
          || rom_tx_ready()          // TX 큐에 워드가 있고 호스트 윈도 안
          || peer_more               // 직전 호스트 워드의 MORE=1
          || link_status_dirty       // ack/limit 변경, NAK, PONG, SYNC 대기
          || pending_rx_request )    // ROM이 요청을 보내고 응답 대기 중
```

| ROM 링크 상태 | 클록 |
|---|---|
| `SESSION`, `RESYNC`, `HELLO_WAIT` | 위 규칙(최소 `POLL_MIN`/f) |
| `NO_DEVICE` (§8.3.7) | 15f마다 프로브 워드 1개(NULL 또는 HELLO 첫 워드) |
| `DISABLED` (설정에서 끔) | 클록 없음 |

- 버스트가 다음 VBlank까지 이어지면 그 VBlank의 `kick`은 카운터만 리셋하고 체인을 이어 간다. 두 체인이 동시에 돌지 않도록 `chain_active` 플래그를 둔다.

#### 8.3.6 IRQ 사용 규칙
- 시리얼 ISR(IWRAM ARM, 목표 ≤ 4µs)
  1. `rx = REG_SIODATA32`
  2. 헤더 분류(§8.4). DATA → RX 워드 링. LINK → 공유 변수(`peer_ack`, `peer_limit`, NAK/PONG/SYNC 플래그) 갱신. NULL·무효 → 카운트만.
  3. 다음 TX 워드 선택: 링크 워드 대기 > TX 데이터 워드 > (필요 시) STATUS > NULL.
  4. 계속 조건이 맞으면 §8.3.3의 1~3.
- **ISR이 하지 않는 일**: 패킷 파싱, CRC, UTF-8, VRAM 접근, 할당. 메인 루프에서 한다.
- VBlank ISR은 짧게(OAM 섀도우 DMA, 스크롤/BLD, 팔레트). 중첩을 허용해 시리얼 IRQ가 선점할 수 있게 한다. 선점되지 않아도 손실은 없고 처리량만 준다.
- `VBlankIntrWait` halt 중 시리얼 IRQ가 오면 ISR 처리 후 BIOS가 다시 대기한다. 정상.
- 큰 VRAM DMA는 CPU를 멈춰 다음 `start`만 늦춘다. 전송 중 워드는 하드웨어가 계속 진행한다.

#### 8.3.7 SI High / 0xFFFFFFFF (장치 없음) 처리

| 관찰 | 해석 | ROM 동작 |
|---|---|---|
| 시작 직전 SI=1, 재시도 16회 후에도 1 | 슬레이브 미준비 | 이번 버스트 종료. 다음 프레임 재시도 |
| 60f 연속 SI=1로 한 워드도 못 보냄 | 장치 없음 또는 어댑터 멈춤 | **강제 프로브**: SI 무시하고 NULL(0x00000000) 1워드 전송. 데이터가 없으므로 잃을 것이 없다 |
| RX = `0xFFFFFFFF` | 케이블 없음(SI 풀업) 또는 슬레이브 미장전 | 무효 워드로 버림. 연속 카운터 +1 |
| `0xFFFFFFFF` 8회 연속 | 장치 없음 | `NO_DEVICE`: 링크 점 `○`, 오프라인 UI. 대기 승인은 **거부로 닫고**, 에이전트 UI는 `paused: bridge offline` |
| `NO_DEVICE`에서 유효 헤더(KIND 00/01/10) 수신 | 장치 연결 | `HELLO_WAIT` → HELLO 송신(§8.6) |

- 헤더 바이트 `0xFF`(KIND=11)는 항상 무효다. 따라서 `0xFFFFFFFF`가 정상 워드로 해석될 일이 없다.

#### 8.3.8 ROM 타임아웃 표 (단위: 프레임)

| 이름 | 값 | 조건 | 동작 |
|---|---|---|---|
| `T_WORD_WD` | 2f | Start 후 완료 IRQ 없음(외부 클록 오설정 등) | `SIOCNT=0` → 재초기화(§8.3.2). 결함 카운터 +1 |
| `T_SI_RETRY` | 16 × 32µs | 워드 시작 전 SI 대기 | 버스트 종료 |
| `T_SI_PROBE` | 60f | SI=1 지속 | 강제 NULL 프로브 |
| `T_NODEV` | 0xFFFFFFFF 8연속 | | `NO_DEVICE` |
| `T_HELLO` | 30f | HELLO_ACK 미수신 | HELLO 재전송. UI 카운트다운은 처음 10초 1초 간격, 이후 5초 간격 |
| `T_RTO` | 20f | 미확인 패킷이 있는데 `peer_ack` 진전 없음 | Go-back-N 재전송 |
| `T_RESYNC_AFTER` | RTO 5회 연속 | | RESYNC(§8.5.8) |
| `T_SYNC` | 60f × 3회 | SYNC 응답 없음 | `LINK_LOST` → 재-HELLO |
| `T_PING` | 60f | 호스트 비-NULL 워드 60f 없음 | LINK PING |
| `T_SILENT` | 300f (5초) | 세션 중 호스트 비-NULL 워드 없음 | `LINK_LOST`: 치명 시트 `Bridge not responding`. 승인은 거부로 닫음 |
| `T_REQ` | 요청별(§8.8.11) | 앱 요청 무응답 | 재요청 또는 폴백 |

### 8.4 워드 계층

#### 8.4.1 배치
u32 `W`의 bits 31..24가 헤더 `H`, 23..16이 `P0`, 15..8이 `P1`, 7..0이 `P2`. 와이어에서는 헤더 바이트가 먼저 나간다(MSB 우선, §8.13 #1).

#### 8.4.2 헤더 바이트

| 비트 | 필드 | 설명 |
|---|---|---|
| 7..6 | `KIND` | `00` NULL, `01` DATA, `10` LINK, `11` 무효(헤더 `0xFF` 포함) |
| 5 | `MORE` | 보내는 쪽에 대기 워드가 있음. ROM은 이걸 보고 버스트를 이어 감 |
| 4..3 | `WSEQ` | 비-NULL 워드마다 +1 하는 2비트 카운터(방향별) |
| 2 | `SOP` | DATA: 이 워드의 P0이 패킷 첫 바이트(MAGIC). LINK: LTYPE 비트2 |
| 1..0 | `N` / `LTYPE` | DATA: 유효 페이로드 바이트 수 1..3(0은 무효). LINK: LTYPE 비트1..0 |

- **NULL**: 워드 전체가 `0x00000000`이어야 한다. 헤더가 0인데 나머지가 0이 아니면 무효. WSEQ 증가 없음, 크레딧 없음.
- **DATA**: P0..P(N−1)이 패킷 바이트 스트림. RX 크레딧 1 소모.
- **LINK**: LTYPE = 헤더 bit2..0. 크레딧 없음. 패킷 사이·안 어디든 끼어들며 패킷 바이트 스트림에 포함되지 않는다.

헤더 예: DATA, MORE=1, WSEQ=0, SOP=1, N=3 → `0b01_1_00_1_11` = `0x67`. LINK STATUS, WSEQ=1 → `0b10_0_01_000` = `0x88`.

#### 8.4.3 WSEQ 규칙 (재장전 실패 감지)
- 수신 측은 마지막 비-NULL 워드의 WSEQ를 기억한다.
  - **같으면**: 슬레이브가 재장전하지 못해 같은 워드를 다시 보낸 것. **버리고** 카운트.
  - **+1**: 정상.
  - **그 밖**: 워드 유실. 재조립 중단(부분 패킷 폐기), NAK(§8.5.5). 다음 SOP부터 재조립.
- ROM은 마스터라 자기 워드를 잃지 않지만 호스트도 같은 규칙을 적용한다(에뮬레이터 TX 링 오버런, 어댑터 수신 오류).

#### 8.4.4 LINK 워드 종류

| LTYPE | 이름 | 방향 | P0 | P1..P2 | 의미 |
|---|---|---|---|---|---|
| 0 | `STATUS` | 양방향 | `ack`: 순서대로 받은 마지막 패킷 SEQ(0=없음) | `limit` u16 LE: 상대가 보내도 되는 DATA 워드 누적 카운터 상한 | 누적 ACK + 크레딧. **멱등·절대값**이라 유실·중복에 안전 |
| 1 | `NAK` | 양방향 | `expect`: 기다리는 SEQ | P1=사유(0 crc, 1 wseq_gap, 2 len, 3 busy, 4 magic), P2=0 | 즉시 Go-back-N 요청 |
| 2 | `PING` | R→H | nonce lo | P1=nonce hi, P2=0 | 생존 확인 |
| 3 | `PONG` | H→R | nonce lo | P1=nonce hi, P2=호스트 상태(b0 bridge_ready, b1 turn_active, b2 approval_pending, b3 host_paused) | |
| 4 | `SYNC` | 양방향 | nonce lo | P1=nonce hi, P2=phase(0 요청, 1 응답) | RESYNC(§8.5.8) |
| 5–7 | 예약 | | | | 수신 시 무시 |

**STATUS 송신**: ROM은 세션 중 프레임마다 최소 1회(첫 버스트 워드), ack/limit 변경 시 즉시. 호스트는 ROM STATUS를 받을 때마다 다음 기회에 자기 STATUS를, ack 변경 시 즉시.
**STATUS 검증**(LINK 워드에는 CRC가 없음): `ack`는 "마지막 확인 SEQ"~"보낸 최대 SEQ" 범위(직렬 번호 비교). `limit`는 `[이전 limit, sent_words + MAX_WIN]` 범위이며 감소는 불허. 벗어나면 버린다(다음 STATUS가 곧 온다).

### 8.5 패킷 계층

#### 8.5.1 형식

| 오프셋 | 필드 | 크기 | 비고 |
|---|---|---|---|
| 0 | `MAGIC` | 1 | `0xA5`. **반드시 SOP=1인 DATA 워드의 P0에서 시작** |
| 1 | `TYPE` | 1 | §8.8 |
| 2 | `SEQ` | 1 | 1..255 순환(0 건너뜀). `0` = 비순서 패킷(HELLO, HELLO_ACK만) |
| 3 | `LEN` | 2 | u16 LE, 페이로드 바이트 수. 수신자가 알린 `max_rx_payload` 이하 |
| 5 | `PAYLOAD` | LEN | §8.7, §8.8 |
| 5+LEN | `CRC16` | 2 | u16 LE |

- 오버헤드 7바이트, 마지막 워드 패딩 평균 1바이트(N<3).
- **CRC-16/CCITT-FALSE**: poly `0x1021`, init `0xFFFF`, refin/refout false, xorout `0x0000`, check("123456789") = `0x29B1`. 범위는 `TYPE`부터 `PAYLOAD` 끝(MAGIC 제외). ROM은 256엔트리 u16 테이블(512B, ROM)을 쓰고 메인 루프에서 계산.
- 최대 페이로드: H→R은 ROM이 HELLO에서 알린 값(GBA **1024B**, 재조립 버퍼 EWRAM). R→H는 호스트가 HELLO_ACK에서 알린 값(권장 4096B)이며 ROM은 실제로 **512B 이하**만 쓴다.

#### 8.5.2 재조립 규칙
1. SOP 워드를 받으면 진행 중 부분 패킷을 **버리고** 새 패킷 시작(LEN 손상 시 빠른 복구).
2. P0 ≠ `0xA5` → 버리고 NAK(magic).
3. `LEN` > max → 버리고 NAK(len), 다음 SOP 대기.
4. LEN+2바이트를 다 받으면 CRC 검사, 실패 시 NAK(crc).
5. 패킷 밖의 비-SOP DATA 워드는 버린다.

#### 8.5.3 순서, ACK, 중복
- 방향마다 독립 SEQ 공간. 수신자는 `expect` 하나만 받는다(Go-back-N).
  - `SEQ == expect`: 앱에 전달, `ack = SEQ`, `expect++`.
  - 이미 받은 범위(직렬 비교 최근 128 이내): **중복**. 전달 없이 ack만 재전송.
  - 그 밖: 앞 패킷 유실. 버리고 NAK(expect).
- **ACK 시점**: ROM은 패킷을 앱 상태에 반영했거나 명시적으로 폐기한 뒤에만 ack를 올린다.
- **ROM은 RX 링을 매 프레임 반드시 비운다.** 반영할 수 없는 패킷은
  - 낡은 데이터(요청 안 했거나 닫힌 뷰의 페이지): **ACK하고 폐기**.
  - 일시적으로 받을 수 없음: ack를 올리지 않고 NAK(busy). 호스트는 10틱 뒤 재전송.
- 미확인 패킷 윈도는 방향마다 **최대 32패킷**.

#### 8.5.4 크레딧 윈도
- ROM RX 워드 링 **512워드(2KB, IWRAM)**. DATA 워드만 저장(LINK/NULL은 ISR에서 처리).
- ROM은 `limit = rx_words_consumed_total + free_slots` (mod 65536)를 STATUS로 알린다. 호스트는 `sent_data_words_total`이 `limit`에 닿으면 NULL이나 LINK 워드만 보낸다.
- 재전송 워드도 새 워드로 크레딧을 쓴다.
- 1024B 최대 패킷 = 7+1024+2 = 1033B = 345워드로 윈도 안. 패킷 중간에 멈췄다 이어 가도 되지만, 우선순위 지연을 줄이려 **패킷 시작 전 전체 크레딧 확인을 권장**한다.
- R→H: 호스트도 STATUS로 limit를 알린다(권장 윈도 8192워드). ROM TX 워드 링 512워드, 메인 루프가 패킷을 워드로 포장해 넣는다.

#### 8.5.5 재전송
- **NAK 수신**: 즉시 `expect`부터 Go-back-N. 보내던 패킷은 중단해도 된다(다음 SOP가 수신 측 부분 패킷을 버림).
- **ROM RTO**: 미확인 패킷이 있는데 `T_RTO = 20f` 동안 `peer_ack` 진전이 없으면 첫 미확인부터 재전송. 5회 연속이면 RESYNC.
- **호스트 RTO**: **30틱**(ROM STATUS 30개, 약 0.5초) 동안 ack 진전이 없으면 Go-back-N. 벽시계를 쓰지 않으므로 일시정지·빨리감기와 무관.
- CRC 오류는 UI 없이 처리. 같은 패킷이 재전송 3회에도 실패하면 RESYNC.

#### 8.5.6 호스트의 시간 기준
- **틱**(ROM STATUS 수신 수): 재전송, 승인 잠금 검증(§8.11), 요청 타임아웃.
- **벽시계**: 링크 분실 판단에만. 조건 "앱 실행 중, 일시정지 아님, 2초 동안 ROM 워드 0개". 이때 `LINK_LOST`: 대기 승인 **거부로 닫음**, 에이전트는 현재 도구 종료 후 일시정지. 실행 중 명령은 두되 새 부수효과는 시작하지 않는다.

#### 8.5.7 우선순위 (양쪽 TX 큐)

| 등급 | 메시지 |
|---|---|
| P0 | LINK 워드(STATUS/NAK/PONG/SYNC). 패킷 사이 어디든 끼어듦 |
| P1 | HELLO류, STOP, APPROVAL_*, ERROR, STATE_SYNC, PROTO_ERROR |
| P2 | STATUS, HEARTBEAT, INPUT_*, KEY, KANJI_*, FOCUS, TOAST, CHAT_SEND/ACCEPT |
| P3 | STREAM_APPEND, LINE_PUT, BLOCK_*, CARD_*, PLAN_*, OUT_LINES |
| P4 | 대량: HIST 응답, DIFF_ROWS, TEXT_ROWS, MODEL_ITEM, ECHO |

- 패킷 송신 중에는 다른 패킷으로 선점하지 않는다. 대신 호스트는 RX 링 선행 깊이를 128워드로 제한한다(§9.4). P1 최악 지연 ≈ 2프레임 + 패킷 1개.
- Rust는 스트림 델타를 **50ms 또는 한 줄 단위로 묶고**, OUT tail은 초당 20~30줄로 스로틀한다.

#### 8.5.8 RESYNC
**발동**(ROM이 시작): RTO 5회 연속 / 같은 패킷 CRC 3회 연속 실패 / 무효 헤더(KIND=11, `0xFFFFFFFF` 제외) 16워드 안에 4회 이상 / 호스트 SYNC 요청(호스트는 NAK 5회에도 진전이 없으면 SYNC phase 0을 보낼 수 있다).

**절차**
1. ROM: RX 재조립 비움, `LINK SYNC{nonce, phase 0}` 4워드 연속 송신. TX를 첫 미확인 패킷 경계로 되감기.
2. 호스트: phase 0 수신 → 재조립 비움, TX를 첫 미확인으로 되감기, `SYNC{같은 nonce, phase 1}` + 곧바로 `STATUS{ack, limit}`.
3. ROM: phase 1·nonce 일치 → STATUS 반영 → `SESSION`. 양쪽은 첫 미확인부터 다시 보낸다.
4. **SEQ는 리셋하지 않는다.** 수신자는 마지막 ack를 유지하므로 이미 받은 패킷의 재전송은 중복 처리된다.
5. 60f 안에 phase 1이 없으면 1부터 재시도. 3회 실패 → `LINK_LOST` → 재-HELLO(§8.6.4).

### 8.6 세션 계층

#### 8.6.1 ROM 링크 상태 기계
```
DISABLED ──(설정 ON)──> NO_DEVICE ──(유효 워드)──> HELLO_WAIT ──(HELLO_ACK)──> SESSION
   ^                       ^   ^                        │                       │  ^
   │                       │   └──────(0xFFFFFFFF×8)────┴───────────────────────┤  │
   │                       └──(T_SILENT / RESYNC 3회 실패: LINK_LOST)───────────┤  │
   │                                                                RESYNC <────┘──┘
```

#### 8.6.2 epoch와 세션
- `epoch`(u16, 0 제외): ROM 부팅마다 새 난수. 부팅 프레임 수와 키 입력 시점 타이머 값을 섞는다.
- `host_session`(u32): 호스트가 HELLO_ACK에서 발급, ROM이 SRAM에 저장.
- **HELLO/HELLO_ACK는 SEQ=0 비순서 패킷이다.** 받으면 양쪽은 링크 SEQ 상태(송수신 SEQ, 재전송 큐, 재조립)를 **리셋**하고 다음 SEQ는 1부터. 앱 수준 중복 제거는 `msg_id`·`req_id`로 한다.
- 호스트 판단: **epoch 새 값** = ROM 재부팅 → 대기 승인 거부로 닫음, 진행 중 턴은 현재 도구 후 일시정지, `resume_session` 일치 시 대화 재개 허용. **epoch 같음** = 같은 ROM 실행 중 재연결(케이블, 앱 재시작, RESYNC 실패) → 세션 재개.

#### 8.6.3 부팅 핸드셰이크
1. ROM은 `HELLO_WAIT`에서 HELLO를 `T_HELLO`(30f)마다 보낸다.
2. 호스트는 HELLO_ACK. major가 다르면 `proto_ok=0` + PROTO_ERROR, ROM은 `Update the desktop app (proto 1 vs 2)` 시트.
3. 이어서 호스트는 `SETTINGS_STATE`, (재개면) `STATE_SYNC`, `STATUS`, ROM 요청 시 `MODEL_ITEM`들.
4. ROM은 CAPS가 바뀌면(글자 크기, 언어, 테마, 키보드 모드) `CAPS_UPDATE`. 호스트는 `CAPS_ACK`, `font_hash`나 rows/cols 변경 시 보이는 기록을 다시 줄바꿈해 `CONV_RESET` 후 재전송.

#### 8.6.4 재연결과 오프라인 큐
- 오프라인 중 전송한 메시지는 EWRAM 큐(최대 8개, SRAM 백업)에 `◌`로 둔다.
- 재연결 후 `STATE_SYNC.last_msg_id_accepted`보다 큰 `msg_id`의 CHAT_SEND만 순서대로 재전송. ACK와 `CHAT_ACCEPT`마다 `◌` 제거.
- 끊긴 스트림 블록에는 호스트가 `BLOCK_END{interrupted}`, ROM은 `[interrupted]`.
- 승인은 재연결해도 되살리지 않는다. 필요하면 **새 `req_id`로** 다시 요청.

### 8.7 공통 인코딩

#### 8.7.1 기본 형식
- 정수는 **LE**, `i32`는 2의 보수.
- `str8` = `u8 len` + UTF-8(≤255). `str16` = `u16 len` + UTF-8.
- 텍스트는 NFC UTF-8. 제어 문자 금지, `\n`은 명시된 필드에서만.
  - Rust는 송신 전 미지원 글리프 치환(이모지 → `:short:` 또는 `?`, ROM에 없는 한자 → `〓` 또는 설정에 따른 독음).
  - ROM은 그래도 없는 글리프는 두부 박스로 그린다.
- 조각 문자열(`part`)은 **바이트 단위로 이어 붙인 뒤** 디코드. 경계가 코드포인트 중간이어도 된다.
- `id`류는 0을 "없음"으로 예약.

#### 8.7.2 열거값

**role**

| 값 | role | 값 | role |
|---|---|---|---|
| 0 | MODEL | 6 | CARD_BODY |
| 1 | USER | 7 | ERROR |
| 2 | SYSTEM (ink-dim) | 8 | THOUGHT (접힌 추론) |
| 3 | CODE (펜스, 리플로 없음, 팬) | 9 | NOTICE (배너) |
| 4 | QUOTE | 10 | BLANK (반 행 간격 포함) |
| 5 | LIST (매달린 들여쓰기) | | |

**style run** `u8 style`: b0 bold(이중 타격), b1 code(모노 + paper-2), b2 link(밑줄), b3 dim, b4 add, b5 del, b6 accent(앰버), b7 예약. 형식 `{u8 start_byte, u8 len_bytes, u8 style}`, 오프셋은 그 메시지 텍스트 기준.

**tool**: 1 read_file, 2 list_dir, 3 search(glob/grep), 4 write_file, 5 edit_file, 6 run_command, 7 web_fetch, 8 todo_write.
**card status**: 0 queued, 1 running, 2 wait, 3 ok, 4 err, 5 denied, 6 blocked, 7 stopped, 8 skipped.
**risk**: 0 READ, 1 WRITE, 2 EXEC/NET, 3 HIGH (BLOCKED는 card status 6).
**turn state**: 0 idle, 1 connecting, 2 thinking, 3 streaming, 4 tool_running, 5 awaiting_approval, 6 paused, 7 stopping, 8 done, 9 error, 10 model_offline.
**input layer**: 0 EN, 1 KO(두벌식), 2 KANA, 3 NUM(123).
**ui_lang**: 0 ko, 1 en, 2 ja.

#### 8.7.3 `scripts` 비트마스크 (u32, HELLO·CAPS_UPDATE)

| 비트 | 범위 | 비트 | 범위 |
|---|---|---|---|
| 0 | ASCII | 8 | 가타카나(작은 가나, 장음 포함) |
| 1 | 라틴-1 보충 | 9 | CJK 기호·구두점(、。「」 등) |
| 2 | 일반 문장부호(— … ‘’ “”) | 10 | 반각/전각 형태 |
| 3 | 박스 그리기·블록 요소 | 11 | JIS X 0208 한자 제1수준(2,965자) |
| 4 | 한글 호환 자모 U+3131–318E | 12 | JIS X 0208 한자 제2수준(3,390자) |
| 5 | 한글 음절 KS X 1001 2,350자 | 13 | 그리스/키릴(JIS X 0208 수록분) |
| 6 | 한글 음절 전체 11,172자 | 14 | 화살표·수학 기호(JIS X 0208 수록분) |
| 7 | 히라가나 | 15–31 | 예약(0) |

GBA 기본 빌드는 `0x00007FFF`(Galmuri 전 컷이 11,172 한글·가나·JIS 한자를 가지므로). 비트는 `tools/fontconv`가 실제 BDF 커버리지로 계산해 세운다(범위의 95% 미만이면 끔). 미래의 GB Lite는 b0, b2, b4, b5, b7, b8 정도.
`font_hash`가 Rust가 아는 `font_metrics.json`과 일치하면 글리프 단위로 정확히 치환한다. 모르면 비트마스크와 고정 셀(라틴 6px / 와이드 12px)로 보수적 줄바꿈(`HELLO_ACK.wrap_mode=1`).

### 8.8 메시지 표

#### 8.8.1 요약

| TYPE | 이름 | 방향 | 우선 | 요약 |
|---|---|---|---|---|
| 0x01 | HELLO | R→H | P1 | 버전, epoch, CAPS (SEQ=0) |
| 0x02 | HELLO_ACK | H→R | P1 | 세션 수립 (SEQ=0) |
| 0x03 | CAPS_UPDATE | R→H | P1 | 표시/입력 능력 변경 |
| 0x04 | CAPS_ACK | H→R | P1 | 반영 확인, 줄바꿈 모드 |
| 0x05 | STATE_SYNC | H→R | P1 | 재연결 후 상태 요약 |
| 0x06 | ECHO_REQ | R→H | P4 | Link test (4KB 에코) |
| 0x07 | ECHO_RSP | H→R | P4 | 에코 응답 |
| 0x0F | PROTO_ERROR | 양방향 | P1 | 알 수 없는 TYPE, 버전, 형식 오류 |
| 0x10 | MODEL_LIST_REQ | R→H | P2 | 모델 목록 페이지 요청 |
| 0x11 | MODEL_ITEM | H→R | P4 | 모델 한 항목 |
| 0x12 | MODEL_LIST_END | H→R | P4 | 목록 끝 |
| 0x13 | MODEL_SELECT | R→H | P2 | 모델 선택 |
| 0x14 | MODEL_SELECTED | H→R | P2 | 선택 결과 |
| 0x15 | MODEL_RESCAN | R→H | P2 | 로컬 런타임 재탐색 |
| 0x18 | SETTINGS_SET | R→H | P2 | 호스트에 영향 주는 기기 설정 |
| 0x19 | SETTINGS_STATE | H→R | P2 | 데스크톱 강제값과 현재값 |
| 0x1A | RULE_LIST_REQ | R→H | P2 | 세션 자동 허용 규칙 목록 요청 |
| 0x1B | RULE_ITEM | H→R | P4 | 규칙 한 항목 |
| 0x1C | RULE_REVOKE | R→H | P1 | 규칙 해제 |
| 0x1D | BRIDGE_INFO_REQ | R→H | P2 | 브리지 정보 요청 |
| 0x1E | BRIDGE_INFO | H→R | P4 | 버전, 엔드포인트, 왕복 시간, 워크스페이스 |
| 0x20 | BLOCK_BEGIN | H→R | P3 | 로그 블록 시작 |
| 0x21 | LINE_PUT | H→R | P3 | 줄바꿈된 한 줄(쓰기/교체) |
| 0x22 | STREAM_APPEND | H→R | P3 | 스트리밍 텍스트 추가 |
| 0x23 | BLOCK_END | H→R | P3 | 블록 확정 |
| 0x24 | CHAT_SEND | R→H | P2 | 사용자 메시지(조각 가능) |
| 0x25 | CHAT_ACCEPT | H→R | P2 | 수락, turn/block id 부여 |
| 0x26 | TURN_END | H→R | P2 | 턴 종료 |
| 0x27 | REGENERATE | R→H | P2 | 마지막 답변 재생성 |
| 0x28 | HIST_REQ | R→H | P2 | 과거 블록 페이지 요청 |
| 0x29 | HIST_DONE | H→R | P4 | 히스토리 페이지 끝 |
| 0x2A | CONV_LIST_REQ | R→H | P2 | 대화 목록 요청 |
| 0x2B | CONV_ITEM | H→R | P4 | 대화 한 항목 |
| 0x2C | CONV_OPEN | R→H | P2 | 대화 열기 |
| 0x2D | CONV_NEW | R→H | P2 | 새 대화 |
| 0x2E | CONV_RESET | H→R | P2 | 화면 로그 비우기(재전송 직전) |
| 0x2F | CONV_RENAME | R→H | P2 | 대화 이름 바꾸기(사용자 제목) |
| 0x30 | FOCUS | R→H | P2 | 입력 포커스와 화면 |
| 0x31 | INPUT_COMMIT | H→R | P2 | 확정 텍스트(PC/OS IME) |
| 0x32 | INPUT_COMPOSE | H→R | P2 | 조합 중 텍스트(preedit) |
| 0x33 | KEY | H→R | P2 | 편집 키 |
| 0x34 | KANJI_QUERY | R→H | P2 | 가나 읽기 → 한자 후보 요청 |
| 0x35 | KANJI_CANDS | H→R | P2 | 후보 목록 |
| 0x36 | KANJI_PICK | R→H | P3 | 선택 결과(학습) |
| 0x38 | CONV_DELETE | R→H | P2 | 대화 삭제(파일과 기록) |
| 0x40 | STATUS | H→R | P2 | 턴/에이전트 상태 칩 |
| 0x41 | HEARTBEAT | H→R | P2 | 턴 진행 중 1초 생존 신호 |
| 0x42 | CARD_UPSERT | H→R | P3 | 도구 카드 생성/갱신 |
| 0x43 | CARD_PREVIEW | H→R | P3 | 카드 펼침 미리보기 줄 |
| 0x44 | CARD_TAIL | H→R | P3 | 실행 중 run 카드 최근 3줄 |
| 0x45 | PLAN_RESET | H→R | P3 | PLAN 목표와 항목 수 |
| 0x46 | PLAN_ITEM | H→R | P3 | PLAN 항목 |
| 0x48 | STOP | R→H | P1 | 스트림 중지 / 인터럽트 / kill |
| 0x49 | PAUSE | R→H | P1 | 에이전트 일시정지/재개 |
| 0x4A | STEP_ACTION | R→H | P1 | 실패 단계 Retry/Skip/Stop |
| 0x50 | APPROVAL_REQ | H→R | P1 | 승인 요청 헤더 |
| 0x51 | APPROVAL_PART | H→R | P1 | 승인 본문 조각 |
| 0x52 | APPROVAL_DECISION | R→H | P1 | 허용 / 거부 / 세션 허용 |
| 0x53 | APPROVAL_RESULT | H→R | P1 | 결정 수락/거절 |
| 0x54 | APPROVAL_CANCEL | H→R | P1 | 요청 철회 |
| 0x55 | APPROVAL_ASK_WHY | R→H | P1 | "why do you need this?" |
| 0x60 | VIEW_OPEN | R→H | P2 | 뷰어 열기(diff, out, 상세, 전문) |
| 0x61 | VIEW_INFO | H→R | P2 | 뷰 메타데이터 |
| 0x62 | PAGE_REQ | R→H | P2 | 행 페이지 요청 |
| 0x63 | DIFF_ROWS | H→R | P4 | diff 행 |
| 0x64 | TEXT_ROWS | H→R | P4 | 일반 텍스트 행 |
| 0x65 | VIEW_CLOSE | R→H | P2 | 뷰 닫기 |
| 0x66 | SEND_TO_DESKTOP | R→H | P2 | 데스크톱 사이드 패널에서 열기 |
| 0x68 | OUT_BEGIN | H→R | P3 | 명령 시작 |
| 0x69 | OUT_LINES | H→R | P3 | 출력 줄 |
| 0x6A | OUT_SKIP | H→R | P3 | 생략 줄 수 |
| 0x6B | OUT_EXIT | H→R | P2 | 종료 코드 |
| 0x70 | ERROR | H→R | P1 | 오류 카드/시트 |
| 0x71 | ERROR_ACTION | R→H | P1 | 오류 카드 행동 선택 |
| 0x72 | TOAST | H→R | P2 | 짧은 알림 |

알 수 없는 TYPE은 **ACK하고 무시**한 뒤 PROTO_ERROR(code 1)를 세션당 TYPE별 1회만. minor 변경은 TYPE 추가와 페이로드 끝 필드 추가만 허용하며, 수신자는 아는 길이보다 긴 뒷부분을 무시한다.

#### 8.8.2 세션 / 링크 관리

**0x01 HELLO (R→H, SEQ=0)**

| Off | 타입 | 필드 | 값/비고 |
|---|---|---|---|
| 0 | u8 | proto_major | 1 |
| 1 | u8 | proto_minor | 0 |
| 2 | u16 | epoch | §8.6.2 |
| 4 | u32 | rom_build | 빌드 번호 |
| 8 | u8 | console | 0 GBA, 1 GBC-Lite, 2 DMG-Lite |
| 9 | u8 | link_flags | b0 2MHz 가능, b1 waitMode 사용, b2 현재 2MHz, b3 재개 상태 있음, b4 테스트 빌드 |
| 10 | u16 | max_rx_payload | H→R 최대. GBA 1024 |
| 12 | u16 | rx_window_words | 512 |
| 14 | u16 | text_px | 222 |
| 16 | u8 | line_px | 12 (Normal 9) |
| 17 | u8 | rows | 10 |
| 18 | u8 | cols_latin | 약 37 (참고값) |
| 19 | u8 | cols_wide | 22 (한글/가나/한자) |
| 20 | u8 | code_cell_px | 5 또는 6 (변환기 측정값) |
| 21 | u8 | code_line_px | 10 |
| 22 | u8 | code_cols | 35–42 |
| 23 | u8 | code_rows_diff | 13 |
| 24 | u8 | code_rows_out | 11 |
| 25 | u8 | font_id | 0 Compact7, 1 Normal9, 2 Large11 |
| 26 | u32 | font_hash | `font_metrics.json` SHA-256 앞 4바이트 |
| 30 | u32 | scripts | §8.7.3 |
| 34 | u8 | ui_lang | §8.7.2 |
| 35 | u8 | input_layers | b0 EN, b1 KO, b2 KANA, b3 NUM |
| 36 | u8 | keyboard | 0 OSK, 1 PC 패스스루 허용 |
| 37 | u8 | theme | 0 Graphite, 1 Paper, 2 Phosphor, 3 High contrast |
| 38 | u8 | motion | 0 Full, 1 Reduced |
| 39 | u8 | sound | 0 Off, 1 Quiet, 2 All |
| 40 | u32 | resume_session | SRAM의 마지막 host_session (0=없음) |
| 44 | u16 | last_conv_id | |
| 46 | u16 | last_msg_id | ROM이 마지막으로 부여한 msg_id |
| 48 | str8 | rom_name | 예: `LBA 0.1.0` |

**0x02 HELLO_ACK (H→R, SEQ=0)**

| Off | 타입 | 필드 | 비고 |
|---|---|---|---|
| 0 | u8 | proto_ok | 1 수락, 0 major 불일치 |
| 1 | u8 | proto_minor | min(양쪽) |
| 2 | u16 | epoch_echo | |
| 4 | u32 | host_session | |
| 8 | u8 | resume_result | 0 새 세션, 1 재개, 2 재개 거부 |
| 9 | u8 | bridge_flags | b0 에이전트 사용 가능, b1 워크스페이스 설정됨, b2 한자 사전 있음, b3 PC 키보드 활성, b4 fastclk_ok, b5 데스크톱 승인 정책이 더 엄격, b6 트랜스포트=에뮬레이터, b7 트랜스포트=USB 어댑터 |
| 10 | u16 | max_rx_payload | R→H 최대(권장 4096) |
| 12 | u16 | host_window_words | 권장 8192 |
| 14 | u8 | n_models_hint | |
| 15 | u8 | conn_state | 0 준비, 1 모델 탐색 중, 2 모델 없음 |
| 16 | u32 | current_model_id | 0=없음 |
| 20 | u8 | wrap_mode | 0 정확, 1 보수적 고정 셀 |
| 21 | u8 | reserved | 0 |
| 22 | str8 | bridge_name | `LLM Boy Advance 0.1.0` |
| — | str8 | model_short | 상태 바용 짧은 이름 |

**0x03 CAPS_UPDATE (R→H)**: HELLO 오프셋 14..39와 같은 배치(26바이트).
**0x04 CAPS_ACK (H→R)**: `u8 wrap_mode, u8 will_rewrap(0/1)`.

**0x05 STATE_SYNC (H→R)**: `u16 conv_id, u16 turn_id(0=없음), u8 turn_state, u16 last_msg_id_accepted, u16 plan_id(0=없음), u8 flags(b0 agent_paused_by_offline, b1 approvals_were_cancelled, b2 command_still_running), u16 running_cmd_id, str8 note`(예: `Edits so far are on disk.`).

**0x06 ECHO_REQ / 0x07 ECHO_RSP**: `u16 echo_id, u16 part, u8 last, bytes[]`. 호스트는 그대로 돌려주고 ROM은 왕복 프레임 수와 처리량을 Settings › Link test에 표시.

**0x0F PROTO_ERROR**: `u8 code(1 unknown_type, 2 bad_len, 3 bad_field, 4 version, 5 state), u8 offending_type, u16 detail`.

#### 8.8.3 모델 / 설정 / 규칙

**0x10 MODEL_LIST_REQ (R→H)**: `u16 offset, u8 count(≤16)`. 타임아웃 120f, 1회 재시도.

**0x11 MODEL_ITEM (H→R)**

| 타입 | 필드 | 비고 |
|---|---|---|
| u16 | idx | |
| u16 | total | |
| u16 | list_gen | rescan마다 증가 |
| u32 | model_id | 세션 안에서 안정적 |
| u8 | flags | b0 local, b1 cloud, b2 native_tools, b3 text_tools(fallback), b4 online, b5 no_key, b6 selected, b7 vision |
| u8 | runtime | 0 Ollama, 1 LM Studio, 2 llama.cpp, 3 vLLM, 4 oMLX/mlx, 5 Jan, 6 KoboldCpp, 7 기타 OpenAI 호환, 16 Anthropic, 17 OpenAI, 18 Gemini |
| u16 | ctx_k | 컨텍스트(K 토큰, 0=모름 → `—`) |
| str8 | name | |
| str8 | detail | 예: `Q4_K_M · 4.7GB` |
| str8 | endpoint | 예: `oMLX :8000`(키 절대 미포함) |

**0x12 MODEL_LIST_END**: `u16 total, u16 list_gen, u8 scanning`.
**0x13 MODEL_SELECT**: `u32 model_id, u16 list_gen, u8 mode(0 chat, 1 agent-ask, 2 agent-edit, 3 plan)`.
**0x14 MODEL_SELECTED**: `u8 status(0 ok, 1 unknown_id, 2 offline, 3 no_key, 4 stale_gen), u32 model_id, u8 mode, str8 short_name`.
**0x15 MODEL_RESCAN**: 페이로드 없음. 호스트는 `MODEL_LIST_END{scanning=1}`, 완료 후 다시 보낸다.

**0x18 SETTINGS_SET (R→H)**: `{u8 key, u8 len, bytes value}` 반복. key: 1 approvals_mode(0 reads auto, 1 ask everything), 2 ui_lang, 3 keyboard_start_layer, 4 typing_speed, 5 link_speed(0 standard, 1 fast), 6 sound, 7 motion, 8 theme. 표시 관련 키는 CAPS_UPDATE로. **ROM은 승인 정책을 더 엄격하게만 바꿀 수 있다.** 호스트는 완화 요청을 무시하고 SETTINGS_STATE로 실제 값을 알린다.
**0x19 SETTINGS_STATE**: `u8 n, {u8 key, u8 value, u8 flags(b0 locked_by_desktop)}×n`.
**0x1A RULE_LIST_REQ**: 없음.
**0x1B RULE_ITEM**: `u8 idx, u8 total, u16 rule_id, u8 tool, str8 scope_text`(예: `run cargo test*`, `edit src/**`).
**0x1C RULE_REVOKE**: `u16 rule_id`(0xFFFF=전부). 호스트는 목록을 다시 보낸다.
**0x1D BRIDGE_INFO_REQ / 0x1E BRIDGE_INFO**: `str8 version, u8 n_endpoints, u16 rtt_frames_x10, u16 throughput_Bps, u8 transport, str16 workspace_path`.

#### 8.8.4 채팅, 스트림, 히스토리
로그 주소는 `(conv_id, block_id, line_idx)`. block_id는 대화 안에서 단조 증가 u16. ROM은 EWRAM 줄 저장소(약 3000줄)에서 오래된 블록부터 내보내고 필요하면 HIST_REQ로 다시 받는다.

**0x20 BLOCK_BEGIN**: `u16 conv_id, u16 block_id, u16 turn_id, u8 kind(0 user, 1 model, 2 system, 3 thought, 4 card_anchor, 5 error_anchor, 6 notice), u8 flags(b0 history, b1 typewriter, b2 replaces_local_echo), u16 card_or_err_id`.

**0x21 LINE_PUT** (멱등 쓰기/교체)

| 타입 | 필드 | 비고 |
|---|---|---|
| u16 | conv_id | |
| u16 | block_id | |
| u16 | line_idx | 블록 안 줄 번호 |
| u8 | role | §8.7.2 |
| u8 | flags | b0 history, b1 typewriter, b2 wrapped_continuation(`↳`), b3 truncated_right(`→`), b4 block_last_line |
| u8 | indent_px | |
| u8 | n_runs | ≤ 8 |
| u8×3×n | runs | `{start, len, style}` |
| str8 | text | 한 줄. 코드 줄은 Rust가 160열에서 자르고 탭을 2칸으로 전개 |

**0x22 STREAM_APPEND**

| 타입 | 필드 | 비고 |
|---|---|---|
| u16 | conv_id | |
| u16 | block_id | |
| u16 | line_idx | 이어 쓸 줄 |
| u8 | byte_off | 그 줄의 현재 길이와 같아야 함 |
| u8 | flags | b0 line_complete(다음은 line_idx+1), b1 typewriter, b2 role 변경(이어지는 u8 role) |
| u8 | n_runs | |
| u8×3×n | runs | 이번 텍스트 기준 |
| str8 | text | |

ROM 처리: `byte_off == 현재 길이` → 이어 붙임. `<` → 겹치는 앞부분 버리고 나머지만(재전송 멱등). `>` → 정상 경로에서 없음. `HIST_REQ{block_id 단건}`으로 블록 전체 재요청.
**스트리밍 줄바꿈**: Rust는 **줄 끝의 미확정 어절·단어를 보류**했다가 확정 후 보낸다. 이미 보낸 텍스트를 다음 줄로 옮기는 일이 없다. 보류 지연은 최대 한 어절.

**0x23 BLOCK_END**: `u16 conv_id, u16 block_id, u16 n_lines, u8 flags(b0 stopped `◼ stopped`, b1 interrupted `[interrupted]`, b2 error)`.

**0x24 CHAT_SEND (R→H)**

| 타입 | 필드 | 비고 |
|---|---|---|
| u16 | msg_id | ROM 부여, 단조 증가(SRAM). 오프라인 큐·중복 제거 |
| u16 | conv_id | |
| u8 | part | 0부터 |
| u8 | flags | b0 last, b1 steer(실행 중 조향), b2 from_offline_queue, b3 quick_chip, b4 has_attachment |
| u16 | attach_id | b4일 때만 |
| bytes | text | 조각당 ≤ 480B |

**0x25 CHAT_ACCEPT**: `u16 msg_id, u8 status(0 ok, 1 queued_busy, 2 rejected_no_model, 3 duplicate), u16 turn_id, u16 user_block_id`. ROM은 0/3이면 `◌` 제거, 로컬 사용자 턴을 `user_block_id`의 LINE_PUT으로 교체.
**0x26 TURN_END**: `u16 turn_id, u8 reason(0 complete, 1 length, 2 stopped, 3 interrupted, 4 error, 5 step_limit, 6 loop_detected), u32 tokens_out, u8 ctx_pct, u8 ctx_flags(b0 estimated → `~`), u16 duration_s`.
**0x27 REGENERATE**: `u16 conv_id, u16 turn_id`.
**0x28 HIST_REQ**: `u16 conv_id, u16 before_block_id(0=최근부터), u16 max_lines, u8 flags(b0 single_block)`. 타임아웃 60f, 2회 재시도. 응답 `BLOCK_BEGIN(history)` + `LINE_PUT(history)`… + `HIST_DONE`.
**0x29 HIST_DONE**: `u16 conv_id, u16 first_block_id, u16 last_block_id, u8 more`.
**0x2A CONV_LIST_REQ**: `u8 offset, u8 count`.
**0x2B CONV_ITEM**: `u8 idx, u8 total, u16 conv_id, u32 updated_unix, u8 flags(b0 agent, b1 current), str8 title`.
**0x2C CONV_OPEN**: `u16 conv_id`. 응답 `CONV_RESET` → 최근 블록 → `HIST_DONE`.
**0x2D CONV_NEW**: `u8 mode`. 응답 `CONV_RESET{new conv_id}`.
**0x2E CONV_RESET**: `u16 conv_id, u8 reason(0 open, 1 new, 2 rewrap_caps, 3 clear)`. ROM은 로그 표시를 비운다. 입력 초안은 SRAM에 남는다.
**0x2F CONV_RENAME**: `u16 conv_id, str8 title`. 제목은 최대 24 코드포인트(G9 목록 한 줄 폭). 호스트는 제어 문자를 지우고 공백을 합친 뒤 24자로 자르며, 비면 무시한다. 대화에 `title_user` 표시를 저장해 첫 메시지 자동 제목이 덮어쓰지 않는다. 목록 순서와 `updated`는 바꾸지 않는다. 응답 `TOAST`(성공 / 없는 대화). ROM은 목록의 제목을 바로 바꿔 보여 준다.
**0x38 CONV_DELETE**: `u16 conv_id`. 호스트는 대화 파일과 기록을 지운다. 열린 대화를 지우면 남은 대화 중 가장 최근 것으로 바꾼다(`CONV_RESET{open}` → 최근 블록 → `HIST_DONE`). 남은 대화가 없으면 빈 새 대화를 만든다(`CONV_RESET{new}`). 열린 대화에서 턴이 진행 중이면 거절한다(`TOAST` Stop the agent first). 응답 `TOAST`. ROM은 보낸 뒤 `CONV_LIST_REQ`로 목록을 다시 받는다. (0x2F, 0x38은 §8 표의 빈 번호다. 0x37은 M6 KANJI_CANCEL이 쓴다.)

#### 8.8.5 에이전트 상태, 카드, 플랜, 제어

**0x40 STATUS (H→R)**: `u16 turn_id, u8 state, u16 elapsed_s, u8 step(0=모름), u8 step_total(0=모름 → 흐르는 스트립), u16 tps_x10(0=표시 안 함), u8 ctx_pct, u8 flags(b0 ctx_estimated, b1 local_model, b2 waiting_first_token, b3 paused_by_user, b4 paused_offline), str8 activity`(예: `reading src/lib.rs`).

**0x41 HEARTBEAT**: `u16 turn_id, u16 elapsed_s, u16 since_last_token_s, u8 state`. 턴 중 1초마다(ROM 클록에 맞춰 도착). `since_last_token_s ≥ 20`이면 ROM은 `still waiting on model`. 턴 중 HEARTBEAT가 300f 없으면 `Bridge not responding`(링크는 살아 있으나 앱 계층 정지).

**0x42 CARD_UPSERT**

| 타입 | 필드 | 비고 |
|---|---|---|
| u16 | card_id | |
| u16 | block_id | 앵커 블록 |
| u16 | step | |
| u8 | tool | |
| u8 | status | |
| u8 | risk | |
| u8 | flags | b0 group_card(`◆ Read 6 files`), b1 has_preview, b2 src_web(`@src`), b3 has_diff, b4 has_out, b5 outside_workspace |
| u16 | elapsed_ds | 0.1초 |
| u16 | ref_id | diff_id 또는 cmd_id |
| u8 | group_count | |
| str8 | arg | 경로/명령/URL 전체. 카드에서만 ROM이 중간 말줄임 |
| str8 | summary | 예: `142 lines · 4.1KB · 12ms`, `exit 0 · 4.2s`, `+12 −3 in 1 file`, `Denied by you` |

**0x43 CARD_PREVIEW**: `u16 card_id, u8 idx, u8 total(≤6), u8 kind(0 ctx, 1 add, 2 del, 3 plain, 4 stderr), str8 text`.
**0x44 CARD_TAIL**: `u16 card_id, u8 n(≤3), {u8 kind, str8 text}×n`. 최대 4Hz.
**0x45 PLAN_RESET**: `u16 plan_id, u8 n_items, u8 done, u8 flags(b0 paused, b1 failed), str16 goal`.
**0x46 PLAN_ITEM**: `u16 plan_id, u8 idx, u8 state(0 pending, 1 in_progress, 2 done, 3 failed, 4 skipped, 5 awaiting_approval), u8 tool_calls, u16 secs, u16 first_block_id, str8 text`.

**0x48 STOP (R→H)**: `u16 turn_id, u8 kind, u16 cmd_id`. kind: 0 stop_stream(B 30f 홀드, 부분 답변 유지), 1 interrupt_soft(B 45f, 현재 도구 후 멈춤), 2 cmd_sigint(OUT 패널 B 45f: SIGINT/CTRL_BREAK, 3초 뒤 kill), 3 cmd_kill(두 번째 홀드). cmd_id는 kind 2/3에서. 호스트 의무: 진행 요청 취소, 남은 tool call마다 `"skipped: user stopped"` 결과 삽입(히스토리 일관성), `STATUS(stopping)` → `TURN_END(stopped/interrupted)`.
**0x49 PAUSE**: `u16 turn_id, u8 pause(1)/resume(0)`.
**0x4A STEP_ACTION**: `u16 plan_id, u8 idx, u8 action(0 retry, 1 skip, 2 stop)`.

#### 8.8.6 포커스, 입력, 한자 변환

**0x30 FOCUS (R→H)**: `u8 focus(0 nav, 1 text_input, 2 osk, 3 approval, 4 viewer, 5 menu, 6 settings, 7 model_select, 8 kanji_candidates), u8 screen(0 title, 1 models, 2 chat, 3 log, 4 plan, 5 out, 6 diff, 7 detail, 8 settings, 9 offline), u8 layer, u8 flags(b0 shift, b1 caps, b2 kana_katakana, b3 composing), u16 input_len, u16 input_max(1024)`.
호스트 규칙: PC 텍스트(IME 포함)는 `focus ∈ {1, 2}`일 때만 INPUT_*로. `focus=3`이면 PC 문자 입력을 버리고 조이패드 매핑만. **APPROVAL_REQ를 보낸 순간** 호스트는 FOCUS를 기다리지 않고 스스로 approval 포커스로 전환한다.

**0x31 INPUT_COMMIT**: `u16 input_seq, u8 flags(b0 replace_compose, b1 attachment_placeholder), u16 attach_id, str8 text`. OS IME 확정 텍스트를 커서에 삽입하고 조합 표시 제거. 1KB를 넘는 붙여넣기는 Rust가 첨부로 보관하고 `[붙여넣기 3.2KB]` 자리표시와 `attach_id`만 보낸다(CHAT_SEND b4로 참조).
**0x32 INPUT_COMPOSE**: `u16 input_seq, u8 caret_byte, str8 preedit`(빈 문자열=조합 해제). ROM은 앰버 밑줄로 표시하고 버퍼에 넣지 않는다.
**0x33 KEY**: `u8 code, u8 mods(b0 shift, b1 ctrl, b2 alt), u8 repeat`. code: 0x08 BS, 0x7F DEL, 0x0D ENTER(=START 전송), 0x1B ESC, 0x09 TAB, 0x80 ←, 0x81 ↑, 0x82 →, 0x83 ↓, 0x84 PgUp, 0x85 PgDn, 0x86 Home, 0x87 End. 승인 포커스에서는 ROM이 KEY를 무시한다. **승인은 GBA 버튼으로만.**

**0x34 KANJI_QUERY (R→H)**: `u16 q_id, u8 offset, u8 max(≤9), u8 flags(b0 katakana_reading), str8 reading(히라가나), str8 context_before(≤32B, 선택)`. KANA 레이어의 변환 키로 송신. 타임아웃 30f. 응답이 없거나 `HELLO_ACK.bridge_flags.b2=0`이면 **가나 그대로 확정**(후보 창 없음).
**0x35 KANJI_CANDS**: `u16 q_id, u8 total, u8 offset, u8 n, {u8 consumed_kana, str8 cand}×n`. `consumed_kana`는 읽기 앞부분 중 변환하는 글자 수(남은 가나는 다음 질의). ROM `scripts` b11/b12에 없는 한자를 포함한 후보는 빼고 total을 줄인다.
**0x36 KANJI_PICK**: `u16 q_id, u8 cand_idx, str8 reading, str8 chosen`. 학습용, 선택.

#### 8.8.7 승인

**0x50 APPROVAL_REQ (H→R)**

| 타입 | 필드 | 비고 |
|---|---|---|
| u32 | req_id | 0이 아닌 일회용 난수 |
| u8×8 | content_hash | SHA-256 앞 8바이트. 정규화 JSON `{tool, args, cwd, workspace_root, diff_bytes}` |
| u8 | kind | 0 edit, 1 write, 2 run, 3 fetch, 4 read_sensitive |
| u8 | risk | 1~3 |
| u8 | flags | b0 always_allowed(R 홀드 가능), b1 outside_workspace, b2 src_web, b3 must_view_full, b4 hold_required(HIGH: A 30f) |
| u8 | queue_pos | 1부터 |
| u8 | queue_len | |
| u16 | card_id | |
| u16 | view_ref | diff_id 또는 전문 텍스트 id(SELECT로 열기) |
| u8 | n_parts | 뒤따를 APPROVAL_PART 수 |
| str8 | title | 예: `Edit this file?` |
| str8 | scope | R 홀드 시 추가될 범위, 예: `edit src/**` (b0=0이면 빈 문자열) |

**0x51 APPROVAL_PART**: `u32 req_id, u8 idx, u8 field(0 target, 1 preview_line, 2 fact, 3 risk_reason), u8 kind(preview: 0 ctx, 1 add, 2 del, 3 cmd), str16 text`. target(전체 경로·URL)은 **자르지 않는다**. ROM은 `n_parts`개를 모두 받아야 시트를 연다(그 전에는 카드에 `wait`).

**`shown_crc32`**: CRC-32/ISO-HDLC(poly 0x04C11DB7 반사, init 0xFFFFFFFF, xorout 0xFFFFFFFF, check("123456789") = 0xCBF43926)를 **APPROVAL_REQ 페이로드 + APPROVAL_PART 페이로드들(idx 순)을 이어 붙인 바이트**에 대해 계산.

**0x52 APPROVAL_DECISION (R→H)**

| 타입 | 필드 | 비고 |
|---|---|---|
| u32 | req_id | |
| u8×8 | content_hash | 받은 값 그대로 |
| u32 | shown_crc32 | |
| u8 | decision | 0 deny, 1 allow_once, 2 allow_session |
| u8 | flags | b0 viewed_full, b1 from_diff_view, b2 auto_deny_link_loss(로컬 기록용) |
| u16 | hold_frames | A 또는 R 홀드 길이 |
| u16 | frames_since_open | 시트 열린 뒤 경과 프레임 |

버튼 매핑(ROM): A = allow_once, B = deny(언제나 즉시), R 홀드 = allow_session(`always_allowed=1`일 때만), risk 3은 A 30f 홀드이고 allow_session 없음.

**0x53 APPROVAL_RESULT**: `u32 req_id, u8 result(0 accepted, 1 unknown_or_used, 2 hash_mismatch, 3 crc_mismatch, 4 policy_refused, 5 too_early, 6 cancelled), str8 note`. 1~5면 ROM은 시트를 `Not applied — request changed`로 닫고 카드는 호스트가 갱신.
**0x54 APPROVAL_CANCEL**: `u32 req_id, u8 reason(0 agent_stopped, 1 superseded, 2 file_changed, 3 session_reset)`.
**0x55 APPROVAL_ASK_WHY**: `u32 req_id`. 호스트는 모델에 질문을 주입하고 답을 로그에 스트리밍. 승인 대기는 유지.

#### 8.8.8 뷰어
**0x60 VIEW_OPEN**: `u8 view_id(ROM 부여, 1..15), u8 kind(0 diff, 1 tool_detail, 2 approval_full_text, 3 out_history, 4 file_preview), u16 ref_id, u8 flags(b0 soft_wrap)`.
**0x61 VIEW_INFO**: `u8 view_id, u16 total_rows, u8 n_hunks, u8 n_files, u16 add, u16 del, u8 flags(b0 too_large → 'review on desktop', b1 new_file, b2 deleted_file), u16 hunk_row[n_hunks](≤32), str8 title`.
**0x62 PAGE_REQ**: `u8 view_id, u16 row_off, u8 rows(≤26)`. ROM은 2뷰포트 캐시, 미도착 행은 `–`. 타임아웃 60f, 2회 재시도.
**0x63 DIFF_ROWS**: `u8 view_id, u16 first_row, u8 n, {u8 kind(0 ctx, 1 add, 2 del, 3 hunk_hdr, 4 file_hdr), u16 old_ln, u16 new_ln, u8 flags(b0 truncated_right, b1 wrapped_cont), str8 text}×n`.
**0x64 TEXT_ROWS**: `u8 view_id, u16 first_row, u8 n, {u8 kind(0 plain, 1 key, 2 value, 3 stderr, 4 dim), u8 flags, str8 text}×n`.
**0x65 VIEW_CLOSE**: `u8 view_id`. 닫힌 뒤 늦게 온 행은 ACK하고 폐기.
**0x66 SEND_TO_DESKTOP**: `u8 kind, u16 ref_id`.

#### 8.8.9 명령 출력 (OUT 패널)
**0x68 OUT_BEGIN**: `u16 cmd_id, u16 card_id, u32 started_unix, str16 command`.
**0x69 OUT_LINES**: `u16 cmd_id, u32 first_line_no, u8 n, {u8 tag(0 normal, 1 dim, 2 ok, 3 err; b7 stderr), str8 text}×n`. 46열 초과는 ROM이 `↳`로 하드랩. ANSI는 Rust가 태그로 매핑.
**0x6A OUT_SKIP**: `u16 cmd_id, u32 after_line_no, u32 skipped` → `… 340 lines skipped (full log on desktop)`.
**0x6B OUT_EXIT**: `u16 cmd_id, i32 exit_code, u32 duration_ds, u8 flags(b0 killed, b1 timeout, b2 interrupted)`.
200줄 링보다 앞의 출력은 `VIEW_OPEN(kind 3, ref=cmd_id)` + `PAGE_REQ` → `TEXT_ROWS`.

#### 8.8.10 오류, 토스트
**0x70 ERROR**: `u16 err_id, u8 code, u8 severity(0 inline 카드, 1 blocking 시트, 2 fatal 시트), u16 turn_id, u8 actions, u8 retry_n, u8 retry_max, str8 source, str8 text, str16 detail`.
- code: 0x01 TIMEOUT(첫 토큰 없이 30초), 0x02 STALL(15초 정지), 0x03 CTX_FULL, 0x04 AUTH, 0x05 RATE, 0x06 TOOL_FORMAT, 0x07 NO_MODEL, 0x08 PROVIDER, 0x09 BRIDGE, 0x0A NO_WORKSPACE, 0x0B SANDBOX, 0x0C PROTO_VER, 0x0D BUSY, 0x0E NETWORK.
- actions 비트: b0 retry, b1 switch_model, b2 summarize_continue, b3 continue_without_tools, b4 reconnect, b5 open_desktop_settings, b6 dismiss.
- `source` 예: `oMLX :8000`(키는 일부도 금지). `detail`은 Rust redact를 거친 모노 기술 정보.

**0x71 ERROR_ACTION**: `u16 err_id, u8 action(비트 번호)`. 재시도는 같은 요청 id로. **승인된 부수효과는 새 승인 없이 재실행하지 않는다.**
**0x72 TOAST**: `u8 kind(0 info, 1 ok, 2 warn), u8 ttl_frames_div4, str8 text`(예: `Reconnected`, `Auto-allow: edit in src/**`).

#### 8.8.11 ROM 쪽 요청 타임아웃

| 요청 | 타임아웃 | 폴백 |
|---|---|---|
| MODEL_LIST_REQ | 120f, 1회 재시도 | `Bridge busy` + `A retry` |
| HIST_REQ / PAGE_REQ | 60f, 2회 재시도 | `–` 유지, `B back` |
| KANJI_QUERY | 30f | 가나로 확정 |
| CHAT_SEND → CHAT_ACCEPT | 180f | `◌` 유지, 재연결 때 재전송 |
| APPROVAL_DECISION → RESULT | 120f | 같은 결정 재전송(멱등. 호스트는 처리한 req_id에 같은 RESULT 재송신) |
| ECHO | 300f | 실패 표시 |

### 8.9 시퀀스 예시
표기: 워드 `[KIND MORE WSEQ SOP N | P0 P1 P2]`, `D`=DATA, `L`=LINK, `∅`=NULL, `f`=ROM 프레임.

#### 8.9.1 부팅 핸드셰이크 (에뮬레이터, 256kHz)
```
f0    ROM 부팅: REG_RCNT=0x0000, REG_SIOCNT=0x5001, IE|=SERIAL|TIMER3, epoch=0x3C71
      NO_DEVICE → 프로브 워드 ∅
      드라이버: attached → SI=0, RX 링 비어 있음 → RX=0x00000000(∅)
      ROM: 유효 KIND=00 → HELLO_WAIT
f1    ROM TX: HELLO(SEQ=0, LEN=48+1+9=58) = 7+58+2 = 67B → 23 DATA 워드
      kick → ROM→H: [D M=1 w0 SOP N3 | A5 01 00] [D M=1 w1 N3 | 3A 00 01] ... (23워드, 약 2.8ms)
      H→R: ∅ ∅ ∅ ...   (JS가 아직 TX 링을 비우지 않음)
      ↳ JS 펌프 → Tauri invoke → Rust 파서: HELLO OK, CRC OK
      Rust: 새 epoch → host_session=0x9A01F2C4, 링크 SEQ 리셋
            응답 큐: L STATUS{ack=0, limit=8192}, HELLO_ACK(SEQ=0),
                     SETTINGS_STATE(SEQ=1), STATUS(SEQ=2, idle)  → JS가 RX 링에 ≤128워드 채움
f2    ROM: POLL_MIN 4워드 중 호스트 MORE=1 → 계속
      H→R: [L w0 STATUS | 00 00 20] [D M=1 w1 SOP N3 | A5 02 00] ...
      ROM 메인: HELLO_ACK → SESSION, host_session SRAM 저장, 상태 바 `● link`
      ROM→H: [L STATUS | ack=2, limit=consumed+free]
f3~   ROM: MODEL_LIST_REQ(SEQ=1, offset 0, count 16) → H: MODEL_ITEM ×n, MODEL_LIST_END
      유휴: 프레임마다 ROM 4워드(첫 워드 L STATUS), 호스트는 ∅ 또는 L STATUS
```

#### 8.9.2 스트리밍 채팅 답변
```
f100  START → ROM: 입력 확정, 사용자 턴 로컬 표시, `Sent`
      ROM→H: CHAT_SEND(SEQ=7){msg_id=41, conv=3, part 0, last, "이 함수 왜 이렇게 느려?"}
             = 7+8+33+2 = 50B → 17워드 (같은 프레임, 약 2ms)
f101  H→R: L STATUS{ack=7}  (ROM 재전송 큐에서 SEQ 7 해제)
      CHAT_ACCEPT(SEQ=31){41, ok, turn=9, user_block=120}
      BLOCK_BEGIN(SEQ=32){120, user, replaces_local_echo}
      LINE_PUT(SEQ=33){120, 0, USER, "이 함수 왜 이렇게 느려?"}
      STATUS(SEQ=34){turn 9, thinking, waiting_first_token}      → 상태 칩 `think ◐`
f160  HEARTBEAT 1초 간격
f165  BLOCK_BEGIN(SEQ=35){121, model, typewriter}
      STREAM_APPEND(SEQ=36){121, line 0, off 0, "parse()가 루프마다 Vec을 새로 "}
f168  STREAM_APPEND(SEQ=37){121, line 0, off 41, "만들어서", line_complete}
      ↳ Rust는 "그래."를 보류하다 다음 줄 폭을 계산한 뒤 line 1로 보냄
f171  STREAM_APPEND(SEQ=38){121, line 1, off 0, "그래. 밖으로 빼면 "} ...
      STATUS{streaming, tps_x10=240} → `24t/s`
      ROM: 글리프 20개/f 예산 안 타자기, VRAM 반영은 VBlank 섀도우 경로
      링크 부하 ≈ 60B/50ms ≈ 1.2KB/s → 프레임당 약 7워드
f420  BLOCK_END{121, 6 lines}, TURN_END{9, complete, 312 tok, ctx 7%}, STATUS{idle}
(중지) f300 B 30f 홀드 → STOP(P1){turn 9, stop_stream}
      H: 요청 취소 → BLOCK_END{121, stopped} → TURN_END{stopped}. ROM `◼ stopped`, 받은 줄 유지
```

#### 8.9.3 승인 왕복 (edit, risk 1)
```
H→R: CARD_UPSERT{card 17, edit, wait, risk 1, ref diff_id=5, "src/parser/lib.rs", "+12 −3 in 1 file"}
     APPROVAL_REQ(P1){req=0x5E21A90C, hash, edit, risk 1, always_allowed, 1/1, card 17,
                      view_ref 5, n_parts 6, "Edit this file?", scope "edit src/**"}
     APPROVAL_PART ×6 (target 전체 경로, preview 4줄, facts "+12 −3 · 2 hunks · in workspace · net: no")
     (호스트: REQ 송신 순간 approval 포커스로 전환, 에이전트 프로세스 Job 일시정지, 주입 키 무시)
ROM: PART 6개 수신 → L STATUS ack → shown_crc32 계산
     시트 등장 6f, 잠금 18f(열릴 때 눌려 있던 A는 배출), 칩 `wait`, LED 앰버
ROM→H: FOCUS{approval, log}
(선택) SELECT → VIEW_OPEN{2, diff, 5} → VIEW_INFO → PAGE_REQ{0, 26} → DIFF_ROWS…; B로 복귀 시 같은 잠금 규칙
A(잠금 해제 후 새로 누름):
ROM→H: APPROVAL_DECISION{0x5E21A90C, hash, shown_crc32, allow_once, viewed_full, hold 0, frames_since_open 64}
H 검증: req_id 미사용? hash = 현재 파일·인자로 재계산한 값? crc32 일치?
        frames_since_open ≥ 18 이고 REQ ACK 후 ≥ 18틱? → APPROVAL_RESULT{accepted}
H→R: CARD_UPSERT{17, running} → (편집) → CARD_UPSERT{17, ok, "+12 −3 in 1 file"}, PLAN_ITEM{3, done}
(거부) B 즉시 → DECISION{deny} → RESULT{accepted} → CARD{denied, "Denied by you"}
(불일치) 승인 사이 파일 변경 → RESULT{hash_mismatch} → APPROVAL_CANCEL → 새 req_id로 재요청
```

#### 8.9.4 링크 끊김과 재동기화
**(a) 잡음: CRC 실패 → NAK → Go-back-N**
```
H→R: STREAM_APPEND SEQ 50, 51(비트 반전), 52 ...
ROM: 51 CRC 실패 → 폐기 → L NAK{51, crc} (다음 워드로 즉시)
     52 도착 → expect 51이므로 폐기
H:   51부터 재전송 → ROM ack 51, 52 … (UI 변화 없음)
```
**(b) 호스트 정지(JS GC 1.5초)**
```
ROM: 호스트 워드 전부 ∅. 프레임마다 POLL_MIN 4워드 계속(교착 없음)
     미확인 패킷 → 20f마다 재전송. 드라이버 TX 링(65536워드)이 흡수
     60f 비-NULL 없음 → L PING{nonce}
H 재개: TX 링 소진 → WSEQ 검사 OK, 중복 SEQ는 ACK만 → PONG, STATUS
ROM: T_SILENT(300f) 이전 회복 → UI 변화 없음(최대 `still waiting`)
```
**(c) 케이블 분리/재삽입(어댑터) 또는 로드 스테이트(에뮬레이터)**
```
f900  SI=1, RX=0xFFFFFFFF
      ROM: SI 재시도 실패 → 버스트 종료. 60f 뒤 강제 NULL 프로브 → 0xFFFFFFFF ×8
f968  ROM: NO_DEVICE → `○`, 배너 `Bridge offline. Messages wait here.`
      승인 시트 닫고 카드 `Denied (link lost)`, 에이전트 UI `paused`
H:    2초 무워드 → LINK_LOST: 대기 승인 거부, 에이전트는 현재 도구 후 일시정지
f1000 오프라인 전송 → CHAT_SEND msg_id 42 큐, `◌`
f1200 재연결: HELLO(epoch 0x3C71, resume_session=0x9A01F2C4, last_msg_id=42)
H:    같은 epoch → HELLO_ACK{resume_result=1}(SEQ 리셋)
      STATE_SYNC{conv 3, turn 9, paused, last_msg_id_accepted=41, agent_paused_by_offline|approvals_were_cancelled}
      BLOCK_END{121, interrupted}, TOAST "Reconnected"
ROM:  msg 42 재전송 → CHAT_ACCEPT → `◌` 제거. PLAN `paused: bridge offline` → SELECT로 재개(PAUSE resume)
      같은 편집이 아직 필요하면 새 req_id로 APPROVAL_REQ
```
**(d) 명시적 RESYNC(어댑터가 워드를 연속으로 잃음)**
```
ROM: T_RTO 5회 연속 → RESYNC
ROM→H: L SYNC{0x77A0, phase 0} ×4. 재조립 비움, TX 되감기
H:   재조립 비움, TX 되감기 → L SYNC{0x77A0, phase 1}, L STATUS{ack=88, limit}
ROM: nonce 일치 → SESSION. 89부터 재전송(SEQ 유지, 이미 받은 것은 중복 처리)
     60f × 3회 실패 → LINK_LOST → (c)와 같은 재-HELLO
```

### 8.10 교착 불가 분석

| # | 잠재 교착 | 일어나지 않는 이유 |
|---|---|---|
| 1 | 호스트에 보낼 것이 있는데 ROM이 클록하지 않음 | 클록은 **VBlank ISR**이 시작하고 시리얼 ISR이 체이닝한다. 메인 루프 상태와 무관하게 세션 중 프레임마다 최소 `POLL_MIN=4`워드. 화면 코드에 `link_poll()` 의무가 없다 |
| 2 | ROM RX 링이 차서 크레딧 0 → 호스트가 ACK·PONG을 못 보냄 | ACK, 크레딧, PONG, SYNC는 크레딧을 쓰지 않는 **LINK 워드** |
| 3 | ROM 메인 루프가 RX 링을 비우지 않음 | 매 프레임 비우기 의무(§8.5.3). 못 받는 패킷은 ACK 후 폐기 또는 NAK(busy). 앱 버퍼는 덮어쓰는 링. 대량 데이터는 **ROM이 요청한 만큼만** 온다 |
| 4 | 서로의 ACK를 기다리며 윈도가 가득 참 | 누적 ACK가 LINK STATUS로 매 프레임 최소 1회, 데이터와 독립 |
| 5 | ROM이 응답을 기다리며 UI를 멈춤 | 모든 요청에 프레임 타임아웃과 폴백(§8.8.11). 승인 시트는 사용자 타임아웃이 없지만 링크 분실 시 양쪽이 거부로 닫는다 |
| 6 | 호스트(JS/Rust)가 느리거나 멈춤 | ROM은 NULL을 받으며 계속 클록. ROM 워드는 드라이버 TX 링(65536워드)에 쌓이고 넘치면 버려지되 재전송으로 복구. 5초 후 UI가 알린다 |
| 7 | 슬레이브가 SI를 계속 High로 유지 | 워드당 재시도 16회, 60f 뒤 강제 NULL 프로브, 0xFFFFFFFF 8연속이면 NO_DEVICE. 영구 대기 없음 |
| 8 | 외부 클록 오설정 등으로 완료 IRQ가 오지 않음 | `T_WORD_WD = 2f` 워치독이 SIO 재초기화. 에뮬레이터 드라이버도 외부 클록 전송은 완료하지 않으므로(실기와 동일) 이 경로가 데스크톱에서 먼저 드러난다 |
| 9 | 재전송·RESYNC 무한 반복 | RESYNC 3회 실패 → LINK_LOST → 재-HELLO(SEQ 리셋). 재-HELLO는 무한 재시도하되 UI는 오프라인 모드로 사용 가능 |
| 10 | 메시지 수준 순환 대기 | 호스트는 APPROVAL_REQ 송신 순간 스스로 approval 포커스로 전환하고 FOCUS를 기다리지 않는다. 모든 요청/응답 쌍은 "요청하는 쪽만 기다린다" |

### 8.11 승인 무결성과 링크 보안 규칙
1. **승인 입력 경로는 ROM 패킷 하나뿐이다.** 데스크톱 UI에는 허용 버튼이 없다. Rust는 APPROVAL_DECISION이 다음을 모두 만족할 때만 받는다.
   - 발급했고 아직 쓰지 않은 `req_id`.
   - `content_hash`가 실행 직전 재계산 값과 같다(TOCTOU 방지).
   - `shown_crc32`가 Rust가 보낸 REQ+PART 바이트의 CRC와 같다(화면에 보인 것 = 승인 대상).
   - REQ가 ROM에 ACK된 뒤 **18틱 이상**, `frames_since_open ≥ 18`.
   - risk 3이면 `hold_frames ≥ 30`이고 `allow_session`이 아님.
   - `allow_session`은 `always_allowed=1` 요청에만.
2. ROM 값(hold_frames 등)은 UX 보조다. **정책은 Rust가 독립 집행한다**(경로 정규화, 심링크·하드링크 탈출 검사, 하드 denylist, 보호 경로, PowerShell AST 분류).
3. 승인 대기 중에는 에이전트가 띄운 Job의 프로세스를 일시정지한다. 조이패드 매핑에는 실제 키보드 이벤트만 쓴다(`LLKHF_INJECTED` 거부, `e.repeat` 무시, blur 시 모든 패드 해제).
4. 링크가 끊기거나 epoch가 바뀌면 대기 승인은 **거부**. 재연결해도 되살리지 않는다.
5. 링크로 나가는 모든 문자열은 Rust `redact`를 거친다(`sk-…`, `sk-ant-…`, `AIza…`, `ghp_…`, `AKIA…`, PEM, 키 원문). ERROR.detail, OUT_LINES, CARD_PREVIEW 포함.
6. 텍스트로 구조를 위조할 수 없다. 승인 시트·박스·탭·상태 칩은 TYPE과 role로만 그린다. 마크다운 헤딩은 반전 크롬 스타일을 쓰지 않는다.

### 8.12 구현 모듈과 테스트

| 위치 | 내용 |
|---|---|
| `rom/src/link/backend.h` | `lba_link_backend { init, set_clock, kick, si_ready }` |
| `rom/src/link/spi32_raw.c` / `spi32_linkspi.cpp` | §8.3.1의 두 구현. 후자는 `third_party/gba-link-connection/lib/c_bindings/C_LinkSPI.cpp`와 함께 C++로 빌드 |
| `rom/src/link/word.c` (IWRAM ARM) | 시리얼 ISR, TM3 재시도 ISR, RX/TX 워드 링, LINK 워드 처리 |
| `rom/src/link/packet.c` | 재조립, CRC16, SEQ/ACK, 재전송, RESYNC, 우선순위 큐 |
| `rom/src/link/session.c` | 상태 기계, HELLO, 오프라인 큐 |
| `bridge/src/protocol/` | 같은 계층의 Rust 구현, 메시지 serde(수작업 LE 인코더). 퍼저 대상 |
| `bridge/src/transport/{emu,serial}.rs` | `LinkTransport` 구현(§9.6) |
| `third_party/mgba/src/platform/wasm/llm-sio.c` | §9.3~9.5 (MPL-2.0) |

테스트
- **Rust 퍼저**(cargo-fuzz): 워드 스트림에 무작위 비트 반전, 워드 삭제·중복, `0xFFFFFFFF` 버스트. 불변식: 앱 전달 패킷이 정확히 한 번, 순서대로, 패닉 없음.
- **교차 시험**: ROM 패킷 계층 C 코드를 호스트용으로 컴파일해 Rust 구현과 맞물려 같은 픽스처로 돌린다.
- **mGBA 시험 프로필**(§9.5) 전부 E2E. 합격: `slow-slave`에서 스트리밍 ≥ 2KB/s, `stale`·`noisy`에서 화면이 골든과 동일, `unplug` → 오프라인 UI → 재연결 후 큐 메시지 정확히 1회.
- **타이밍 회귀**: 드라이버 계측으로 "start→IRQ 사이클 = 2048(256kHz) / 256(2MHz)" 단언.
- 헤드리스 골든 테스트의 메일박스 주입(`-DTEST_MAILBOX`)은 **링크 계층 테스트에 쓰지 않는다**(링크는 반드시 SIO 경로).

### 8.13 미결 및 확인 항목
1. NORMAL_32 비트 순서(MSB 우선)와 SPI mode 3 대응을 GBATEK·LinkSPI 문서로 확인하고 와이어 바이트 순서(§8.4.1)를 고정한다.
2. LinkSPI가 실제로 SIOCNT에 쓰는 값, 그리고 LinkSPI의 ISR(비동기 API `transferAsync`/`getAsyncState`)과 우리 ISR 체이닝·TM3 재시도의 공존 가능성. 안 되면 `spi32_raw`가 기본.
3. 포크의 SI 비트 제어 방법(§9.3 `writeSIOCNT` 반환값 외에 완료 후 시간차 SI 변경이 가능한지)과 정확한 `handlesMode` 시그니처를 포크 커밋에서 확인.
4. ISR 비용 실측(워드당 µs) → `BURST_MAX`(64/192) 확정.
5. 한자 변환 사전 출처·라이선스(SKK 계열, Mozc 데이터 등)와 Rust 엔진.
6. 오프라인 큐, `msg_id`/`host_session`의 SRAM 레이아웃과 체크섬.
7. `content_hash` 정규화 JSON 정의(edit의 diff 바이트 범위, CRLF/BOM 처리).
8. 2MHz의 실케이블·RP2040 검증은 v1 범위 밖. 에뮬레이터에서만 시험.

---

## 9. 에뮬레이터 통합

### 9.1 코어 소스와 포크 정책
- 업스트림 mgba-emu/mgba master의 `src/platform`에는 wasm 디렉터리가 없다(3ds, libretro, qt, sdl, … 만 있음).
- **thenick775/mgba `feature/wasm`**(MPL-2.0)를 쓴다. 서브모듈 `third_party/mgba`가 커밋 `86d7481`에 고정돼 있다. 포트는 `src/platform/wasm/`(main.c, main.h, memory.c, mgba.d.ts, mgba.wrapper.js, pre.js, CMakeLists.txt, docker/Dockerfile).
- SIO는 0.11-dev `GBASIODriver` API를 쓴다. 포크의 `include/mgba/gba/interface.h`는 업스트림 master와 같은 17개 멤버를 갖는다(API 수준 동일 확인, `sio.c` 바이트 비교는 미확인).
- 우리 수정(`llm-sio.c`, main.c 내보내기, CMake 소스 추가, `mgba.d.ts`/wrapper 확장)은 **우리 공개 포크의 브랜치**(`llm-boy/wasm-sio`)에 커밋하고 서브모듈이 그 커밋을 가리키게 한다.
- `@thenick775/mgba-wasm` 2.7.1(npm, 약 2.3MB unpacked, MPL-2.0)은 `linkLocal*` 락스텝만 노출하고 커스텀 SIO 훅이 없다. **1일차 스모크(베젤, 캔버스, COOP/COEP 확인)에만** 쓴다.

### 9.2 WASM 빌드
**기본 경로(포크 README 그대로, Docker)**
```
cd third_party/mgba/src/platform/wasm
npm run build:image && npm run build
```
- `build:image`는 `docker/Dockerfile`로 이미지를 만든다: `FROM emscripten/emsdk:6.0.5` → `embuilder build sdl2-mt` → `emcmake cmake` → `make install DESTDIR=install`. `build`가 그 이미지로 빌드한다.
- 산출물: 포크의 `build-wasm/wasm/` 아래 `mgba.js`, `mgba.wasm`, `mgba.data`, `mgba.wrapper.js`, `mgba.d.ts`. `scripts/build-wasm.ps1`이 이를 `app/public/mgba/`로 복사하고 커밋 해시를 `app/public/mgba/VERSION`에 적는다.
- 링크 플래그(포크 CMakeLists, 확인됨): `-pthread`, `PTHREAD_POOL_SIZE=5`, `USE_SDL=2`, `INITIAL_MEMORY=256mb`, `MODULARIZE`, `EXPORT_ES6`, `ENVIRONMENT=web,worker`, `ALLOW_TABLE_GROWTH`, `MIN_WEBGL_VERSION=2`/`MAX_WEBGL_VERSION=2`, `EXPORTED_RUNTIME_METHODS=FS,cwrap,addFunction,removeFunction`. 우리 패치는 `EXPORTED_FUNCTIONS`에 `_llmSio*`를 추가한다(또는 `EMSCRIPTEN_KEEPALIVE`).
- 사내망 주의: `emscripten/emsdk:6.0.5` 이미지는 이미 받아 두었다. 그러나 `embuilder build sdl2-mt`는 빌드 중 emscripten-ports(GitHub)에서 SDL2 소스를 내려받는다. 막히면 포트 아카이브를 미리 받아 `EM_PORTS`/로컬 캐시 볼륨으로 넣는다.
- Windows 호스트에서 npm 스크립트가 POSIX 셸 문법(`$PWD` 등)을 쓰면 Git Bash에서 실행하거나 `docker build`/`docker run`을 `scripts/build-wasm.ps1`에서 직접 호출한다.
- **대안 1**: 공개 `mgba/wasm` Docker 이미지(최신 emcc, 버전 고정 안 됨). 재현성 때문에 기본으로 쓰지 않는다.
- **대안 2(네이티브 Windows)**: emsdk 6.0.5 + Ninja, `emcmake cmake -G Ninja …`. 커스텀 타깃 `clean_ds_store`의 POSIX `find …/shaders -name ".DS_Store" -delete`를 패치로 제거해야 한다.

### 9.3 `llm-sio` 드라이버 (`src/platform/wasm/llm-sio.c`)

**API (업스트림 master `interface.h` 기준)**: `struct GBASIODriver`의 멤버는 `p, init, deinit, reset, driverId, loadState, saveState, setMode, handlesMode, connectedDevices, deviceId, writeSIOCNT, writeRCNT, start, finishMultiplayer, finishNormal8, finishNormal32`. 확인된 시그니처:
```c
bool     (*start)(struct GBASIODriver* driver);
uint32_t (*finishNormal32)(struct GBASIODriver* driver);
uint16_t (*writeSIOCNT)(struct GBASIODriver* driver, uint16_t value);  // 반드시 (수정한) 값을 반환
int      (*connectedDevices)(struct GBASIODriver* driver);
```

**구조**
```c
struct LlmSioDriver {
    struct GBASIODriver d;
    struct LlmRing* tx;      // ROM이 보낸 워드 (65536워드)
    struct LlmRing* rx;      // ROM이 받을 워드 (4096워드, 선행 깊이 ≤128)
    uint32_t txLatch, pendingRx;
    bool attached;
    uint8_t profile;         // §9.5
    struct LlmSioStats stats; // words, overrun, underrun, startCycle, lastLatency
};
struct LlmRing { uint32_t head, tail, cap, overrun; uint32_t data[]; }; // SPSC, Atomics
```

**멤버 동작**

| 멤버 | 동작 |
|---|---|
| `init`/`deinit`/`reset` | 링 초기화, `pendingRx=0`, 통계 리셋 |
| `handlesMode` | `NORMAL_32`, `NORMAL_8` → true. MULTI/UART/GPIO/JOY → false |
| `connectedDevices` | attached면 1, 아니면 0 |
| `writeSIOCNT` | 받은 값에서 bit2(SI)를 attached면 0, 분리면 1로 고쳐 **반환** |
| `writeRCNT` | NULL(기본 동작) |
| `start` | (1) `SIODATA32_LO/HI`에서 TX 워드를 `txLatch`로 래치. (2) **이 시점에** RX 링에서 하나 꺼내 `pendingRx`(비었으면 `0x00000000`, 분리면 `0xFFFFFFFF`). (3) 내부 클록이면 `true` 반환. (4) 외부 클록(SIOCNT bit0=0)이면 완료되지 않아야 한다(§9.4 #8, 구현 방법은 §9.12 #1) |
| `finishNormal32` | `txLatch`를 TX 링에 push(가득 차면 버리고 `overrun++`), `pendingRx` 반환 |
| `finishNormal8` | `0xFF` 반환(장치 없음처럼). NORMAL_8은 프로토콜에서 쓰지 않는다 |
| `finishMultiplayer` | NULL |
| `driverId`/`loadState`/`saveState` | 0 / NULL / NULL. 세이브 스테이트에 드라이버 상태를 넣지 않는다(§9.6) |
| `setMode`/`deviceId` | NULL |

- `start()`가 `true`를 반환하면 mGBA `_startTransfer`가 `mTimingSchedule(..., completeEvent, GBASIOTransferCycles(mode, siocnt, connected))`로 완료를 예약한다. NORMAL_32는 `32 × 16777216 / (256×1024) = 2048` 사이클(122µs), 2MHz는 256 사이클(15.3µs). `_sioFinish`가 `finishNormal32`를 부르고 `GBASIONormal32FinishTransfer`가 SIOCNT bit14에 따라 IRQ를 올린다. `false`를 반환하면 드라이버가 완료를 직접 처리해야 하므로 **쓰지 않는다**.
- 외부 클록(슬레이브 모드) 전송은 실기처럼 완료되지 않아야 한다. 구현 방법(`start`에서 예약을 막는 방법)은 포크 `sio.c`에서 확인한다(§9.12 #1). 이 경로는 ROM `T_WORD_WD` 워치독 시험에 쓴다.
- 연결: `EMSCRIPTEN_KEEPALIVE int llmSioAttach(void)`가 `core->setPeripheral(core, mPERIPH_GBA_LINK_PORT /* 0x1001 */, &drv.d)`를 호출한다(`_GBACoreSetPeripheral` → `GBASIOSetDriver`). 추가 내보내기: `llmSioDetach()`, `llmSioSetAttached(int)`, `llmSioTxRingPtr()`, `llmSioRxRingPtr()`, `llmSioStatsPtr()`, `llmSioSetProfile(int id, int seed)`. `mgba.d.ts`와 `mgba.wrapper.js`에 같은 이름을 추가한다.
- 드라이버가 붙어 있는 동안 `linkLocal*`은 쓰지 않는다(같은 주변장치 슬롯).

### 9.4 타이밍 계약과 금지 사항 (RP2040도 같은 계약)
1. **0사이클 완료 금지**: `start()`에서 동기 완료하거나 사이클 수를 줄이지 않는다.
2. **조기 노출 금지**: `start()` 이후 RX 링에 들어온 워드는 **다음** `start()`에서만 보인다(실제 슬레이브가 클록 전에 시프트 레지스터를 장전하는 것과 같다).
3. **GBA 메모리 직접 주입 금지**: 드라이버와 JS는 EWRAM/IWRAM에 쓰지 않는다. 메일박스 주입(`-DTEST_MAILBOX`)은 헤드리스 골든 테스트 빌드에서만.
4. **IRQ 직접 발생 금지**: 완료 IRQ는 mGBA 코어의 SIO 이벤트만 올린다.
5. **에뮬 스레드 블로킹 금지**: 전송마다 동기식 `MAIN_THREAD_EM_ASM`을 호출하지 않는다(에뮬 pthread가 막힘). TX 링이 차도 기다리지 않고 버린 뒤 `overrun++`(WSEQ와 재전송으로 복구).
6. **RX 선행 깊이 ≤ 128워드**(약 2프레임): 긴급 패킷(승인, STOP 응답)이 대량 데이터 뒤에 오래 갇히지 않게 한다. 우선순위는 Rust 큐에서 정한다.
7. 분리 상태: `connectedDevices=0`, SI=1, RX=`0xFFFFFFFF`.
8. 외부 클록 전송은 완료하지 않는다(실기 동일).
- **에뮬레이션 사이클이 시간의 기준이다.** JS·Rust가 느려도 ROM에는 NULL이 갈 뿐이고, 에뮬레이션은 사이클 정확도를 유지한다.

### 9.5 시험 프로필 (실기 내성 검증, 기본 OFF)

| 프로필 | 주입 |
|---|---|
| `rp2040` | 완료 후 SI High 2µs(재장전 시간) |
| `slow-slave` | 완료 후 SI High 0~200µs 무작위 |
| `noisy` | RX 워드 비트 반전 확률 10^-4 |
| `stale` | 1/500 확률로 직전 RX 워드 재송신(재장전 실패 → WSEQ 중복) |
| `unplug` | N프레임 동안 `0xFFFFFFFF` + SI High |
| `host-stall` | JS 펌프를 0.5~3초 정지(GC, 탭 비활성 흉내) |

시간차 SI 변경(`rp2040`, `slow-slave`)은 `mTimingSchedule`로 드라이버 자체 이벤트를 예약해 SIOCNT의 SI 비트를 바꾸는 방식으로 구현한다(가능 여부는 §9.12 #1). 시드 고정으로 재현 가능하게 한다.

### 9.6 JS 펌프, Rust 트랜스포트, 일시정지/세이브 상태

**JS 펌프** (`app/src/link/pump.ts`, 메인 스레드)
- 매 rAF(또는 `Atomics.waitAsync`로 TX head 변화 대기)에 1회:
  1. `HEAPU32` 뷰로 TX 링을 비운다(메모리 증가로 `buffer`가 바뀌었으면 뷰를 다시 만든다).
  2. `room = 128 − rxDepth`를 계산한다.
  3. `invoke('link_pump', body)` 하나로 왕복한다. 요청 본문은 raw 바이트 `[u32 room][u32 tx_words...]`(Tauri v2 raw `InvokeBody`, `Uint8Array`), 응답은 raw 바이트 `[u32 rx_words...]`(최대 room개).
  4. 받은 워드를 RX 링에 push.
- 왕복이 진행 중이면 다음 rAF에서 겹쳐 보내지 않는다(한 번에 하나). 호스트 이벤트를 프런트로 알리는 용도(상태 패널 등)에는 별도 Tauri `Channel`을 쓴다.
- 워드는 u32 LE로 전달하고 Rust가 와이어 순서(헤더 바이트 먼저)로 해석한다.

**Rust 트랜스포트**
```rust
trait LinkTransport: Send {
    fn push_rx_words(&mut self, w: &[u32]) -> usize;   // ROM이 받을 워드(선행 깊이 제한 준수)
    fn pull_tx_words(&mut self, out: &mut Vec<u32>);   // ROM이 보낸 워드
    fn attached(&self) -> bool;
    fn kind(&self) -> TransportKind;                    // Emulator | UsbAdapter
}
```
- `EmuHook`(`bridge/src/transport/emu.rs`): `link_pump` 커맨드가 TX 워드를 프로토콜 엔진에 넣고, 엔진 큐에서 room만큼 워드를 꺼내 응답한다. 틱(§8.5.6)은 수신 ROM STATUS 수로 센다.
- `SerialPort`(`serial.rs`, v1 범위 밖): RP2040 PIO SPI 슬레이브(mode 3, CS 없음, 32비트 autopush/autopull, DMA). TX FIFO가 장전돼 있으면 SO(=GBA SI)를 Low로, USB 버퍼가 비면 NULL을 장전. USB-CDC로 워드를 **와이어 순서 4바이트**로 보낸다. 3.3V라 레벨 변환 불필요, ROM 수정 없음. 같은 §9.4 계약을 지킨다.

**일시정지, 빨리감기, 세이브 상태**
- 타이밍은 에뮬레이션 사이클 기준. 빨리감기 중에는 ROM 프레임이 빨리 흐르고 호스트 응답이 상대적으로 적어지지만 NULL 워드로 흡수된다.
- 앱 일시정지 동안 Rust는 벽시계 타임아웃(§8.5.6)을 멈춘다(`link_paused` 커맨드).
- **로드 스테이트**: ROM의 seq/epoch 상태가 과거로 돌아가므로, 앱은 로드 직후 드라이버를 **30프레임 동안 분리 상태**로 둔다(`llmSioSetAttached(0)` → 30f 후 1). ROM은 `NO_DEVICE` → 재-HELLO로 세션을 다시 세운다. 드라이버 상태는 세이브 스테이트에 넣지 않는다(`loadState/saveState = NULL`).

### 9.7 Tauri 크로스 오리진 격리 (COOP/COEP)
pthread 빌드는 SharedArrayBuffer가 필요하므로 `crossOriginIsolated === true`여야 한다.

`app/src-tauri/tauri.conf.json` (**Tauri ≥ 2.1.0** 필요, `app.security.headers`는 2.1.0에서 추가됨):
```json
{
  "app": {
    "security": {
      "headers": {
        "Cross-Origin-Opener-Policy": "same-origin",
        "Cross-Origin-Embedder-Policy": "require-corp"
      },
      "csp": {
        "default-src": "'self'",
        "script-src": "'self' 'wasm-unsafe-eval'",
        "worker-src": "'self' blob:",
        "connect-src": "'self' ipc: http://ipc.localhost",
        "img-src": "'self' data: blob:",
        "style-src": "'self' 'unsafe-inline'"
      }
    }
  }
}
```
- 개발 서버(Vite)에도 `server.headers`에 같은 COOP/COEP를 넣는다.
- wasm, js, data 파일은 앱 번들에서 same-origin으로 서빙한다(외부 CDN 금지, COEP 위반 방지).
- **IPC 주의**: 문서상 이 헤더는 **IPC 메시지와 오류 응답에는 적용되지 않는다.** Windows(WebView2)의 IPC 엔드포인트는 `http://ipc.localhost`이고, 커스텀 프로토콜 IPC가 실패하면 Tauri JS가 `postMessage`로 자동 폴백한다(동작은 하지만 느리고 raw 바이트 효율이 떨어진다). CSP `connect-src`에 `ipc:`와 `http://ipc.localhost`를 반드시 넣는다. COEP `require-corp`가 IPC를 깨뜨린다는 문서화된 보고는 찾지 못했으므로 **1일차 스파이크로 확인한다.**
- **1일차 스파이크 체크리스트**(Windows WebView2, dev와 release 빌드 둘 다):
  1. `crossOriginIsolated === true`, `typeof SharedArrayBuffer === 'function'`.
  2. `invoke`와 `Channel`이 동작하고, 커스텀 프로토콜 경로로 가는지(`postMessage` 폴백이 아닌지) 확인.
  3. raw 바이트 `link_pump` 왕복 지연(p50/p99)과 60Hz 지속 가능성.
  4. `@thenick775/mgba-wasm` 2.7.1로 ROM 부팅, 캔버스 표시, 오디오.

### 9.8 폴백
1. **IPC가 커스텀 프로토콜로 동작하지 않음**: `postMessage` 폴백 성능이 60Hz 펌프에 충분하면 그대로 쓴다(측정 기준: p99 왕복 < 8ms).
2. **COEP 아래에서 IPC가 깨지거나 SAB를 못 씀**: **단일 스레드(no-pthread) mGBA 빌드**로 COOP/COEP 요구를 없앤다. 에뮬 루프가 메인 스레드에서 돌고 링은 일반 wasm 힙이 된다. §9.4 계약(사이클 기준 완료, 다음 `start`에서만 노출)은 그대로다.
3. **mGBA WASM 자체가 막힘**: gbajs2(BSD-2, GBA 전용)에 약 100줄의 JS NORMAL_32 구현을 붙인다. 같은 §9.4 계약과 같은 `link_pump` 인터페이스를 지킨다.

### 9.9 MPL-2.0 의무와 표기
- 수정하거나 추가한 mGBA 파일(`llm-sio.c`, main.c, CMake, d.ts/wrapper)은 MPL-2.0으로 두고 소스를 공개한다(공개 포크 URL + 커밋).
- About/NOTICE에 MPL 전문과 저작권을 넣는다. 우리 앱, Rust, ROM에는 전염되지 않는다.
- 표기는 "powered by mGBA". 제품명에는 쓰지 않는다. Nintendo 상표·로고·기기 외형은 어디에도 쓰지 않는다.

### 9.10 네이티브 mGBA (테스트 전용)
- 데스크톱 앱은 WASM만 쓴다. `tools/` 아래 mGBA 0.10.5와 nightly(0.11-9234)는 헤드리스 스크린샷 테스트용이다.
- `--script FILE`은 **Qt 프론트엔드 옵션**(`ConfigController.cpp`, `ENABLE_SCRIPTING`)이고 0.11에서 추가됐다. 0.10.5에는 없고 일반 `commandline.c`에도 없으므로 mgba-headless/SDL 빌드에서는 쓸 수 없다. 그래서 nightly Qt 빌드(`mGBA.exe`)를 쓴다.
- mGBA Lua에는 SIO 훅이 없다. 링크 계층 시험은 반드시 WASM + `llm-sio` 경로로 한다(§8.12).

### 9.11 GB/GBC (나중)
- `struct GBSIODriver { writeSB, writeSC }`. GB에는 `mPeripheral`이 없으므로 `GBSIOSetDriver(&((struct GB*)core->board)->sio, &drv.d)`로 직접 붙인다.
- `writeSB`에서 TX 캐시, `writeSC`(Enable + 내부 클록)에서 push 후 `pendingSB`에 RX 또는 idle(0xFF). 같은 타이밍 계약(실제 전송 시간 후 완료).
- 처리량: DMG 약 1KB/s, CGB 고속 약 32KB/s. 같은 wasm이 두 ROM을 모두 지원한다.

### 9.12 미결
1. 포크 `sio.c`에서: 외부 클록 전송을 완료하지 않게 하는 방법, 드라이버가 시간차로 SI 비트를 바꾸는 방법(`writeSIOCNT` 반환값 외), `handlesMode` 정확한 시그니처. 포크와 업스트림 `sio.c` 바이트 비교.
2. `embuilder build sdl2-mt`가 사내망에서 포트를 받을 수 있는지. 안 되면 포트 캐시 준비.
3. COEP 아래 Tauri IPC(§9.7 스파이크) 결과에 따라 pthread 빌드 유지 여부 결정.
4. 로드 스테이트 시 30f 분리만으로 충분한지(드라이버 `loadState/saveState` 없이).
5. Rust·VS Build Tools 미설치. Tauri 빌드 전 설치 필요(사내망에서 rustup 접근 가능 여부 확인).
