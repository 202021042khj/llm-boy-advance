// tinyllm - see tinyllm.h. Fixed point conventions:
//   activations  int32 Q16.16
//   weights      int8 per element, int32 Q24 scale per output row (maxabs/127)
//   norm weights int32 Q16, RoPE tables int16 Q15
//   KV cache     int16 Q10 (Q16 >> 6), saturated
#include "tinyllm.h"

#if TL_PRESENT
#include <string.h>

#define HS (TL_DIM / TL_HEADS)
#define KVDIM (TL_KV_HEADS * HS)
#define KV_MUL (TL_HEADS / TL_KV_HEADS)
#define MAXN (TL_HIDDEN > TL_DIM ? TL_HIDDEN : TL_DIM)
#define PROMPT_MAX 64
#define TOK_BOS 1
#define TOK_EOS 2

#if defined(__GBA__) || defined(__arm__)
#define TL_EWRAM __attribute__((section(".sbss")))
#else
#define TL_EWRAM
#endif

static int16_t key_cache[TL_LAYERS][TL_SEQ][KVDIM] TL_EWRAM;
static int16_t val_cache[TL_LAYERS][TL_SEQ][KVDIM] TL_EWRAM;
static int32_t logits[TL_VOCAB] TL_EWRAM;
static int32_t x[TL_DIM] TL_EWRAM, xb[TL_DIM] TL_EWRAM, xb2[TL_DIM] TL_EWRAM, q[TL_DIM] TL_EWRAM, kv[KVDIM] TL_EWRAM;
static int32_t hb[TL_HIDDEN] TL_EWRAM, hb2[TL_HIDDEN] TL_EWRAM, att[TL_SEQ] TL_EWRAM;
static int8_t xq[MAXN] __attribute__((aligned(4)));   // IWRAM: read by every matmul row

// tl_dot.iwram.c (ARM code in IWRAM on the GBA)
int32_t tl_exp_neg(int32_t xv);
void tl_matvec(int32_t *o, const int8_t *w, const int8_t *xq, const int32_t *ws, int n, int rows, int32_t xs);
void tl_attn_head(const int32_t *qh, const int16_t *k, const int16_t *v, int stride, int npos,
                  int hs, int32_t inv_sqrt_hs, int32_t *att, int32_t *out);
void tl_copy32(void *dst, const void *src, int n);
_Static_assert(TL_DIM % 4 == 0 && TL_HIDDEN % 4 == 0, "tl_matvec needs rows of 4n bytes");
_Static_assert(HS <= 16, "tl_attn_head keeps 16 accumulators");

static int sub, fwd_tok;   // resumable forward: 0 idle, 1..2L layer halves, 2L+1 logits
static int pos, ptok_n, ptok_i, cur_tok;
static uint16_t ptoks[PROMPT_MAX];
static int32_t temp;
static uint32_t rng;
static int done;
static int32_t inv_sqrt_hs;   // 1/sqrt(HS), Q16

// ---------------------------------------------------------------- math

static uint32_t isqrt64(uint64_t v) {
  uint64_t r = 0, bit = (uint64_t)1 << 62;
  while (bit > v) bit >>= 2;
  while (bit) {
    if (v >= r + bit) { v -= r + bit; r = (r >> 1) + bit; }
    else r >>= 1;
    bit >>= 2;
  }
  return (uint32_t)r;
}

static void rmsnorm(int32_t *o, const int32_t *in, const int32_t *w) {
  int64_t ss = 0;
  for (int i = 0; i < TL_DIM; i++) ss += (int64_t)in[i] * in[i];   // Q32
  ss = (int64_t)((uint64_t)ss / TL_DIM) + 42950;                   // + 1e-5
  uint32_t rms = isqrt64((uint64_t)ss);                            // Q16
  if (rms == 0) rms = 1;
  int64_t inv = ((int64_t)1 << 32) / rms;                          // Q16
  for (int i = 0; i < TL_DIM; i++) {
    int64_t t = ((int64_t)in[i] * w[i]) >> 16;
    o[i] = (int32_t)((t * inv) >> 16);
  }
}

