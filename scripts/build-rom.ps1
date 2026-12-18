# Builds the GBA ROM inside the official devkitPro Docker image.
# The devkitPro package server is blocked on the company network, so the
# toolchain comes from Docker Hub instead (devkitpro/devkitarm).
#
# Usage:  ./scripts/build-rom.ps1          # build
#         ./scripts/build-rom.ps1 clean    # clean

param([string]$Target = "")

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$docker = "docker"
if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    $docker = "C:\Program Files\Docker\Docker\resources\bin\docker.exe"
}

& $docker run --rm `
    -v "${repo}:/work" `
    -w /work/rom `
    devkitpro/devkitarm:latest `
    bash -lc "make $Target"

if ($LASTEXITCODE -ne 0) { throw "ROM build failed ($LASTEXITCODE)" }
if ($Target -eq "") { Get-Item (Join-Path $repo "rom\llm-boy-advance.gba") | Select-Object Name, Length }
