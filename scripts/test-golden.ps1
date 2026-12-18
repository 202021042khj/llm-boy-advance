# Golden screenshot harness (spec 11.6 T2/T3, contract docs/m1/contracts.md 7.3).
#
# Usage:  ./scripts/test-golden.ps1                    # build TEST=1 ROM, run every scene, compare
#         ./scripts/test-golden.ps1 -NoBuild           # reuse rom/llm-boy-advance-test.gba as is
#         ./scripts/test-golden.ps1 -Scene "chat_*"    # only scenes matching the wildcard
#         ./scripts/test-golden.ps1 -Update            # write actual shots to tests/golden/<shot>.png
#         ./scripts/test-golden.ps1 -TimeoutSec 90     # per-scene wall-clock limit (default 60)
#
# Per scene (tests/golden/scenes/<scene>.lua):
#   1. empty tests/golden/out/<scene>/, copy the ROM there (its .sav stays there,
#      so every scene starts from the same blank save)
#   2. write out/<scene>/run.generated.lua = prelude (absolute out dir, scene
#      name, mailbox/counter addresses from the .map) + tests/golden/lib/harness.lua
#      + the scene wrapped in a function + "lba_run(SCENE)"
#   3. mGBA.exe --script run.generated.lua <rom copy>  (window NOT minimized:
#      mGBA stops emulating frames while minimized; SDL_AUDIODRIVER=dummy)
#   4. wait for out/<scene>/DONE or the timeout, kill mGBA
#   5. read result.json (ok, failures, expects, counters), then per shot
#      node tools/pngdiff <actual> <golden> <diff>  -> 0 differing pixels required
# Summary: table on stdout + tests/golden/out/summary.txt + summary.json.
# Exit code 1 if any scene/shot failed, 0 otherwise.

param(
    [string]$Scene = "*",
    [switch]$Update,
    [switch]$NoBuild,
    [int]$TimeoutSec = 60
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$utf8 = New-Object System.Text.UTF8Encoding $false

$goldenDir = Join-Path $repo "tests\golden"
$sceneDir = Join-Path $goldenDir "scenes"
$outRoot = Join-Path $goldenDir "out"
$harnessLua = Join-Path $goldenDir "lib\harness.lua"
$rom = Join-Path $repo "rom\llm-boy-advance-test.gba"
$map = Join-Path $repo "rom\llm-boy-advance-test.map"
$pngdiff = Join-Path $repo "tools\pngdiff"

function To-LuaPath([string]$p) { return ($p -replace '\\', '/') }
function To-LuaString([string]$s) { return '"' + ($s -replace '\\', '\\' -replace '"', '\"') + '"' }

# --- 1. build ----------------------------------------------------------------
if (-not $NoBuild) {
    Write-Host "== scripts/build-rom.ps1 -Test"
    & (Join-Path $PSScriptRoot "build-rom.ps1") -Test
}
if (-not (Test-Path $rom)) { throw "test ROM not found: $rom (run scripts/build-rom.ps1 -Test)" }
if (-not (Test-Path $map)) { throw "map file not found: $map (rom/Makefile writes it with -Wl,-Map)" }

# --- 2. symbols from the .map --------------------------------------------------
function Resolve-Symbol([string]$name) {
    $re = '^\s+0x([0-9a-fA-F]+)\s+' + [regex]::Escape($name) + '\s*$'
    $hit = $null
    foreach ($line in [System.IO.File]::ReadLines($map)) {
        $m = [regex]::Match($line, $re)
        if ($m.Success) { $hit = $m.Groups[1].Value; break }
    }
    if (-not $hit) { throw "symbol $name missing from $(Split-Path -Leaf $map) - gc'd? test_mailbox_poll must reference it" }
    $addr = [Convert]::ToUInt64($hit, 16)
    if ($addr -lt 0x02000000 -or $addr -gt 0x0203FFFF) {
        throw ("symbol {0} at 0x{1:X8} is outside EWRAM 0x02000000-0x0203FFFF - symbol missing - gc'd? test_mailbox_poll must reference it" -f $name, $addr)
    }
    return $addr
}
$mbAddr = Resolve-Symbol "lba_test_mailbox"
$tcAddr = Resolve-Symbol "lba_test_counters"
Write-Host ("== lba_test_mailbox 0x{0:X8}, lba_test_counters 0x{1:X8}" -f $mbAddr, $tcAddr)

# --- 3. tools ----------------------------------------------------------------
$mgba = Get-ChildItem (Join-Path $repo "tools\mgba-nightly") -Recurse -Filter "mGBA.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName | Select-Object -Last 1
if (-not $mgba) { throw "mGBA nightly not found under tools\mgba-nightly" }
$mgbaBuild = Split-Path -Leaf (Split-Path -Parent $mgba.FullName)
Write-Host "== mGBA: $mgbaBuild"
$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) { throw "node not found on PATH (needed for tools/pngdiff)" }

