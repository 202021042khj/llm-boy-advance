# Windows counterpart of fetch-tinyllm.sh: stories260K + tok512 (karpathy/tinyllamas, MIT),
# pinned revision, SHA-256 checked, into tools/downloads/tinyllm/ (gitignored).
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $repo "tools/downloads/tinyllm"
$rev = "0bd21da7698eaf29a0d7de3992de8a46ef624add"
$base = "https://huggingface.co/karpathy/tinyllamas/resolve/$rev/stories260K"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$files = [ordered]@{
  "stories260K.bin" = "b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696"
  "tok512.bin"      = "037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312"
}
foreach ($name in $files.Keys) {
  $f = Join-Path $dir $name
  if ((Test-Path $f) -and ((Get-FileHash -Algorithm SHA256 $f).Hash.ToLower() -eq $files[$name])) { Write-Host "tinyllm: $name ok"; continue }
  Write-Host "tinyllm: downloading $name"
  Invoke-WebRequest -UseBasicParsing -Uri "$base/$name" -OutFile "$f.part"
  if ((Get-FileHash -Algorithm SHA256 "$f.part").Hash.ToLower() -ne $files[$name]) { Remove-Item "$f.part"; throw "tinyllm: $name checksum mismatch" }
  Move-Item -Force "$f.part" $f
}
