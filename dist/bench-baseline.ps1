# bench-baseline.ps1: reproducible resource baseline for docs/dev/BASELINE.md.
#
#   .\dist\bench-baseline.ps1
#   .\dist\bench-baseline.ps1 -Out .\bench\2026-12-24-baseline -Runs 5 -SpaceRuns 2
#
# - Generates a light corpus with dist\make-bench-test.ps1 -NoLarge (skipped if -Corpus exists).
# - Runs dist\bench.ps1 over every corpus file (Viewer time to first pixel, peak private and
#   working-set memory; idle Helper private bytes), saving bench.txt and the raw CSVs.
# - Runs dist\compare-quicklook.ps1 -Invoke Space -OnePerType (Space pressed in Explorer, time
#   from the key until the preview settles, Helper + Viewer RAM), saving space\summary.csv.
# - Packs the release zip and writes sizes.txt (exe, zip, pdfium.dll; SHA-256).
#
# Needs an interactive desktop for the Space run (use -SkipSpace without one) and the release
# exe already built: cargo build --release (or pass -Exe). pdfium.dll may be passed with -Pdfium.
param(
  [string]$Out = "",
  [string]$Corpus = "",
  [string]$Exe = "",
  [string]$Pdfium = "",
  [int]$Runs = 5,
  [int]$SpaceRuns = 2,
  [int]$StableMs = 1500,
  [switch]$SkipSpace,
  [switch]$KeepZip
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
if (-not $Exe) {
  $Exe = Join-Path $root "target\release\quickloop.exe"
  if (-not (Test-Path -LiteralPath $Exe)) { $Exe = Join-Path $here "quickloop.exe" }
}
if (-not $Pdfium) { $Pdfium = Join-Path $here "pdfium.dll" }
if (-not (Test-Path -LiteralPath $Exe)) { throw "quickloop.exe not found at $Exe (run cargo build --release or pass -Exe)" }
if (-not (Test-Path -LiteralPath $Pdfium)) { throw "pdfium.dll not found at $Pdfium (pass -Pdfium)" }
if (-not $Out) { $Out = Join-Path $root ("bench\baseline-" + (Get-Date -Format "yyyy-MM-dd")) }
if (-not $Corpus) { $Corpus = Join-Path $root "bench\corpus-local" }
$Out = [IO.Path]::GetFullPath($Out)
$Corpus = [IO.Path]::GetFullPath($Corpus)
New-Item -ItemType Directory -Force -Path $Out, $Corpus | Out-Null

if (-not (Get-ChildItem -LiteralPath $Corpus -File -ErrorAction SilentlyContinue)) {
  Write-Host "Generating the light corpus in $Corpus (no Office: Office types are skipped)..."
  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $here "make-bench-test.ps1") -Out $Corpus -NoLarge
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

# bench.ps1 and compare-quicklook.ps1 take the exe from their own folder.
$distExe = Join-Path $here "quickloop.exe"
$distDll = Join-Path $here "pdfium.dll"
if ([IO.Path]::GetFullPath($Exe) -ne $distExe) { Copy-Item -LiteralPath $Exe -Destination $distExe -Force }
if ([IO.Path]::GetFullPath($Pdfium) -ne $distDll) { Copy-Item -LiteralPath $Pdfium -Destination $distDll -Force }

# 1. CLI bench: time to first pixel, peak working set/private bytes, idle Helper.
$files = @(Get-ChildItem -LiteralPath $Corpus -File | Sort-Object Name | ForEach-Object FullName)
Write-Host "CLI bench over $($files.Count) files, $Runs runs each..."
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $here "bench.ps1") -Files ($files -join ",") -Runs $Runs 2>&1 |
  Tee-Object -FilePath (Join-Path $Out "bench.txt")
if ($LASTEXITCODE) { Write-Warning "bench.ps1 exited with $LASTEXITCODE" }
$logs = Join-Path (Split-Path -Parent $env:LOCALAPPDATA) "LocalLow\quickloop"
foreach ($name in "quickloop-bench.csv", "quickloop-trace.log") {
  $p = Join-Path $logs $name
  if (Test-Path -LiteralPath $p) { Copy-Item -LiteralPath $p -Destination (Join-Path $Out $name) -Force }
}

# 2. Real key press in Explorer: time from Space until the preview settles (Helper + Viewer RAM).
if (-not $SkipSpace) {
  Write-Host "Space-to-preview run (one per type, $SpaceRuns measured runs + 1 warm-up)..."
  $spaceOut = Join-Path $Out "space"
  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $here "compare-quicklook.ps1") -Folder $Corpus -Runs $SpaceRuns `
    -StableMs $StableMs -Invoke Space -OnePerType -SkipQuickLook -Out $spaceOut 2>&1 |
    Tee-Object -FilePath (Join-Path $Out "space.txt")
  if ($LASTEXITCODE) { Write-Warning "compare-quicklook.ps1 exited with $LASTEXITCODE" }
}

# 3. Sizes: exe, pdfium.dll and the portable release zip.
$ver = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.+)"$').Matches[0].Groups[1].Value
$stage = Join-Path $Out "quickloop-$ver"
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item -LiteralPath $Exe, $Pdfium, (Join-Path $root "THIRD-PARTY-NOTICES.txt"), (Join-Path $root "NOTICE.md") -Destination $stage -Force
Copy-Item -LiteralPath (Join-Path $root "LICENSE") -Destination (Join-Path $stage "LICENSE.txt") -Force
$stageExe = Join-Path $stage "quickloop.exe"
$stageDll = Join-Path $stage "pdfium.dll"
$zip = Join-Path $Out "quickloop-$ver-win-x64.zip"
# bsdtar writes forward-slash entry names (the updater refuses backslashes; Compress-Archive
# on Windows PowerShell writes them).
Push-Location $Out
tar.exe -a -cf "quickloop-$ver-win-x64.zip" "quickloop-$ver"
Pop-Location
$lines = @(
  "version: $ver",
  "exe bytes: $((Get-Item -LiteralPath $stageExe).Length)",
  "pdfium.dll bytes: $((Get-Item -LiteralPath $stageDll).Length)",
  "zip bytes: $((Get-Item -LiteralPath $zip).Length)",
  "exe sha256: $((Get-FileHash -LiteralPath $stageExe -Algorithm SHA256).Hash.ToLower())",
  "zip sha256: $((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower())"
)
$lines | Set-Content -Path (Join-Path $Out "sizes.txt") -Encoding ASCII
if (-not $KeepZip) { Remove-Item -LiteralPath $stage, $zip -Recurse -Force -ErrorAction SilentlyContinue }
Write-Host ("`nBaseline written to {0}" -f $Out)
$lines | Write-Host
