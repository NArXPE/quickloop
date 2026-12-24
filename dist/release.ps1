# release.ps1: packages Quickloop for a GitHub release: quickloop-<ver>-win-x64.zip (portable,
# also what the app's updater installs), quickloop-<ver>-win-x64.msi (unsigned per-user WiX
# installer) and SHA256SUMS.txt for both. A dry run writes everything into -Out without
# touching GitHub.
#
#   cargo build --release --locked
#   .\dist\release.ps1 -Out .\dist\release
param(
  [string]$Version = "",
  [string]$Exe = "",
  [string]$Pdfium = "",
  [string]$Out = "",
  [switch]$SkipMsi
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
if (-not $Version) { $Version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.+)"$').Matches[0].Groups[1].Value }
if (-not $Exe) { $Exe = Join-Path $root "target\release\quickloop.exe" }
if (-not $Pdfium) { $Pdfium = Join-Path $here "pdfium.dll" }
if (-not $Out) { $Out = Join-Path $here "release" }
$Exe = [IO.Path]::GetFullPath($Exe)
$Pdfium = [IO.Path]::GetFullPath($Pdfium)
$Out = [IO.Path]::GetFullPath($Out)
foreach ($f in $Exe, $Pdfium) { if (-not (Test-Path -LiteralPath $f)) { throw "not found: $f (build the release exe and put pdfium.dll in dist)" } }
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$name = "quickloop-$Version"
$stage = Join-Path $Out $name
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item -LiteralPath $Exe -Destination (Join-Path $stage "quickloop.exe") -Force
Copy-Item -LiteralPath $Pdfium -Destination (Join-Path $stage "pdfium.dll") -Force
Copy-Item -LiteralPath (Join-Path $root "LICENSE") -Destination (Join-Path $stage "LICENSE.txt") -Force
Copy-Item -LiteralPath (Join-Path $root "THIRD-PARTY-NOTICES.txt"), (Join-Path $root "NOTICE.md") -Destination $stage -Force
$zip = Join-Path $Out "$name-win-x64.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Push-Location $Out
tar.exe -a -cf "$name-win-x64.zip" $name
Pop-Location
if (-not (Test-Path -LiteralPath $zip)) { throw "zip was not created" }
Remove-Item -LiteralPath $stage -Recurse -Force
$files = @("$name-win-x64.zip")
if (-not $SkipMsi) {
  $msi = Join-Path $Out "$name-win-x64.msi"
  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $here "make-msi.ps1") -Exe $Exe -Pdfium $Pdfium -Version $Version -Out $msi
  if ($LASTEXITCODE) { throw "make-msi failed ($LASTEXITCODE)" }
  $files += "$name-win-x64.msi"
}
$sums = Join-Path $Out "SHA256SUMS.txt"
$lines = foreach ($f in $files) { "$((Get-FileHash -LiteralPath (Join-Path $Out $f) -Algorithm SHA256).Hash.ToLower())  $f" }
$lines | Set-Content -Path $sums -Encoding ASCII
Write-Host "Release files in $Out"
Get-ChildItem -LiteralPath $Out -File | Where-Object { $_.Name -like "$name*" -or $_.Name -eq "SHA256SUMS.txt" } |
  Select-Object Name, Length | Format-Table -AutoSize
Get-Content $sums
