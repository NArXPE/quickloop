# make-msi.ps1: builds the unsigned per-user Quickloop MSI with WiX 3.14.1 (candle/light,
# no .NET SDK needed). On first use it downloads the pinned WiX binaries into target\wix314
# and checks their SHA-256, or uses -WixDir / $env:QUICKLOOP_WIX when already present.
#
#   .\dist\make-msi.ps1 -Exe .\target\release\quickloop.exe -Pdfium .\dist\pdfium.dll
#   .\dist\make-msi.ps1 -Exe ... -Pdfium ... -Out .\dist\quickloop-0.3.1-win-x64.msi
param(
  [string]$Exe = "",
  [string]$Pdfium = "",
  [string]$Version = "",
  [string]$Out = "",
  [string]$WixDir = ""
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
if (-not $Exe) { $Exe = Join-Path $root "target\release\quickloop.exe" }
if (-not $Pdfium) { $Pdfium = Join-Path $here "pdfium.dll" }
if (-not $Version) { $Version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "(.+)"$').Matches[0].Groups[1].Value }
if (-not $Out) { $Out = Join-Path $here "quickloop-$Version-win-x64.msi" }
$Exe = [IO.Path]::GetFullPath($Exe)
$Pdfium = [IO.Path]::GetFullPath($Pdfium)
$Out = [IO.Path]::GetFullPath($Out)
foreach ($f in $Exe, $Pdfium) { if (-not (Test-Path -LiteralPath $f)) { throw "not found: $f" } }

$wixUrl = "https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip"
$wixSha = "6ac824e1642d6f7277d0ed7ea09411a508f6116ba6fae0aa5f2c7daa2ff43d31"
if (-not $WixDir) { $WixDir = $env:QUICKLOOP_WIX }
if (-not $WixDir) { $WixDir = Join-Path $root "target\wix314" }
if (-not (Test-Path -LiteralPath (Join-Path $WixDir "candle.exe"))) {
  New-Item -ItemType Directory -Force -Path $WixDir | Out-Null
  $zip = Join-Path $WixDir "wix314-binaries.zip"
  Write-Host "Downloading WiX 3.14.1..."
  curl.exe -fsSL -o $zip $wixUrl
  if ($LASTEXITCODE) { throw "WiX download failed ($LASTEXITCODE)" }
  $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
  if ($got -ne $wixSha) { throw "WiX zip SHA-256 mismatch: $got" }
  Expand-Archive -LiteralPath $zip -DestinationPath $WixDir -Force
  Remove-Item -LiteralPath $zip -Force
}
$candle = Join-Path $WixDir "candle.exe"
$light = Join-Path $WixDir "light.exe"
$work = Join-Path $root "target\msi-work"
New-Item -ItemType Directory -Force -Path $work | Out-Null
$wixobj = Join-Path $work "quickloop.wixobj"
$wxs = Join-Path $root "packaging\wix\quickloop.wxs"
$license = Join-Path $root "LICENSE"
$notices = Join-Path $root "THIRD-PARTY-NOTICES.txt"
$notice = Join-Path $root "NOTICE.md"
$null = New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Out)
& $candle -nologo -arch x64 "-dVersion=$Version" "-dExe=$Exe" "-dPdfium=$Pdfium" "-dLicense=$license" "-dNotices=$notices" "-dNotice=$notice" -out $wixobj $wxs
if ($LASTEXITCODE) { throw "candle failed ($LASTEXITCODE)" }
& $light -nologo -sval -out $Out $wixobj
if ($LASTEXITCODE) { throw "light failed ($LASTEXITCODE)" }
$pdb = [IO.Path]::ChangeExtension($Out, ".wixpdb")
if (Test-Path -LiteralPath $pdb) { Remove-Item -LiteralPath $pdb -Force }
Write-Host "MSI: $Out ($((Get-Item -LiteralPath $Out).Length) bytes)"
