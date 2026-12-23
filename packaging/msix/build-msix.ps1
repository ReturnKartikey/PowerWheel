param(
  [ValidateSet("x64", "arm64")]
  [string]$Arch = "x64",
  [string]$ExeOverride = ""
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$tauriConf = Get-Content (Join-Path $repoRoot "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$appVersion = $tauriConf.version
$msixVersion = "$appVersion.0"

$targetTriple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
$defaultTargetExe = Join-Path $repoRoot "src-tauri\target\$targetTriple\release\wheel.exe"
$fallbackExe = Join-Path $repoRoot "src-tauri\target\release\wheel.exe"

$exePath = if ($ExeOverride -ne "") {
  $ExeOverride
} elseif (Test-Path $defaultTargetExe) {
  $defaultTargetExe
} elseif ($Arch -eq "x64" -and (Test-Path $fallbackExe)) {
  $fallbackExe
} else {
  throw "Release binary not found for $Arch. Expected: $defaultTargetExe"
}

$stageDir = Join-Path $repoRoot "dist-release\msix-stage-$Arch"
$assetsDir = Join-Path $stageDir "Assets"
$outMsix = Join-Path $repoRoot "dist-release\PowerWheel_${appVersion}_${Arch}.msix"

$makeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "makeappx.exe" -ErrorAction SilentlyContinue |
  Where-Object { $_.FullName -match "\\(x64|arm64)\\makeappx\.exe$" } |
  Sort-Object FullName -Descending |
  Select-Object -First 1

if (-not $makeAppx) {
  throw "makeappx.exe (Windows 10/11 SDK) not found."
}

if (Test-Path $stageDir) { Remove-Item $stageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null

# Patch Architecture & Version on the staged manifest copy (keeps template intact).
$manifestXml = Get-Content (Join-Path $PSScriptRoot "AppxManifest.xml") -Raw
$manifestXml = $manifestXml -creplace 'ProcessorArchitecture="[^"]+"', "ProcessorArchitecture=`"$Arch`""
$manifestXml = $manifestXml -creplace '(?<=\s)Version="[^"]+"', "Version=`"$msixVersion`""
Set-Content -Path (Join-Path $stageDir "AppxManifest.xml") -Value $manifestXml -Encoding UTF8

Copy-Item $exePath (Join-Path $stageDir "wheel.exe") -Force
Copy-Item (Join-Path $repoRoot "src-tauri\icons\StoreLogo.png") (Join-Path $assetsDir "StoreLogo.png") -Force
Copy-Item (Join-Path $repoRoot "src-tauri\icons\Square150x150Logo.png") (Join-Path $assetsDir "Square150x150Logo.png") -Force
Copy-Item (Join-Path $repoRoot "src-tauri\icons\Square44x44Logo.png") (Join-Path $assetsDir "Square44x44Logo.png") -Force
# High-DPI / Start Search unplated assets so Windows 11 never upscales 44x44
Copy-Item (Join-Path $repoRoot "src-tauri\icons\Square310x310Logo.png") (Join-Path $assetsDir "Square150x150Logo.scale-200.png") -Force
Copy-Item (Join-Path $repoRoot "src-tauri\icons\Square310x310Logo.png") (Join-Path $assetsDir "Square44x44Logo.targetsize-256_altform-unplated.png") -Force
Copy-Item (Join-Path $repoRoot "src-tauri\icons\Square310x310Logo.png") (Join-Path $assetsDir "Square44x44Logo.scale-200.png") -Force

if (Test-Path $outMsix) { Remove-Item $outMsix -Force }
& $makeAppx.FullName pack /d $stageDir /p $outMsix /o
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Remove-Item $stageDir -Recurse -Force
Get-Item $outMsix | Select-Object Name, Length
