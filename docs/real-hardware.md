# Running on real hardware

**English** · [한국어](real-hardware.ko.md) · [日本語](real-hardware.ja.md)

LLM Boy Advance is a real GBA program, so the ROM runs on a Game Boy Advance, GBA SP, Game Boy
Micro or Nintendo DS / DS Lite (GBA slot) from a flash cart. This page explains how to do that, and
what works on a console today.

To **chat** the console also needs its link port: a GBA, GBA SP, or Game Boy Micro (Micro-size
link cable). The DS and DS Lite have no link port, so there the ROM runs offline only.

> [!IMPORTANT]
> **Status: ready to try, not yet tested on a console.**
> To chat, the GBA reaches the desktop app over its link port through a small USB adapter, a
> Raspberry Pi Pico ([section 5](#5-connect-to-the-pc-raspberry-pi-pico-link-adapter)). The adapter
> firmware, the app's connection and the protocol are written and tested in simulation: the
> firmware's PIO program runs in an interpreter against a model of the GBA, and the bridge runs
> the full chat protocol against a model of the adapter. Nobody has wired one to a real GBA yet,
> so expect to report issues ([open one](https://github.com/202021042khj/llm-boy-advance/issues)).
> Without the adapter, a console boots the ROM, plays the music and lets you explore the menus.

## 1. Get the ROM

Download `LLM-Boy-Advance_<version>.gba` from
[Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest) and check it
against `SHA256SUMS.txt`:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing          # Linux
shasum -a 256 -c SHA256SUMS.txt --ignore-missing      # macOS
Get-FileHash .\LLM-Boy-Advance_<version>.gba          # Windows (compare by eye)
```

## 2. Fix the header for a console (once, on your own copy)

The GBA BIOS only boots a cartridge whose header contains a specific boot-logo bitmap. That
bitmap is Nintendo's logo, so **the released ROM ships with that area zeroed**. Emulators don't
care, but a console will show a white screen or lock up.

Fill the header in on your own copy with `gbafix`. It is part of devkitPro's `gba-tools`, and
standalone builds exist for every OS:

```bash
gbafix LLM-Boy-Advance_<version>.gba
```

Or build the ROM yourself with the logo filled in. This file is for your own console only:

```bash
./scripts/build-rom.sh HEADER_LOGO=fill
```

Do not redistribute the fixed file.

## 3. Put it on a cartridge

You need a GBA flash cart. Any of these work:

| Cart type | How to load | Notes |
|---|---|---|
| **microSD flash carts**<br>(EverDrive GBA, EZ-Flash Omega / Omega DE, and similar) | Copy the `.gba` to the microSD card, insert it, pick the ROM in the cart's menu | The easiest option. Save type: **SRAM 32 KB**. Most carts detect it from the ROM's `SRAM_V` tag. If yours asks, choose SRAM. |
| **Blank / reflashable carts**<br>("repro" boards with a flash chip and battery-backed SRAM) | Write the ROM with a cart flasher such as **GBxCart RW** or **Joey Jr** and the free **FlashGBX** app | The ROM is about 1.6 MB, so any 4 MB+ board fits. Pick a board with **SRAM** (battery) saves. Boards that only have FLASH or EEPROM saves will not keep settings and the offline queue. |

What the SRAM holds: settings (language, theme, sound level) and messages queued while offline.
Conversations themselves live on the desktop.

## 4. On the console

- The boot screen, themes, sound and BGM, the settings and the on-screen keyboard all work without
  a link.
- After about 3 seconds without a partner, the boot screen shows
  *"link ○ no partner / Run inside the desktop app. / retrying…"*. Connect the adapter below to chat.
- Japanese input works offline with kana only (no kanji conversion without the bridge).
- **No PC needed for the story model.** Press START, then B to reach *Models*, pick
  **stories260K** under *This GBA*, and type the start of a story (in English). The model runs on
  the console itself at about 2–3 tokens per second; hold B to stop. This also works on a
  Nintendo DS or DS Lite in its GBA slot.

## 5. Connect to the PC: Raspberry Pi Pico link adapter

> [!NOTE]
> "Raspberry Pi" here means a **Raspberry Pi Pico** (the RP2040 microcontroller board, about $4),
> not a Raspberry Pi 4/5 computer. The Pico sits between the GBA link port and the PC's USB port.
> Use a plain Pico or Pico H (RP2040). The Pico W and Pico 2 are untested.

```mermaid
flowchart LR
    GBA["GBA<br/><sub>link port, clock master</sub>"] -- "SPI mode 3, 32-bit words<br/>256 kHz, 3.3 V" --> PICO["Raspberry Pi Pico<br/><sub>RP2040 · PIO SPI slave</sub>"]
    PICO -- "USB CDC<br/>raw little-endian u32 words" --> PC["Desktop app<br/><sub>Rust bridge</sub>"]
```

### You need

- A Raspberry Pi Pico and a micro-USB **data** cable
- A GBA link cable you are willing to cut, or a GBA link port breakout
- Jumper wires or a soldering iron; a multimeter helps

### 5.1 Flash the firmware

1. Download `LLM-Boy-Advance-Link_<version>_pico.uf2` from
   [Releases](https://github.com/202021042khj/llm-boy-advance/releases/latest).
2. Hold the Pico's **BOOTSEL** button while plugging it into the PC. It shows up as a USB drive
   named `RPI-RP2`.
3. Copy the `.uf2` onto that drive. The Pico reboots as a serial device named
   **LLM Boy Advance Link**.

### 5.2 Wire the link port

Pins as seen on the GBA's link socket. Cut a link cable in half and find each wire with a
multimeter; colors differ between cables.

| GBA link pin | Signal | Pico pin |
|---|---|---|
| 2 — SO | data out of the GBA | **GP2** (physical pin 4) |
| 5 — SC | clock from the GBA | **GP3** (physical pin 5) |
| 3 — SI | data into the GBA, low = ready | **GP4** (physical pin 6) |
| 6 — GND | ground | **GND** (physical pin 3) |
| 1 — VCC 3.3 V | — | leave unconnected; the Pico is powered from USB |
| 4 — SD | — | unused |

Both sides use 3.3 V logic (the GBA link port in GBA mode), so no level shifter is needed.
Never connect the GBA's VCC to the Pico.

### 5.3 Connect in the app

1. Plug the Pico into the PC and connect the link cable to the GBA.
2. In the app open **Settings → Real GBA (USB link adapter)**. Pick the port marked
   *LLM Boy Advance Link* (on Windows a `COM` port, on macOS `/dev/cu.usbmodem…`, on Linux
   `/dev/ttyACM…`) and press **Connect**.
3. Turn the GBA on with the ROM. The status changes to *GBA connected*, and the console shows
   the models screen like the emulator does.

The app remembers the port. **Use emulator** switches back. While the console is connected, the
emulator's link is off, so only one GBA talks to the bridge at a time.

The Pico's LED stays on while the app holds the port and flickers with link traffic.

### How it works

Source: `firmware/pico-link/`. Bridge side: `bridge/src/transport/serial_port.rs`. Spec §9.6.

- The GBA stays the clock master, exactly as in the emulator. The ROM needs no changes.
- A PIO state machine is the SPI slave (mode 3, no chip select, MSB first). With a word loaded
  for the GBA it pulls SI low ("ready"); after each word it raises SI until the next word is
  loaded. While the app holds the port, the firmware always keeps a word loaded: the next
  queued host word, or NULL (`0x00000000`).
- With no app connected, nothing is loaded, so SI stays high and the GBA reads `0xFFFFFFFF`,
  exactly like an empty link port ("no partner").
- Over USB CDC, both directions carry raw 32-bit words, 4 bytes little-endian, with no extra
  framing. LBA-Link's own sequence numbers and CRC handle errors.
- The Pico queues up to 128 host words. The bridge counts the GBA words that come back to know
  how much room is left.
- If a word stops halfway (cable pulled, GBA reset), a watchdog resets the state machine after
  2 ms. LBA-Link retransmits the lost word.

### Troubleshooting

| Symptom | Check |
|---|---|
| No `RPI-RP2` drive | Hold BOOTSEL *before* plugging in; use a data cable, not a charge-only one |
| Port not listed | Press **Refresh**. On Linux add yourself to the `dialout` group (`sudo usermod -aG dialout $USER`, then log in again) |
| *adapter on …; waiting for the GBA* never changes | Swap SO and SI (the most common mix-up), check GND, make sure the ROM is running |
| Garbled or slow link | Shorten the wires; keep GND next to SC |

Run the firmware tests yourself: `scripts/build-pico.sh --test-only` (Docker).

Found a problem or got it working? Please
[open an issue](https://github.com/202021042khj/llm-boy-advance/issues) with the app log
(Settings shows where it is).