$scenes = @(Get-ChildItem $sceneDir -Filter "*.lua" | Where-Object { $_.BaseName -like $Scene } | Sort-Object Name)
if ($scenes.Count -eq 0) { throw "no scenes in tests\golden\scenes match '$Scene'" }

New-Item -ItemType Directory -Force $outRoot | Out-Null
$harnessText = [System.IO.File]::ReadAllText($harnessLua, $utf8)
$env:SDL_AUDIODRIVER = "dummy"

$rows = New-Object System.Collections.Generic.List[object]
$allShots = @{}
$anyFail = $false

foreach ($sc in $scenes) {
    $name = $sc.BaseName
    $out = Join-Path $outRoot $name
    $row = [ordered]@{ scene = $name; ok = $false; frames = 0; shots = @(); failures = New-Object System.Collections.Generic.List[string] }
    Write-Host ""
    Write-Host "== scene $name"

    if (Test-Path $out) { Remove-Item (Join-Path $out "*") -Recurse -Force }
    New-Item -ItemType Directory -Force $out | Out-Null
    $romCopy = Join-Path $out "rom.gba"
    Copy-Item $rom $romCopy

    # generated script: prelude + harness + scene + run
    $sceneText = [System.IO.File]::ReadAllText($sc.FullName, $utf8)
    if ($sceneText.Length -gt 0 -and $sceneText[0] -eq [char]0xFEFF) { $sceneText = $sceneText.Substring(1) }
    $prelude = @(
        "-- GENERATED by scripts/test-golden.ps1 - do not edit",
        ("LBA_OUT_DIR    = " + (To-LuaString (To-LuaPath $out))),
        ("LBA_SCENE_NAME = " + (To-LuaString $name)),
        ("LBA_MB_ADDR    = 0x{0:X8}" -f $mbAddr),
        ("LBA_TC_ADDR    = 0x{0:X8}" -f $tcAddr),
        ""
    ) -join "`n"
    $gen = $prelude + "`n" + $harnessText + "`n" +
        "local SCENE = (function()`n" + $sceneText + "`nend)()`n" +
        "lba_run(SCENE)`n"
    $genPath = Join-Path $out "run.generated.lua"
    [System.IO.File]::WriteAllText($genPath, ($gen -replace "`r`n", "`n"), $utf8)

    # wall-clock limit: at least the scene's own frame budget at 60 fps + slack
    $limit = $TimeoutSec
    $tm = [regex]::Match($sceneText, 'timeout_frames\s*=\s*(\d+)')
    if ($tm.Success) {
        $need = [int][math]::Ceiling([int]$tm.Groups[1].Value / 60.0) + 15
        if ($need -gt $limit) { $limit = $need }
    }

    $p = Start-Process -FilePath $mgba.FullName -ArgumentList @("--script", "`"$genPath`"", "`"$romCopy`"") -PassThru
    $deadline = (Get-Date).AddSeconds($limit)
    $done = Join-Path $out "DONE"
    while (-not (Test-Path $done) -and (Get-Date) -lt $deadline -and -not $p.HasExited) { Start-Sleep -Milliseconds 200 }
    $timedOut = -not (Test-Path $done)
    if (-not $p.HasExited) {
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        try { $p.WaitForExit(5000) | Out-Null } catch { }
    }

    if (-not (Test-Path (Join-Path $out "LOADED"))) {
        $row.failures.Add("script never loaded (mGBA --script failed?)")
    }
    if ($timedOut) {
        if ($p.HasExited -and $p.ExitCode -ne $null -and (Get-Date) -lt $deadline) {
            $row.failures.Add("mGBA exited (code $($p.ExitCode)) before DONE")
        } else {
            $row.failures.Add("timeout after ${limit}s without DONE")
        }
    }

    $resultPath = Join-Path $out "result.json"
    $result = $null
    if (Test-Path $resultPath) {
        try { $result = [System.IO.File]::ReadAllText($resultPath, $utf8) | ConvertFrom-Json }
        catch { $row.failures.Add("result.json unreadable: $($_.Exception.Message)") }
    } elseif (-not $timedOut) {
        $row.failures.Add("result.json missing")
    }

    if ($result) {
        $row.frames = $result.frames
        foreach ($f in @($result.failures)) { if ($f) { $row.failures.Add([string]$f) } }
        if (-not $result.ok -and @($result.failures).Count -eq 0) { $row.failures.Add("result.json ok=false") }
        # counters JSON next to the shots (also embedded in result.json)
        [System.IO.File]::WriteAllText((Join-Path $out "counters.json"), ($result.counters | ConvertTo-Json -Compress) + "`n", $utf8)

        $shotRows = New-Object System.Collections.Generic.List[string]
        foreach ($shot in @($result.shots)) {
            if (-not $shot) { continue }
            if ($allShots.ContainsKey($shot)) {
                $row.failures.Add("shot name '$shot' also used by scene $($allShots[$shot])")
            } else {
                $allShots[$shot] = $name
            }
            $actual = Join-Path $out "$shot.png"
            $golden = Join-Path $goldenDir "$shot.png"
            $diff = Join-Path $out "$shot.diff.png"
            if (-not (Test-Path $actual)) {
                $row.failures.Add("shot $shot.png was not written")
                $shotRows.Add("${shot}:missing")
                continue
            }
            if ($Update) {
                Copy-Item $actual $golden -Force
                $shotRows.Add("${shot}:updated")
                continue
            }
            if (-not (Test-Path $golden)) {
                $row.failures.Add("golden tests/golden/$shot.png missing - run with -Update")
                $shotRows.Add("${shot}:no-golden")
                continue
            }
            $lines = @(& $node.Source $pngdiff $actual $golden $diff)
            $code = $LASTEXITCODE
            $human = ($lines | Where-Object { $_ -notlike "PNGDIFF_JSON *" }) -join " "
            if ($code -eq 0) {
                $shotRows.Add("${shot}:same")
            } elseif ($code -eq 1) {
                $row.failures.Add("shot ${shot}: $human")
                $shotRows.Add("${shot}:DIFF")
            } else {
                $row.failures.Add("shot ${shot}: pngdiff error (exit $code) $human")
                $shotRows.Add("${shot}:error")
            }
        }
        $row.shots = @($shotRows)
        if (@($result.shots).Count -eq 0) { $row.failures.Add("scene took no shots") }
    }

    $row.ok = ($row.failures.Count -eq 0)
    if (-not $row.ok) { $anyFail = $true }
    foreach ($f in $row.failures) { Write-Host "   FAIL $f" }
    Write-Host ("   {0}  frames={1}  shots={2}" -f $(if ($row.ok) { "PASS" } else { "FAIL" }), $row.frames, ($row.shots -join ","))
    $rows.Add([pscustomobject]$row)
}

# --- summary -------------------------------------------------------------------
$mode = if ($Update) { "update" } else { "compare" }
$lines = New-Object System.Collections.Generic.List[string]
$lines.Add("golden summary  mode=$mode  mGBA=$mgbaBuild  rom=$(Split-Path -Leaf $rom)")
$lines.Add(("mailbox=0x{0:X8} counters=0x{1:X8}" -f $mbAddr, $tcAddr))
$lines.Add("")
$lines.Add(("{0,-28} {1,-5} {2,7}  {3}" -f "scene", "res", "frames", "shots / failures"))
$lines.Add(("{0,-28} {1,-5} {2,7}  {3}" -f ("-" * 28), "-----", "-------", ("-" * 40)))
foreach ($r in $rows) {
    $res = if ($r.ok) { "PASS" } else { "FAIL" }
    $lines.Add(("{0,-28} {1,-5} {2,7}  {3}" -f $r.scene, $res, $r.frames, ($r.shots -join ", ")))
    foreach ($f in $r.failures) { $lines.Add(("{0,-28} {1,-5} {2,7}    - {3}" -f "", "", "", $f)) }
}
$passN = @($rows | Where-Object { $_.ok }).Count
$lines.Add("")
$lines.Add("$passN/$($rows.Count) scenes passed")

Write-Host ""
foreach ($l in $lines) { Write-Host $l }
[System.IO.File]::WriteAllText((Join-Path $outRoot "summary.txt"), (($lines -join "`n") + "`n"), $utf8)
$summaryObj = [ordered]@{
    mode = $mode; mgba = $mgbaBuild
    mailbox = ("0x{0:X8}" -f $mbAddr); counters = ("0x{0:X8}" -f $tcAddr)
    passed = $passN; total = $rows.Count
    scenes = @($rows | ForEach-Object { [ordered]@{ scene = $_.scene; ok = $_.ok; frames = $_.frames; shots = @($_.shots); failures = @($_.failures) } })
}
[System.IO.File]::WriteAllText((Join-Path $outRoot "summary.json"), ($summaryObj | ConvertTo-Json -Depth 6) + "`n", $utf8)

if ($anyFail) { exit 1 }
exit 0