// Quantise an activation vector to int8; returns its scale as Q24-ish factor
// such that x[i] (Q16) ~= xq[i] * xs >> 8.
static int32_t quant_vec(const int32_t *v, int n) {
  int32_t m = 0;
  for (int i = 0; i < n; i++) { int32_t a = v[i] < 0 ? -v[i] : v[i]; if (a > m) m = a; }
  if (m == 0) { memset(xq, 0, (size_t)n); return 0; }
  // one divide per vector: xq = x * (127/m), as Q24
  int64_t inv = ((int64_t)127 << 24) / m;
  for (int i = 0; i < n; i++) {
    int64_t t = (int64_t)v[i] * inv;
    int32_t qv = (int32_t)((t + ((int64_t)1 << 23)) >> 24);
    xq[i] = (int8_t)(qv > 127 ? 127 : qv < -127 ? -127 : qv);
  }
  return (int32_t)(((int64_t)m << 8) / 127);
}

// Weight rows are staged in EWRAM in chunks (tl_copy32 = DMA on the GBA): the CPU's
// scattered word reads from the cartridge cost ~7x more than the dot product itself.
// 24 rows of the widest matrix (4 KB): EWRAM above 0x0203F000 is reserved for the result
// structs (ui/linktest.c, ui/chat.c), so the buffer stays small; a chunk is one DMA.
#define STAGE_BYTES (TL_HIDDEN * 24)
int8_t tl_stage[STAGE_BYTES] TL_EWRAM __attribute__((aligned(4)));

// o[d] = W[d][n] . x, with x already in xq / xs.
static void matmul(int32_t *o, int32_t xs, const int8_t *wq, const int32_t *ws, int n, int d) {
  int chunk = STAGE_BYTES / n;
  for (int r = 0; r < d; r += chunk) {
    int rows = d - r < chunk ? d - r : chunk;
    tl_copy32(tl_stage, wq + r * n, rows * n);
    tl_matvec(o + r, tl_stage, xq, ws + r, n, rows, xs);
  }
}

static int16_t to_cache(int32_t v) {
  v >>= 6;
  if (v > 32767) v = 32767;
  if (v < -32768) v = -32768;
  return (int16_t)v;
}

static void rope(int32_t *v, int n, int p) {
  const int16_t *c = tl_rope_cos + p * (HS / 2);
  const int16_t *s = tl_rope_sin + p * (HS / 2);
  for (int i = 0; i < n; i += 2) {
    int j = (i % HS) / 2;
    int32_t a = v[i], b = v[i + 1];
    v[i] = (int32_t)(((int64_t)a * c[j] - (int64_t)b * s[j]) >> 15);
    v[i + 1] = (int32_t)(((int64_t)a * s[j] + (int64_t)b * c[j]) >> 15);
  }
}

// ---------------------------------------------------------------- forward

static void embed(int token) {
  const int8_t *e = tl_emb_q + token * TL_DIM;
  int32_t es = tl_emb_s[token];
  for (int i = 0; i < TL_DIM; i++) x[i] = (e[i] * es) >> 8;       // Q24 -> Q16
}

static void attn_layer(int l, int p) {
    rmsnorm(xb, x, tl_rms_att + l * TL_DIM);
    int32_t xs = quant_vec(xb, TL_DIM);
    matmul(q, xs, tl_wq_q + l * TL_DIM * TL_DIM, tl_wq_s + l * TL_DIM, TL_DIM, TL_DIM);
    matmul(kv, xs, tl_wk_q + l * KVDIM * TL_DIM, tl_wk_s + l * KVDIM, TL_DIM, KVDIM);
    rope(q, TL_DIM, p);
    rope(kv, KVDIM, p);
    for (int i = 0; i < KVDIM; i++) key_cache[l][p][i] = to_cache(kv[i]);
    matmul(kv, xs, tl_wv_q + l * KVDIM * TL_DIM, tl_wv_s + l * KVDIM, TL_DIM, KVDIM);
    for (int i = 0; i < KVDIM; i++) val_cache[l][p][i] = to_cache(kv[i]);

    for (int h = 0; h < TL_HEADS; h++) {
      int ko = (h / KV_MUL) * HS;
      tl_attn_head(q + h * HS, key_cache[l][0] + ko, val_cache[l][0] + ko, KVDIM, p + 1,
                   HS, inv_sqrt_hs, att, xb + h * HS);
    }
    xs = quant_vec(xb, TL_DIM);
    matmul(xb2, xs, tl_wo_q + l * TL_DIM * TL_DIM, tl_wo_s + l * TL_DIM, TL_DIM, TL_DIM);
    for (int i = 0; i < TL_DIM; i++) x[i] += xb2[i];
}

