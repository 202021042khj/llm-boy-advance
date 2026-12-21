# Builds the GBA ROM.
#  1. Host: asset generators (Node 24) write rom/gen/ (+ bridge/assets/font_metrics.json).
#     node tools/fontconv, node tools/palgen, node tools/strgen - in that order
#     (strgen measures string widths with fontconv's metrics). A missing tool
#     folder is skipped with a warning; a failing tool stops the build.
#  2. Docker: make inside devkitpro/devkitarm:latest (no Node in the image).
# The devkitPro package server is blocked on the company network, so the
# toolchain comes from Docker Hub instead (devkitpro/devkitarm).
#
# Usage:  ./scripts/build-rom.ps1               # build rom/llm-boy-advance.gba
#         ./scripts/build-rom.ps1 -Test         # build rom/llm-boy-advance-test.gba (TEST=1)
#         ./scripts/build-rom.ps1 "TEST=1"      # same (make-style argument, spec 11.4)
#         ./scripts/build-rom.ps1 clean         # clean (no asset generation)
#         ./scripts/build-rom.ps1 -SkipAssets   # make only, reuse existing rom/gen/

param(
    [Parameter(Position = 0)][string]$Target = "",
    [switch]$Test,
    [switch]$SkipAssets
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot

$makeArgs = @()
if ($Target -ne "") { $makeArgs += $Target }
if ($Test -and ($makeArgs -notcontains "TEST=1")) { $makeArgs += "TEST=1" }
$isTest = $makeArgs -contains "TEST=1"
$isClean = $makeArgs -contains "clean"

# --- 1. host asset generation ------------------------------------------------
if (-not $isClean -and -not $SkipAssets) {
    $node = Get-Command node -ErrorAction SilentlyContinue
    foreach ($tool in @("fontconv", "palgen", "strgen", "musgen", "tinyllm")) {
        $dir = Join-Path $repo "tools\$tool"
        if (-not (Test-Path $dir)) {
            Write-Warning "tools\$tool not found - skipping (rom/gen/ outputs of $tool will be missing)"
            continue
        }
        if (-not $node) { throw "node not found on PATH (needed for tools\$tool)" }
        Write-Host "== node tools/$tool"
        Push-Location $repo
        try {
            & $node.Source "tools/$tool"
            if ($LASTEXITCODE -ne 0) { throw "tools/$tool failed ($LASTEXITCODE)" }
        } finally {
            Pop-Location
        }
    }
}

# --- 2. make in Docker -------------------------------------------------------
$docker = "docker"
if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    $docker = "C:\Program Files\Docker\Docker\resources\bin\docker.exe"
}

$makeCmd = ("make " + ($makeArgs -join " ")).Trim()
Write-Host "== $makeCmd (devkitpro/devkitarm)"
& $docker run --rm `
    -v "${repo}:/work" `
    -w /work/rom `
    devkitpro/devkitarm:latest `
    bash -lc $makeCmd

if ($LASTEXITCODE -ne 0) { throw "ROM build failed ($LASTEXITCODE)" }
if (-not $isClean) {
    $name = if ($isTest) { "llm-boy-advance-test.gba" } else { "llm-boy-advance.gba" }
    # EWRAM 0x0203F000.. holds the fixed-address result structs (ui/linktest.c, ui/chat.c):
    # static EWRAM data must end below it, or they overwrite each other every frame.
    $map = Join-Path $repo ("rom\" + [IO.Path]::GetFileNameWithoutExtension($name) + ".map")
    $m = Select-String -Path $map -Pattern '(0x[0-9a-fA-F]+)\s+__sbss_end__ = ABSOLUTE' | Select-Object -First 1
    if ($m -and [Convert]::ToInt64($m.Matches[0].Groups[1].Value, 16) -ge 0x0203F000) {
        throw "EWRAM data ends at $($m.Matches[0].Groups[1].Value), past the result structs at 0x0203F000"
    }
    Get-Item (Join-Path $repo "rom\$name") | Select-Object Name, Length
}
