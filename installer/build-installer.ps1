<#
.SYNOPSIS
  One-click release & installer pipeline for PowerWheel RS.
  Builds release binary (optional), compiles branded NSIS installer,
  optionally code-signs with signtool.exe, writes SHA-256 checksum,
  and emits a Winget manifest template in dist\winget\.
#>
param(
    [switch]$RunTests,
    [switch]$SkipCargoBuild,
    [string]$CertPath = $env:SIGN_CERT_PATH,
    [string]$CertPassword = $env:SIGN_CERT_PASSWORD,
    [string]$CertThumbprint = $env:SIGN_THUMBPRINT
)

$ErrorActionPreference = "Stop"
$InstDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = Split-Path -Parent $InstDir
$DistDir = Join-Path $RootDir "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

# 1. Read version directly from Cargo.toml
$cargoToml = Get-Content (Join-Path $RootDir "Cargo.toml") -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $Version = $Matches[1]
} else {
    throw "Could not parse version from Cargo.toml"
}
$BaseParts = ($Version -split '-')[0] -split '\.'
while ($BaseParts.Count -lt 4) { $BaseParts += "0" }
$NumericVersion = ($BaseParts[0..3] -join '.')
Write-Host "==> PowerWheel RS v$Version (PE/VI $NumericVersion)" -ForegroundColor Cyan

# 2. Optional test run
if ($RunTests) {
    Write-Host "==> Running cargo test --no-fail-fast" -ForegroundColor Cyan
    Push-Location $RootDir
    cargo test --no-fail-fast
    if ($LASTEXITCODE -ne 0) { Pop-Location; throw "cargo test failed" }
    Pop-Location
}

# 3. Release build
if (-not $SkipCargoBuild) {
    Write-Host "==> Building release binary" -ForegroundColor Cyan
    Stop-Process -Name "powerwheel-rs" -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300
    Push-Location $RootDir
    cargo build --release
    if ($LASTEXITCODE -ne 0) { Pop-Location; throw "cargo build --release failed" }
    Pop-Location
}

$ReleaseExe = Join-Path $RootDir "target\release\powerwheel-rs.exe"
if (-not (Test-Path $ReleaseExe)) {
    throw "Missing release binary: $ReleaseExe"
}

# Helper: optional signtool signing
function Invoke-OptionalSign([string]$TargetFile) {
    if (-not $CertPath -and -not $CertThumbprint) { return }
    $signtool = Get-Command "signtool.exe" -ErrorAction SilentlyContinue
    if (-not $signtool) {
        $signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    }
    if (-not $signtool) {
        Write-Warning "signtool.exe not found; skipping signing for $TargetFile"
        return
    }
    $stPath = if ($signtool.Source) { $signtool.Source } else { $signtool.FullName }
    $signArgs = @("sign", "/fd", "SHA256", "/tr", "http://timestamp.digicert.com", "/td", "SHA256")
    if ($CertPath) {
        $signArgs += @("/f", $CertPath)
        if ($CertPassword) { $signArgs += @("/p", $CertPassword) }
    } elseif ($CertThumbprint) {
        $signArgs += @("/sha1", $CertThumbprint)
    }
    $signArgs += $TargetFile
    Write-Host "==> Signing $(Split-Path -Leaf $TargetFile)" -ForegroundColor Cyan
    & $stPath @signArgs
    if ($LASTEXITCODE -ne 0) { throw "signtool failed for $TargetFile" }
}

Invoke-OptionalSign $ReleaseExe

# 4. Locate NSIS makensis.exe
$Makensis = @(
    (Join-Path $env:LOCALAPPDATA "tauri\NSIS-3.13\makensis.exe"),
    "C:\Program Files (x86)\NSIS\makensis.exe",
    "C:\Program Files\NSIS\makensis.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $Makensis) {
    throw "NSIS makensis.exe not found."
}

# 5. Compile installer
Write-Host "==> Compiling NSIS installer" -ForegroundColor Cyan
Push-Location $InstDir
& $Makensis /V2 "/DAPP_VERSION=$Version" "/DAPP_NUMERIC_VERSION=$NumericVersion" "powerwheel-rs.nsi"
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "makensis failed" }
Pop-Location

