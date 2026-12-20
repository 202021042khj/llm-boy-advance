# M1 full test run (spec 13 M1, docs/m1/contracts.md). Stops at the first failing step.
#   1 asset generators   2 build (normal)   3 build -Test   4 VRAM-write grep check (contracts 2)
#   5 fontconv --selftest   6 pngdiff test   7 smoke   8 golden   9 budget report
# Usage: ./scripts/test-all.ps1 [-UpdateGoldens] [-SkipBuild]
param(
    [switch]$UpdateGoldens,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$passed = @()

function Show-Summary {
    Write-Host ""; Write-Host "== test-all summary"
    foreach ($s in $script:passed) { Write-Host "  PASS  $s" }
}

function Step([string]$Name, [scriptblock]$Body) {
    Write-Host ""; Write-Host "==== [$Name]"
    $ok = $true
    Push-Location $repo
    try {
        $global:LASTEXITCODE = 0
        & $Body
        if ($LASTEXITCODE -ne 0) { $ok = $false; $why = "exit $LASTEXITCODE" }
    } catch { $ok = $false; $why = $_.Exception.Message }
    finally { Pop-Location }
    if (-not $ok) {
        Show-Summary
        Write-Host "  FAIL  $Name ($why)"
        Write-Host "== test-all FAILED at: $Name"
        exit 1
    }
    $script:passed += $Name
}

$vramPattern = '\b(MEM_VRAM|MEM_PAL|MEM_OAM|vid_mem|m3_mem|m4_mem|tile_mem|tile8_mem|tile_mem_obj|se_mem|pal_bg_mem|pal_obj_mem|pal_bg_bank|pal_obj_bank|oam_mem|obj_mem|obj_aff_mem|tte_[a-z_]+)\b|0x0[567]0[0-9A-Fa-f]{5}|REG_(DISPCNT|BG[0-3](CNT|HOFS|VOFS)|WIN[01][HV]|WININ|WINOUT|BLDCNT|BLDALPHA|BLDY|MOSAIC)\b'

if (-not $SkipBuild) {
    Step "asset generators" {
        foreach ($t in "fontconv", "palgen", "strgen", "musgen") {
            Write-Host "== node tools/$t"
            node "tools/$t"; if ($LASTEXITCODE -ne 0) { throw "tools/$t failed" }
        }
    }
    Step "build (normal)" { & "$repo/scripts/build-rom.ps1" -SkipAssets }
    Step "build (-Test)"  { & "$repo/scripts/build-rom.ps1" -Test -SkipAssets }
}
Step "VRAM write grep check" {
    $commit = (Resolve-Path "$repo/rom/src/gfx/commit.c").Path
    $dirs = @("$repo/rom/src", "$repo/rom/test") | Where-Object { Test-Path $_ }
    $hits = Get-ChildItem -Path $dirs -Recurse -File |
        Where-Object { $_.FullName -ne $commit } |
        Select-String -Pattern $vramPattern -CaseSensitive
    if ($hits) {
        Write-Host "VRAM/OAM/PAL/display-IO writes outside rom/src/gfx/commit.c:"
        $hits | ForEach-Object { Write-Host ("{0}:{1}: {2}" -f $_.Path, $_.LineNumber, $_.Line.Trim()) }
        throw "grep check found $(@($hits).Count) line(s)"
    }
    Write-Host "ok: only rom/src/gfx/commit.c touches VRAM/OAM/PAL/display IO"
}
Step "ROM header check (#28)" { node scripts/lib/rom-header-check.mjs }
Step "fontconv --selftest" { node tools/fontconv --selftest }
Step "pngdiff test" { node tools/pngdiff/test.js }
Step "smoke" { & "$repo/scripts/smoke-rom.ps1" }
Step "golden" {
    if ($UpdateGoldens) { & "$repo/scripts/test-golden.ps1" -NoBuild -Update }
    else { & "$repo/scripts/test-golden.ps1" -NoBuild }
}
Step "budget report" { node scripts/lib/budget-report.mjs }
Show-Summary
Write-Host "== test-all PASSED"
