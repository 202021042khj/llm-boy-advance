# 실기에서 실행하기

[English](real-hardware.md) · **한국어** · [日本語](real-hardware.ja.md)

LLM Boy Advance는 진짜 GBA 프로그램이라서, 플래시 카트에 넣으면 게임보이 어드밴스, GBA SP,
게임보이 미크로, 닌텐도 DS / DS Lite(GBA 슬롯)에서 롬이 실행됩니다. 이 문서는 그 방법과, 지금 실기에서
무엇이 되는지를 설명합니다.

**채팅**까지 하려면 게임기에 링크 단자가 있어야 합니다. GBA, GBA SP, 게임보이 미크로(미크로 전용 링크
케이블)가 해당됩니다. DS와 DS Lite는 링크 단자가 없어서 롬이 오프라인으로만 동작합니다.

> [!IMPORTANT]
> **상태: 시험해 볼 수 있지만, 아직 실제 게임기로는 검증하지 않았습니다.**
> 채팅하려면 GBA가 링크 단자와 작은 USB 어댑터(Raspberry Pi Pico,
> [5장](#5-pc에-연결하기-raspberry-pi-pico-링크-어댑터))를 거쳐 데스크톱 앱에 연결됩니다. 어댑터
> 펌웨어, 앱 연결 기능, 프로토콜은 모두 작성했고 시뮬레이션으로 시험했습니다. 펌웨어의 PIO
> 프로그램은 인터프리터에서 GBA 모델을 상대로 돌렸고, 브리지는 어댑터 모델을 상대로 채팅
> 프로토콜 전체를 돌렸습니다. 아직 아무도 진짜 GBA에 연결해 보지 않았으니 문제가 생기면
> 알려 주세요([이슈 열기](https://github.com/202021042khj/llm-boy-advance/issues)).
> 어댑터가 없어도 게임기에서 롬이 부팅되고, 음악이 나오고, 메뉴를 둘러볼 수 있습니다.

## 1. 롬 받기

[Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest)에서
`LLM-Boy-Advance_<버전>.gba`를 받고 `SHA256SUMS.txt`로 확인합니다.

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing          # Linux
shasum -a 256 -c SHA256SUMS.txt --ignore-missing      # macOS
Get-FileHash .\LLM-Boy-Advance_<버전>.gba             # Windows (눈으로 비교)
```

## 2. 게임기용으로 헤더 고치기 (내 사본에 한 번만)

GBA BIOS는 카트리지 헤더에 정해진 부팅 로고 그림이 있어야만 부팅합니다. 그 그림이 Nintendo
로고라서 **배포하는 롬은 그 영역을 0으로 비워 두었습니다**. 에뮬레이터는 상관없지만, 게임기에서는
흰 화면이 뜨거나 멈춥니다.

내 사본에 `gbafix`를 돌려 헤더를 채웁니다. devkitPro의 `gba-tools`에 들어 있고, 운영체제별
단독 실행 파일도 있습니다.

```bash
gbafix LLM-Boy-Advance_<버전>.gba
```

또는 로고를 채워서 직접 빌드합니다. 이 파일은 내 게임기에서만 쓰세요.

```bash
./scripts/build-rom.sh HEADER_LOGO=fill
```

고친 파일은 다른 사람에게 배포하지 마세요.

## 3. 카트리지에 넣기

GBA 플래시 카트가 필요합니다. 아래 중 아무거나 됩니다.

| 카트 종류 | 넣는 방법 | 참고 |
|---|---|---|
| **microSD 플래시 카트**<br>(EverDrive GBA, EZ-Flash Omega / Omega DE 등) | `.gba`를 microSD에 복사하고, 카트를 꽂고, 카트 메뉴에서 롬을 고릅니다 | 가장 쉽습니다. 세이브 타입: **SRAM 32KB**. 대부분 롬의 `SRAM_V` 태그로 자동 인식합니다. 물어보면 SRAM을 고르세요. |
| **빈 카트 / 재기록 카트**<br>(플래시 칩과 배터리 SRAM이 달린 "리프로" 기판) | **GBxCart RW**나 **Joey Jr** 같은 카트 기록기와 무료 앱 **FlashGBX**로 롬을 씁니다 | 롬은 약 1.6MB라서 4MB 이상 기판이면 됩니다. **SRAM**(배터리) 세이브 기판을 고르세요. FLASH나 EEPROM 세이브만 있는 기판은 설정과 오프라인 대기열이 저장되지 않습니다. |

SRAM에 저장되는 것: 설정(언어, 테마, 소리 크기)과 오프라인일 때 대기열에 넣은 메시지.
대화 내용은 데스크톱에 저장됩니다.

## 4. 게임기에서

- 부팅 화면, 테마, 효과음과 BGM, 설정, 화면 키보드는 링크 없이도 됩니다.
- 상대가 없으면 약 3초 뒤 부팅 화면에 *"링크 ○ 상대 없음 / 데스크톱 앱에서 실행하세요 /
  재시도 중…"*이 나옵니다. 채팅하려면 아래 어댑터를 연결하세요.
- 일본어 입력은 오프라인에서 가나만 됩니다(브리지 없이는 한자 변환 불가).
- **이야기 모델은 PC 없이 됩니다.** START를 누른 뒤 B로 *모델* 화면에 가서 *This GBA* 아래
  **stories260K**를 고르고, 이야기 첫머리를 영어로 입력하세요. 모델이 게임기 안에서 초당 약 2~3토큰으로
  돕니다. B를 길게 누르면 멈춥니다. 닌텐도 DS / DS Lite의 GBA 슬롯에서도 됩니다.

## 5. PC에 연결하기: Raspberry Pi Pico 링크 어댑터

> [!NOTE]
> 여기서 "라즈베리 파이"는 라즈베리 파이 4/5 컴퓨터가 아니라 **Raspberry Pi Pico**(RP2040
> 마이크로컨트롤러 보드, 약 5천 원)입니다. Pico가 GBA 링크 단자와 PC USB 사이에 들어갑니다.
> 일반 Pico나 Pico H(RP2040)를 쓰세요. Pico W와 Pico 2는 시험하지 않았습니다.

```mermaid
flowchart LR
    GBA["GBA<br/><sub>링크 단자, 클록 마스터</sub>"] -- "SPI mode 3, 32비트 워드<br/>256 kHz, 3.3 V" --> PICO["Raspberry Pi Pico<br/><sub>RP2040 · PIO SPI 슬레이브</sub>"]
    PICO -- "USB CDC<br/>리틀 엔디언 u32 워드 그대로" --> PC["데스크톱 앱<br/><sub>Rust 브리지</sub>"]
```

### 준비물

- Raspberry Pi Pico와 **데이터 전송이 되는** 마이크로 USB 케이블
- 잘라도 되는 GBA 링크 케이블, 또는 GBA 링크 단자 브레이크아웃
- 점퍼선이나 납땜 도구. 멀티미터가 있으면 편합니다

### 5.1 펌웨어 넣기

1. [Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest)에서
   `LLM-Boy-Advance-Link_<버전>_pico.uf2`를 받습니다.
2. Pico의 **BOOTSEL** 버튼을 누른 채 PC에 꽂습니다. `RPI-RP2`라는 USB 드라이브로 잡힙니다.
3. 그 드라이브에 `.uf2`를 복사합니다. Pico가 재부팅되고 **LLM Boy Advance Link**라는 시리얼
   장치로 잡힙니다.

### 5.2 링크 단자 배선

핀 번호는 GBA 본체의 링크 단자 기준입니다. 링크 케이블을 반으로 자르고 멀티미터로 각 선을
확인하세요. 선 색깔은 케이블마다 다릅니다.

| GBA 링크 핀 | 신호 | Pico 핀 |
|---|---|---|
| 2 — SO | GBA에서 나가는 데이터 | **GP2** (물리 핀 4) |
| 5 — SC | GBA가 주는 클록 | **GP3** (물리 핀 5) |
| 3 — SI | GBA로 들어가는 데이터, Low = 준비됨 | **GP4** (물리 핀 6) |
| 6 — GND | 접지 | **GND** (물리 핀 3) |
| 1 — VCC 3.3 V | — | 연결하지 않습니다. Pico 전원은 USB에서 받습니다 |
| 4 — SD | — | 사용 안 함 |

양쪽 모두 3.3V 신호라서(GBA 모드의 링크 단자) 레벨 변환기는 필요 없습니다.
GBA의 VCC를 Pico에 연결하지 마세요.

### 5.3 앱에서 연결하기

1. Pico를 PC에 꽂고 링크 케이블을 GBA에 연결합니다.
2. 앱에서 **설정 → Real GBA (USB link adapter)**를 엽니다. *LLM Boy Advance Link*로 표시된 포트를
   고르고(Windows는 `COM` 포트, macOS는 `/dev/cu.usbmodem…`, Linux는 `/dev/ttyACM…`) **Connect**를
   누릅니다.
3. 롬을 넣은 GBA를 켭니다. 상태가 *GBA connected*로 바뀌고, 게임기에 에뮬레이터와 똑같이 모델
   화면이 나옵니다.

앱은 포트를 기억합니다. **Use emulator**를 누르면 에뮬레이터로 돌아갑니다. 게임기가 연결된 동안에는
에뮬레이터의 링크가 꺼져서, 한 번에 GBA 하나만 브리지와 대화합니다.

Pico의 LED는 앱이 포트를 열고 있는 동안 켜져 있고, 링크 통신이 오갈 때 깜빡입니다.

### 동작 방식

소스: `firmware/pico-link/`. 브리지 쪽: `bridge/src/transport/serial_port.rs`. 사양서 §9.6.

- GBA는 에뮬레이터에서와 똑같이 클록 마스터입니다. 롬은 고칠 필요가 없습니다.
- PIO 상태 머신이 SPI 슬레이브 역할을 합니다(mode 3, 칩 셀렉트 없음, MSB 먼저). GBA에 보낼
  워드가 준비되면 SI를 Low로 내리고("준비됨"), 워드 하나를 보낸 뒤에는 다음 워드가 준비될 때까지
  SI를 High로 둡니다. 앱이 포트를 열고 있는 동안 펌웨어는 항상 워드 하나를 준비해 둡니다.
  대기열의 다음 호스트 워드, 없으면 NULL(`0x00000000`)입니다.
- 앱이 연결되어 있지 않으면 아무것도 준비하지 않습니다. 그러면 SI가 High로 남고 GBA는
  `0xFFFFFFFF`를 읽습니다. 빈 링크 단자와 똑같아서 "상대 없음"으로 보입니다.
- USB CDC로는 양방향 모두 32비트 워드를 리틀 엔디언 4바이트로 그대로 보냅니다. 별도 프레임은
  없고, 오류는 LBA-Link 자체의 순번과 CRC로 처리합니다.
- Pico는 호스트 워드를 최대 128개까지 쌓아 둡니다. 브리지는 GBA에서 돌아오는 워드 수를 세어서
  남은 자리를 압니다.
- 워드 전송이 중간에 멈추면(케이블 분리, GBA 리셋) 워치독이 2ms 뒤 상태 머신을 초기화합니다.
  잃어버린 워드는 LBA-Link가 다시 보냅니다.

### 문제 해결

| 증상 | 확인할 것 |
|---|---|
| `RPI-RP2` 드라이브가 안 잡힘 | 꽂기 *전에* BOOTSEL을 누르고 있으세요. 충전 전용이 아닌 데이터 케이블을 쓰세요 |
| 포트가 목록에 없음 | **Refresh**를 누르세요. Linux는 `dialout` 그룹에 사용자를 추가하세요(`sudo usermod -aG dialout $USER` 후 다시 로그인) |
| *adapter on …; waiting for the GBA*에서 안 바뀜 | SO와 SI를 바꿔 보세요(가장 흔한 실수). GND와 롬 실행 여부를 확인하세요 |
| 링크가 깨지거나 느림 | 선을 짧게 하고, GND 선을 SC 선 옆에 두세요 |

펌웨어 테스트는 직접 돌려 볼 수 있습니다: `scripts/build-pico.sh --test-only` (Docker).

문제를 찾았거나 동작에 성공했다면 앱 로그와 함께
[이슈를 열어](https://github.com/202021042khj/llm-boy-advance/issues) 주세요(로그 위치는 설정 창에
나옵니다).