$SetupName = "powerwheel-rs-setup-v$Version-x64.exe"
$SetupPath = Join-Path $DistDir $SetupName
if (-not (Test-Path $SetupPath)) {
    throw "Expected installer not created: $SetupPath"
}

Invoke-OptionalSign $SetupPath

# 6. Compute SHA-256 checksum
$Hash = (Get-FileHash -Algorithm SHA256 -Path $SetupPath).Hash.ToUpperInvariant()
$ShaPath = "$SetupPath.sha256"
"$Hash  $SetupName" | Set-Content -Path $ShaPath -Encoding ASCII

# 7. Emit Winget manifest template (ready to fill PublisherUrl/InstallerUrl on release)
$WingetDir = Join-Path $DistDir "winget"
New-Item -ItemType Directory -Force -Path $WingetDir | Out-Null
$Today = (Get-Date).ToString("yyyy-MM-dd")
$Id = "PowerWheel.PowerWheelRS"

@"
PackageIdentifier: $Id
PackageVersion: $Version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
"@ | Set-Content -Path (Join-Path $WingetDir "$Id.yaml") -Encoding UTF8

@"
PackageIdentifier: $Id
PackageVersion: $Version
InstallerType: nullsoft
Scope: user
InstallModes:
  - interactive
  - silent
InstallerSwitches:
  Silent: /S
UpgradeBehavior: install
ReleaseDate: $Today
Installers:
  - Architecture: x64
    InstallerUrl: https://github.com/ReturnKartikey/PowerWheel/releases/download/v$Version/$SetupName
    InstallerSha256: $Hash
ManifestType: installer
ManifestVersion: 1.9.0
"@ | Set-Content -Path (Join-Path $WingetDir "$Id.installer.yaml") -Encoding UTF8

@"
PackageIdentifier: $Id
PackageVersion: $Version
PackageLocale: en-US
Publisher: PowerWheel RS
PackageName: PowerWheel RS
License: GPL-3.0-only
ShortDescription: 100% pure-Rust local file converter, Explorer drag wheels, and 31 media/PDF tools.
ManifestType: defaultLocale
ManifestVersion: 1.9.0
"@ | Set-Content -Path (Join-Path $WingetDir "$Id.locale.en-US.yaml") -Encoding UTF8

# 8. Emit Scoop manifest template
$ScoopDir = Join-Path $DistDir "scoop"
New-Item -ItemType Directory -Force -Path $ScoopDir | Out-Null
$ScoopManifest = [ordered]@{
    version     = $Version
    description = "100% pure-Rust local file converter, Explorer drag wheels, and 31 media/PDF tools."
    homepage    = "https://github.com/ReturnKartikey/PowerWheel"
    license     = "GPL-3.0-only"
    architecture = @{
        "64bit" = @{
            url  = "https://github.com/ReturnKartikey/PowerWheel/releases/download/v$Version/$SetupName"
            hash = $Hash.ToLowerInvariant()
        }
    }
    installer   = @{
        args = @("/S", "/D=`$dir")
    }
    uninstaller = @{
        file = "uninstall.exe"
        args = @("/S")
    }
    shortcuts   = @(
        @("powerwheel-rs.exe", "PowerWheel RS", "--batch")
    )
}
$ScoopManifest | ConvertTo-Json -Depth 6 | Set-Content -Path (Join-Path $ScoopDir "powerwheel-rs.json") -Encoding UTF8

$SizeMb = [math]::Round((Get-Item $SetupPath).Length / 1MB, 2)
Write-Host ""
Write-Host "DONE!" -ForegroundColor Green
Write-Host "  Installer : $SetupPath ($SizeMb MB)"
Write-Host "  SHA-256   : $Hash"
Write-Host "  Checksum  : $ShaPath"
Write-Host "  Winget    : $WingetDir"
Write-Host "  Scoop     : $ScoopDir"
