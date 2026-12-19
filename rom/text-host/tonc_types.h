// Host shim for compiling ROM text code on the desktop (T4 wrap equivalence tests).
#ifndef LBA_HOST_TONC_TYPES_H
#define LBA_HOST_TONC_TYPES_H
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
typedef uint8_t u8; typedef uint16_t u16; typedef uint32_t u32; typedef uint64_t u64;
typedef int8_t s8; typedef int16_t s16; typedef int32_t s32; typedef int64_t s64;
typedef volatile u8 vu8; typedef volatile u16 vu16; typedef volatile u32 vu32;
#define INLINE static inline
#define EWRAM_BSS
#define EWRAM_DATA
#define IWRAM_CODE
#define IWRAM_DATA
#define ALIGN4 __attribute__((aligned(4)))
#endif
