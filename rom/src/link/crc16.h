#ifndef LBA_LINK_CRC16_H
#define LBA_LINK_CRC16_H
#include "link/link_port.h"
u16 lba_crc16_update(u16 crc, const u8 *p, u32 n);
u16 lba_crc16(const u8 *p, u32 n);
#endif
