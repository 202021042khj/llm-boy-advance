# Running on real hardware

LLM Boy Advance is a real GBA program, so the ROM runs on a Game Boy Advance, GBA SP, Game Boy
Micro or Nintendo DS (GBA slot) from a flash cart. This page explains how to do that, and what works
on a console today.

> [!IMPORTANT]
> **Status: the ROM runs on a console, but it has no AI connection there yet.**
> To chat, the GBA has to reach the desktop bridge over its link port. On a console that needs a
> USB link adapter (a Raspberry Pi Pico, [see below](#the-pc-link-adapter-planned)). The bridge
> side of the adapter is written and tested against a simulator. The adapter firmware and the
> app's port picker do not exist yet. Until they do, a console boots the ROM, plays the music and
> lets you explore the menus, but the boot screen shows *"link ○ no partner · Run inside the desktop app."*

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
| **Blank / reflashable carts**<br>("repro" boards with a flash chip and battery-backed SRAM) | Write the ROM with a cart flasher such as **GBxCart RW** or **Joey Jr** and the free **FlashGBX** app | The ROM is about 1.3 MB, so any 4 MB+ board fits. Pick a board with **SRAM** (battery) saves. Boards that only have FLASH or EEPROM saves will not keep settings and the offline queue. |

What the SRAM holds: settings (language, theme, sound level) and messages queued while offline.
Conversations themselves live on the desktop.

## 4. On the console

- The boot screen, themes, sound and BGM, the settings and the on-screen keyboard all work without
  a link.
- After about 3 seconds without a partner, the boot screen shows
  *"link ○ no partner / Run inside the desktop app. / retrying…"*. That is expected until the adapter
  below exists.
- Japanese input works offline with kana only (no kanji conversion without the bridge).

## The PC link adapter (planned)

> [!NOTE]
> "Raspberry Pi" here means a **Raspberry Pi Pico** (the RP2040 microcontroller board, about $4),
> not a Raspberry Pi 4/5 computer. The Pico is what sits between the GBA link port and the PC's USB
> port.

```mermaid
flowchart LR
    GBA["GBA<br/><sub>link port, clock master</sub>"] -- "SPI mode 3, 32-bit words<br/>256 kHz, 3.3 V" --> PICO["Raspberry Pi Pico<br/><sub>RP2040 · PIO SPI slave</sub>"]
    PICO -- "USB CDC<br/>raw little-endian u32 words" --> PC["Desktop app<br/><sub>Rust bridge</sub>"]
```

**Design** (spec §9.6, `bridge/src/transport/serial_port.rs`):

- The GBA stays the clock master, exactly as in the emulator. The ROM needs no changes.
- The Pico runs a PIO SPI slave: mode 3, no chip select, 32-bit autopush/autopull with DMA.
  When it has a word queued for the GBA it pulls the GBA's SI line low; when its queue is
  empty it answers with a NULL word (`0x00000000`).
- Over USB CDC, both directions carry raw 32-bit words, 4 bytes little-endian, with no extra
  framing. LBA-Link's own sequence numbers and CRC handle errors.
- The Pico queues up to 128 host words. The bridge counts the GBA words that come back to know
  how much room is left.
- Both sides run at 3.3 V (the GBA link port in GBA mode), so no level shifter is needed.

**Link port wiring** (pins as seen on the GBA's link socket):

| GBA link pin | Signal | Pico side |
|---|---|---|
| 2 — SO | data out of the GBA | PIO input (SPI RX) |
| 3 — SI | data into the GBA, also "ready" | PIO output (SPI TX) |
| 5 — SC | clock from the GBA | PIO clock input |
| 6 — GND | ground | GND |
| 1 — VCC 3.3 V | — | leave unconnected; power the Pico from USB |
| 4 — SD | — | unused |

The easiest way to get at the pins is to cut a cheap GBA link cable in half. Colors differ between
cables, so check each wire with a multimeter.

**What is left to build:**

1. Pico firmware (PIO program, USB CDC, the word queue above).
2. App side: enable the bridge's `hw` feature (`serialport`) and add a port picker in Settings.
3. Hardware tests: signal integrity at 256 kHz over a cable. 2 MHz is out of scope for v1.

Want to help? Open an issue or a pull request against `dev`.
