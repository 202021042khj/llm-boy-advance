// USB descriptors: one CDC-ACM interface.
// The bridge finds the adapter by its product string (LBA_USB_PRODUCT); the VID/PID are the
// Raspberry Pi ones the Pico SDK uses for a CDC device.
#include "pico/unique_id.h"
#include "tusb.h"

#define LBA_USB_VID      0x2E8A
#define LBA_USB_PID      0x000A
#define LBA_USB_PRODUCT  "LLM Boy Advance Link"

static const tusb_desc_device_t k_device = {
    .bLength = sizeof(tusb_desc_device_t),
    .bDescriptorType = TUSB_DESC_DEVICE,
    .bcdUSB = 0x0200,
    .bDeviceClass = TUSB_CLASS_MISC,
    .bDeviceSubClass = MISC_SUBCLASS_COMMON,
    .bDeviceProtocol = MISC_PROTOCOL_IAD,
    .bMaxPacketSize0 = CFG_TUD_ENDPOINT0_SIZE,
    .idVendor = LBA_USB_VID,
    .idProduct = LBA_USB_PID,
    .bcdDevice = 0x0100,
    .iManufacturer = 1,
    .iProduct = 2,
    .iSerialNumber = 3,
    .bNumConfigurations = 1,
};

uint8_t const *tud_descriptor_device_cb(void) { return (uint8_t const *)&k_device; }

enum { ITF_CDC = 0, ITF_CDC_DATA, ITF_COUNT };
#define EP_CDC_NOTIF 0x81
#define EP_CDC_OUT   0x02
#define EP_CDC_IN    0x82
#define CONFIG_LEN   (TUD_CONFIG_DESC_LEN + TUD_CDC_DESC_LEN)

static const uint8_t k_config[] = {
    TUD_CONFIG_DESCRIPTOR(1, ITF_COUNT, 0, CONFIG_LEN, 0x00, 100),
    TUD_CDC_DESCRIPTOR(ITF_CDC, 4, EP_CDC_NOTIF, 8, EP_CDC_OUT, EP_CDC_IN, 64),
};

uint8_t const *tud_descriptor_configuration_cb(uint8_t index)
{
    (void)index;
    return k_config;
}

static const char *const k_strings[] = {
    NULL,                       // 0: language (handled below)
    "LLM Boy Advance",          // 1: manufacturer
    LBA_USB_PRODUCT,            // 2: product
    NULL,                       // 3: serial (board id)
    "LBA Link",                 // 4: CDC interface
};

static uint16_t g_desc[32];

uint16_t const *tud_descriptor_string_cb(uint8_t index, uint16_t langid)
{
    (void)langid;
    char serial[2 * PICO_UNIQUE_BOARD_ID_SIZE_BYTES + 1];
    const char *s;
    uint8_t n;
    if (index == 0) {
        g_desc[1] = 0x0409;
        n = 1;
    } else {
        if (index >= sizeof k_strings / sizeof k_strings[0]) return NULL;
        if (index == 3) { pico_get_unique_board_id_string(serial, sizeof serial); s = serial; }
        else s = k_strings[index];
        for (n = 0; s[n] && n < 31; n++) g_desc[1 + n] = (uint8_t)s[n];
    }
    g_desc[0] = (uint16_t)((TUSB_DESC_STRING << 8) | (2 * n + 2));
    return g_desc;
}
