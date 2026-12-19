// LLM Boy Advance - link layer portability shim: GBA build vs host simulator.
// LBA_HOST_SIM is defined only by rom/link-host (clang on the desktop).
#ifndef LBA_LINK_PORT_H
#define LBA_LINK_PORT_H

#ifdef LBA_HOST_SIM
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
typedef uint8_t u8; typedef uint16_t u16; typedef uint32_t u32;
typedef int8_t s8; typedef int16_t s16; typedef int32_t s32;
#define LW_IWRAM_DATA
#define LW_EWRAM_BSS
#define LW_IWRAM_FN
#else
#include <tonc_types.h>
#define LW_IWRAM_DATA
#define LW_EWRAM_BSS  __attribute__((section(".sbss")))
#define LW_IWRAM_FN   __attribute__((long_call))
#endif

#endif
