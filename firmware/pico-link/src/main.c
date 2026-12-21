// LLM Boy Advance link adapter firmware (Raspberry Pi Pico / RP2040).
//
// GBA link port <-> PIO SPI slave (gba_spi.pio) <-> word queues (link_core.c) <-> USB CDC.
// Wiring (GBA link socket pin -> Pico GPIO):  2 SO -> GP2,  5 SC -> GP3,  3 SI <- GP4,
// 6 GND -> GND.  Leave pin 1 (VCC) unconnected; the Pico is powered from USB.
// See docs/real-hardware.md.
#include "pico/stdlib.h"
#include "hardware/pio.h"
#include "tusb.h"

#include "gba_spi.pio.h"
#include "link_core.h"

#define PIN_SO   2u    // GBA SO: data from the GBA     (PIO in_base + 0)
#define PIN_SC   3u    // GBA SC: clock from the GBA    (PIO in_base + 1)
#define PIN_SI   4u    // GBA SI: data to the GBA, low = ready
#ifdef PICO_DEFAULT_LED_PIN
#define PIN_LED  PICO_DEFAULT_LED_PIN
#else
#define PIN_LED  25u
#endif

// A word that started but saw no clock edge for this long is abandoned (cable pulled, GBA
// reset mid-word). LBA-Link's sequence numbers and CRC recover the lost word.
#define STALL_US 2000u

static PIO      g_pio = pio0;
static uint     g_sm;
static uint     g_offset;
static LinkCore g_core;

static void sm_start(void)
{
    pio_sm_config c = gba_spi_program_get_default_config(g_offset);
    sm_config_set_in_pins(&c, PIN_SO);
    sm_config_set_out_pins(&c, PIN_SI, 1);
    sm_config_set_set_pins(&c, PIN_SI, 1);
    sm_config_set_in_shift(&c, false, false, 32);    // shift left: bit 31 first
    sm_config_set_out_shift(&c, false, false, 32);
    sm_config_set_clkdiv(&c, 1.0f);
    pio_sm_set_pins_with_mask(g_pio, g_sm, 1u << PIN_SI, 1u << PIN_SI);    // SI high: busy
    pio_sm_set_pindirs_with_mask(g_pio, g_sm, 1u << PIN_SI, (1u << PIN_SI) | (1u << PIN_SO) | (1u << PIN_SC));
    pio_sm_init(g_pio, g_sm, g_offset, &c);
    pio_sm_set_enabled(g_pio, g_sm, true);
}

// Drop whatever the state machine holds and go back to "busy, waiting for a word".
static void sm_restart(void)
{
    pio_sm_set_enabled(g_pio, g_sm, false);
    pio_sm_clear_fifos(g_pio, g_sm);
    pio_sm_restart(g_pio, g_sm);
    sm_start();
}

static void pins_init(void)
{
    pio_gpio_init(g_pio, PIN_SI);
    pio_gpio_init(g_pio, PIN_SO);
    pio_gpio_init(g_pio, PIN_SC);
    gpio_pull_up(PIN_SO);    // an unplugged cable reads idle (high)
    gpio_pull_up(PIN_SC);
    gpio_init(PIN_LED);
    gpio_set_dir(PIN_LED, GPIO_OUT);
}

int main(void)
{
    tusb_init();
    pins_init();
    g_sm = pio_claim_unused_sm(g_pio, true);
    g_offset = pio_add_program(g_pio, &gba_spi_program);
    sm_start();
    lc_reset(&g_core);

    const uint idle_pc = g_offset + gba_spi_offset_idle;      // word loaded, waiting for the GBA
    bool host = false;
    uint last_pc = 0;
    uint32_t pc_since = 0;
    uint32_t led_until = 0;
    uint8_t buf[256];

    for (;;) {
        tud_task();
        uint32_t now = time_us_32();

        // A host is "connected" while the port is open (DTR, set by the bridge).
        bool h = tud_mounted() && tud_cdc_connected();
        if (h != host) {
            host = h;
            lc_reset(&g_core);
            sm_restart();      // no host: leave the FIFO empty, so SI stays high (NODEV)
        }

        // USB OUT -> host queue
        while (tud_cdc_available()) {
            uint32_t n = tud_cdc_read(buf, sizeof buf);
            if (host) lc_usb_rx(&g_core, buf, n);
        }

        // Keep one word ready for the GBA: the next host word, or NULL.
        if (host && pio_sm_is_tx_fifo_empty(g_pio, g_sm)) pio_sm_put(g_pio, g_sm, lc_next_for_gba(&g_core));

        // GBA words -> USB IN
        while (!pio_sm_is_rx_fifo_empty(g_pio, g_sm)) {
            uint32_t w = pio_sm_get(g_pio, g_sm);
            if (host) lc_from_gba(&g_core, w);
            led_until = now + 30000u;
        }
        while (host && lc_out_pending(&g_core) && tud_cdc_write_available() >= 4) {
            uint32_t room = tud_cdc_write_available() / 4;
            if (room > sizeof buf / 4) room = sizeof buf / 4;
            size_t k = lc_out_take(&g_core, buf, room);
            tud_cdc_write(buf, (uint32_t)k);
        }
        if (host) tud_cdc_write_flush();

        // Stall watchdog: inside a word (past the first bit) with no clock edge for STALL_US.
        uint pc = pio_sm_get_pc(g_pio, g_sm);
        if (pc != last_pc) { last_pc = pc; pc_since = now; }
        else if (pc != idle_pc && pc != g_offset && now - pc_since > STALL_US && host) {
            g_core.resets++;
            sm_restart();
            last_pc = 0;
        }

        // LED: steady while a host is connected, off while traffic flows (a flicker).
        gpio_put(PIN_LED, host && (int32_t)(now - led_until) >= 0);
    }
}
