# Boots the built ROM in mGBA nightly with a Lua script, waits for the
# screenshot marker, then closes mGBA. Output: tests/smoke/out/boot.png

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$mgba = Get-ChildItem (Join-Path $repo "tools\mgba-nightly") -Recurse -Filter "mGBA.exe" | Select-Object -First 1
if (-not $mgba) { throw "mGBA nightly not found under tools\mgba-nightly" }

$out = Join-Path $repo "tests\smoke\out"
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item (Join-Path $out "*") -Force -ErrorAction SilentlyContinue

$env:SDL_AUDIODRIVER = "dummy"
$rom = Join-Path $repo "rom\llm-boy-advance.gba"
# mGBA's Lua cannot read env vars: bake the output path into a generated copy.
$script = Join-Path $out "shot.generated.lua"
(Get-Content (Join-Path $repo "tests\smoke\shot.lua") -Raw).Replace("__OUT_DIR__", ($out -replace '\\', '/')) |
    Set-Content -Encoding ascii $script

$p = Start-Process -FilePath $mgba.FullName -ArgumentList @("--script", "`"$script`"", "`"$rom`"") -PassThru  # not minimized: mGBA stops running frames while minimized
$deadline = (Get-Date).AddSeconds(30)
while (-not (Test-Path (Join-Path $out "DONE")) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 250 }
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue

if (-not (Test-Path (Join-Path $out "boot.png"))) { throw "no screenshot produced within 30s" }
Get-Item (Join-Path $out "boot.png") | Select-Object Name, Length
