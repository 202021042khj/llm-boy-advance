// Host unit test (step M3-a): CRC-16/CCITT-FALSE check value and protocol constants.
#include <stdio.h>
#include <string.h>
#include "link/crc16.h"
#include "link/lba_proto.h"

int main(void)
{
    int fail = 0;
    const char *s = "123456789";
    u16 c = lba_crc16((const u8 *)s, 9);
    printf("crc16(\"123456789\") = 0x%04X (expect 0x%04X)\n", c, LBA_CRC_CHECK);
    if (c != LBA_CRC_CHECK) fail = 1;
    u16 a = lba_crc16_update(0xFFFF, (const u8 *)s, 4);
    a = lba_crc16_update(a, (const u8 *)s + 4, 5);
    if (a != c) { printf("incremental mismatch\n"); fail = 1; }
    if (lba_crc16((const u8 *)"", 0) != 0xFFFF) { printf("empty != 0xFFFF\n"); fail = 1; }
    // header examples from spec §8.4.2
    if ((0x40u | 0x20u | 0x04u | 3u) != 0x67u) fail = 1;
    if ((0x80u | (1u << 3) | LBA_LT_STATUS) != 0x88u) fail = 1;
    if ((0x1000u | 0x0001u | 0x4000u) != LBA_SIOCNT_256K) fail = 1;
    printf(fail ? "FAIL\n" : "PASS\n");
    return fail;
}
