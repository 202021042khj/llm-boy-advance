#!/usr/bin/env bash
# Host check of the on-GBA model engine (rom/src/llm): fetches the model, generates
# rom/gen/tinyllm_model.*, builds tools/tinyllm/host_test.c with the system compiler and
# compares a greedy story with the float reference (tools/tinyllm/ref.js). Integer
# rounding lets the two drift apart after a while, so only the first sentences must match.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo"
./scripts/fetch-tinyllm.sh
node tools/tinyllm
out="$(mktemp -d)"
${CC:-cc} -O2 -std=c11 -Wall -Wextra -Werror -I rom/src/llm -I rom/gen \
  tools/tinyllm/host_test.c rom/src/llm/tinyllm.c rom/src/llm/tl_dot.iwram.c rom/gen/tinyllm_model.c -o "$out/tl"
got="$("$out/tl" 40 2>/dev/null | head -c 120)"
want="$(node tools/tinyllm/ref.js 40 | tail -1 | head -c 120)"
echo "engine: $got"
echo "float : $want"
n=60   # first 60 characters must agree
[ "${got:0:$n}" = "${want:0:$n}" ] || { echo "tinyllm: integer engine diverged from the float reference" >&2; exit 1; }
"$out/tl" 60 "Tom had a dog" 0.8 >/dev/null 2>&1
echo "tinyllm: ok"