static void ffn_layer(int l) {
    rmsnorm(xb, x, tl_rms_ffn + l * TL_DIM);
    int32_t xs = quant_vec(xb, TL_DIM);
    matmul(hb, xs, tl_w1_q + l * TL_HIDDEN * TL_DIM, tl_w1_s + l * TL_HIDDEN, TL_DIM, TL_HIDDEN);
    matmul(hb2, xs, tl_w3_q + l * TL_HIDDEN * TL_DIM, tl_w3_s + l * TL_HIDDEN, TL_DIM, TL_HIDDEN);
    for (int i = 0; i < TL_HIDDEN; i++) {
      int32_t v = hb[i];
      // silu(v) = v * sigmoid(v)
      int32_t en = tl_exp_neg(v >= 0 ? -v : v);                        // e^-|v|
      int32_t sp = (int32_t)(0xFFFFFFFFu / (uint32_t)(65536 + en) >> 0); // sigmoid(|v|), Q16
      if (sp > 65536) sp = 65536;
      int32_t sig = v >= 0 ? sp : 65536 - sp;
      v = (int32_t)(((int64_t)v * sig) >> 16);
      hb[i] = (int32_t)(((int64_t)v * hb2[i]) >> 16);
    }
    xs = quant_vec(hb, TL_HIDDEN);
    matmul(xb, xs, tl_w2_q + l * TL_DIM * TL_HIDDEN, tl_w2_s + l * TL_DIM, TL_HIDDEN, TL_DIM);
    for (int i = 0; i < TL_DIM; i++) x[i] += xb[i];
}

static void final_logits(void) {
  rmsnorm(x, x, tl_rms_final);
  int32_t xs = quant_vec(x, TL_DIM);
  matmul(logits, xs, tl_emb_q, tl_emb_s, TL_DIM, TL_VOCAB);
}

// ---------------------------------------------------------------- sampling

static uint32_t rnd(void) {
  rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5;
  return rng;
}

static int sample(void) {
  int best = 0;
  for (int i = 1; i < TL_VOCAB; i++) if (logits[i] > logits[best]) best = i;
  if (temp <= 0) return best;
  int32_t mx = logits[best];
  int64_t sum = 0;
  int64_t invt = ((int64_t)1 << 32) / temp;  // 1/T, Q16
  for (int i = 0; i < TL_VOCAB; i++) {
    int64_t dd = ((int64_t)(logits[i] - mx) * invt) >> 16;
    int32_t d = dd < -(16 << 16) ? -(16 << 16) : (int32_t)dd;
    logits[i] = tl_exp_neg(d);
    sum += logits[i];
  }
  int64_t r = (int64_t)((rnd() >> 8) * (uint64_t)sum >> 24);
  for (int i = 0; i < TL_VOCAB; i++) {
    r -= logits[i];
    if (r < 0) return i;
  }
  return best;
}

// ---------------------------------------------------------------- tokenizer

static int tok_len(int t) { return tl_tok_off[t + 1] - tl_tok_off[t]; }

static int tok_find(const uint8_t *s, int n) {
  for (int t = 0; t < TL_VOCAB; t++)
    if (tok_len(t) == n && memcmp(tl_tok_str + tl_tok_off[t], s, (size_t)n) == 0) return t;
  return -1;
}

