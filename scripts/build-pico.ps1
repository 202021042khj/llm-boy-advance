# Windows counterpart of build-pico.sh (Git Bash would rewrite the Docker volume paths).
# Usage: pwsh scripts/build-pico.ps1 [-TestOnly]
param([switch]$TestOnly)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$image = 'lba-pico-sdk:2.1.1'
docker build -q -t $image (Join-Path $repo 'firmware/pico-link') | Out-Null
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$fw = if ($TestOnly) { '0' } else { '1' }
$script = @'
set -euo pipefail
mkdir -p build/test
pioasm -o hex src/gba_spi.pio build/test/gba_spi.hex
cc -std=c11 -O1 -Wall -Wextra -Werror -Isrc test/test_link.c src/link_core.c -o build/test/test_link
build/test/test_link build/test/gba_spi.hex
if [ "$BUILD_FW" = 1 ]; then
  cmake -S . -B build -DPICO_BOARD=pico -DCMAKE_BUILD_TYPE=Release >/dev/null
  cmake --build build -j
  ls -l build/lba-pico-link.uf2
fi
'@
docker run --rm -e BUILD_FW=$fw -v "${repo}:/work" -w /work/firmware/pico-link $image bash -c ($script -replace "`r", '')
exit $LASTEXITCODE
