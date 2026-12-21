// Host check of rom/src/llm/tinyllm.c: greedy story ids + text.
// cc -O2 -I rom/src/llm -I rom/gen tools/tinyllm/host_test.c rom/src/llm/tinyllm.c rom/gen/tinyllm_model.c
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include "tinyllm.h"
int tl_last_token(void);
int main(int argc, char **argv) {
  int steps = argc > 1 ? atoi(argv[1]) : 100;
  const char *prompt = argc > 2 ? argv[2] : "";
  int32_t temp = argc > 3 ? (int32_t)(atof(argv[3]) * 65536) : 0;
  if (tl_begin(prompt, temp, 42) < 0) { fprintf(stderr, "prompt too long\n"); return 1; }
  char buf[32];
  clock_t c0 = clock();
  while (tl_pos() < steps) {
    int n = tl_step(buf, sizeof buf);
    if (n == TL_BUSY) continue;
    if (n < 0) break;
    fputs(buf, stdout);
  }
  double s = (double)(clock() - c0) / CLOCKS_PER_SEC;
  fprintf(stderr, "\n[%d forward passes, %.1f ms each on host]\n", tl_pos(), 1000 * s / (tl_pos() ? tl_pos() : 1));
  putchar('\n');
  return 0;
}