// SentencePiece-style BPE as in llama2.c (dummy prefix space, byte fallback).
static int encode(const char *text) {
  int n = 0;
  ptoks[n++] = TOK_BOS;
  if (!text || !*text) return n;
  uint8_t sp = ' ';
  ptoks[n++] = (uint16_t)tok_find(&sp, 1);
  for (const uint8_t *c = (const uint8_t *)text; *c; c++) {
    if (n >= PROMPT_MAX) return -1;
    int t = tok_find(c, 1);
    ptoks[n++] = (uint16_t)(t >= 0 ? t : *c + 3);
  }
  uint8_t tmp[64];
  for (;;) {
    int32_t best = INT32_MIN; int bi = -1, bt = -1;
    for (int i = 1; i + 1 < n; i++) {
      int a = ptoks[i], b = ptoks[i + 1], la = tok_len(a), lb = tok_len(b);
      if (la + lb > (int)sizeof tmp) continue;
      memcpy(tmp, tl_tok_str + tl_tok_off[a], (size_t)la);
      memcpy(tmp + la, tl_tok_str + tl_tok_off[b], (size_t)lb);
      int t = tok_find(tmp, la + lb);
      if (t >= 0 && tl_tok_score[t] > best) { best = tl_tok_score[t]; bi = i; bt = t; }
    }
    if (bi < 0) break;
    ptoks[bi] = (uint16_t)bt;
    memmove(ptoks + bi + 1, ptoks + bi + 2, (size_t)(n - bi - 2) * sizeof ptoks[0]);
    n--;
  }
  return n;
}

static int decode(int prev, int t, char *out, int cap) {
  const uint8_t *s = tl_tok_str + tl_tok_off[t];
  int n = tok_len(t);
  if (prev == TOK_BOS && n > 0 && s[0] == ' ') { s++; n--; }
  if (n == 6 && s[0] == '<' && s[1] == '0' && s[2] == 'x' && s[5] == '>') {
    int v = 0;
    for (int i = 3; i < 5; i++) {
      int c = s[i];
      v = v * 16 + (c <= '9' ? c - '0' : (c | 32) - 'a' + 10);
    }
    out[0] = (char)v; out[1] = 0;
    return 1;
  }
  if (n > cap - 1) n = cap - 1;
  memcpy(out, s, (size_t)n);
  out[n] = 0;
  return n;
}

// ---------------------------------------------------------------- API

int tl_begin(const char *prompt, int32_t temp_q16, uint32_t seed) {
  int n = encode(prompt);
  if (n < 0) return -1;
  ptok_n = n; ptok_i = 0; pos = 0; done = 0;
  temp = temp_q16;
  rng = seed ? seed : 0x2545F491u;
  cur_tok = TOK_BOS;
  sub = 0;
  inv_sqrt_hs = (int32_t)(((int64_t)1 << 32) / isqrt64((uint64_t)HS << 32));
  return 0;
}

int tl_step(char *out, int cap) {
  out[0] = 0;
  if (done) return -1;
  if (pos >= TL_SEQ) { done = 1; return -1; }
  if (sub == 0) {
    fwd_tok = ptok_i < ptok_n ? ptoks[ptok_i++] : cur_tok;
    embed(fwd_tok);
    sub = 1;
    return TL_BUSY;
  }
  if (sub <= 2 * TL_LAYERS) {
    int l = (sub - 1) / 2;
    if (sub & 1) attn_layer(l, pos); else ffn_layer(l);
    sub++;
    return TL_BUSY;
  }
  final_logits();
  sub = 0;
  pos++;
  int tok = fwd_tok;
  if (ptok_i < ptok_n) return 0;              // still reading the prompt
  int next = sample();
  if (next == TOK_BOS || next == TOK_EOS) { done = 1; return -1; }
  int len = decode(tok, next, out, cap);
  cur_tok = next;
  return len;
}

int tl_pos(void) { return pos; }
#endif
