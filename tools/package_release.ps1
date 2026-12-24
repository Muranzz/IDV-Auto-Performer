# Package the release assets that the in-app updater expects on a GitHub Release.
#
# Usage:
#   cargo build --release
#   powershell -ExecutionPolicy Bypass -File tools/package_release.ps1
#
# Output (in dist/):
#   IdentityVPerformanceAssistant.zip          update archive (IDV-Auto-Performer.exe at zip root)
#   IdentityVPerformanceAssistant.zip.sha256   SHA-256 of the archive (lower-case hex + file name)
#   version.txt                                current version, read from Cargo.toml
#
# Publish: create a GitHub Release whose tag is "v<version>" and upload the three files.
param(
    [string]$Exe = "",
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
if (-not $Exe) { $Exe = Join-Path $root "target\release\IDV-Auto-Performer.exe" }
if (-not $OutDir) { $OutDir = Join-Path $root "dist" }

if (-not (Test-Path -LiteralPath $Exe)) {
    throw "Release binary not found: $Exe (run 'cargo build --release' first)"
}

$zipName = "IdentityVPerformanceAssistant.zip"
$shaName = "$zipName.sha256"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$zipPath = Join-Path $OutDir $zipName
if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
Compress-Archive -LiteralPath $Exe -DestinationPath $zipPath -CompressionLevel Optimal -Force

$hash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$ascii = [System.Text.Encoding]::ASCII
[System.IO.File]::WriteAllText((Join-Path $OutDir $shaName), "$hash  $zipName`r`n", $ascii)

$cargo = Get-Content -LiteralPath (Join-Path $root "Cargo.toml") -Raw
$version = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) { throw "Could not read version from Cargo.toml" }
[System.IO.File]::WriteAllText((Join-Path $OutDir "version.txt"), $version, $ascii)

Write-Output "dist/$zipName"
Write-Output "dist/$shaName"
Write-Output "dist/version.txt (v$version)"
Write-Output "SHA-256: $hash"