# Builds the Windows installer from the release build:
#   cargo build --release -p app -p cli
#   pwsh packaging/windows/build-msi.ps1 -Wix <folder with candle.exe/light.exe>
# Writes vnomen-<version>-windows-x64.msi in the current folder.
param([string]$Wix = "", [string]$Out = "")
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot/../.."
$version = ((Get-Content "$root/Cargo.toml" | Select-String '^version = "(.+)"').Matches[0].Groups[1].Value)
if (-not $Out) { $Out = "vnomen-$version-windows-x64.msi" }
$candle = if ($Wix) { Join-Path $Wix candle.exe } else { "candle.exe" }
$light = if ($Wix) { Join-Path $Wix light.exe } else { "light.exe" }
$obj = Join-Path ([IO.Path]::GetTempPath()) "vnomen.wixobj"
& $candle -nologo -arch x64 "-dVersion=$version" "-dBinDir=$root\target\release" "-dRoot=$root" -out $obj "$PSScriptRoot\vnomen.wxs"
if ($LASTEXITCODE) { throw "candle failed" }
& $light -nologo -ext WixUIExtension -spdb -out $Out $obj
if ($LASTEXITCODE) { throw "light failed" }
Write-Host "Built $Out"
