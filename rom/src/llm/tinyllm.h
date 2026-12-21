// tinyllm - offline story model (stories260K) that runs on the GBA itself.
// Integer-only Llama forward pass (no FPU on the ARM7TDMI): int8 weights in ROM,
// Q16.16 activations, int16 KV cache in EWRAM. Portable C so the same file is
// checked on the host (tools/tinyllm/host_test.c).
#pragma once
#include <stdint.h>
#include "tinyllm_model.h"

#if TL_PRESENT
// Start a story. prompt may be NULL or "" (the model then begins from BOS).
// temp_q16: 0 = greedy, 65536 = 1.0. Returns 0, or -1 if the prompt is too long.
int tl_begin(const char *prompt, int32_t temp_q16, uint32_t seed);

#define TL_BUSY (-2)

// A slice of a forward pass (one layer half; 2*layers+2 calls make a token, so a
// caller can spread a token over several frames). Returns TL_BUSY mid-token.
// When a token is finished: writes the decoded text of the new token to out (NUL-terminated,
// cap >= 8) and returns its length; returns 0 while the prompt is still being
// read (nothing to show yet); returns -1 when the story ended (BOS/EOS or the
// context is full).
int tl_step(char *out, int cap);

// Tokens processed so far (prompt + generated).
int tl_pos(void);
#endif
