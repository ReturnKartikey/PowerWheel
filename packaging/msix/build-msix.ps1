param(
  [ValidateSet("x64", "arm64")]
  [string]$Arch = "x64",
  [string]$ExeOverride = ""
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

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

$winSdkBin = "C:\Program Files (x86)\Windows Kits\10\bin"
$makeAppx = Get-ChildItem $winSdkBin -Recurse -Filter "makeappx.exe" -ErrorAction SilentlyContinue |
  Where-Object { $_.FullName -match "\\(x64|arm64)\\makeappx\.exe$" } |
  Sort-Object FullName -Descending |
  Select-Object -First 1

if (-not $makeAppx) {
  throw "makeappx.exe (Windows 10/11 SDK) not found."
}

$makePri = Get-ChildItem $winSdkBin -Recurse -Filter "makepri.exe" -ErrorAction SilentlyContinue |
  Where-Object { $_.FullName -match "\\(x64|arm64)\\makepri\.exe$" } |
  Sort-Object FullName -Descending |
  Select-Object -First 1

if (-not $makePri) {
  throw "makepri.exe (Windows 10/11 SDK) not found."
}

function Write-ResizedPng {
  param(
    [System.Drawing.Image]$Source,
    [string]$OutPath,
    [int]$Size
  )
  $bmp = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $g.Clear([System.Drawing.Color]::Transparent)
  $g.DrawImage($Source, 0, 0, $Size, $Size)
  $g.Dispose()
  $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}

if (Test-Path $stageDir) { Remove-Item $stageDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $assetsDir | Out-Null

# Patch Architecture & Version on the staged manifest copy (keeps template intact).
$manifestXml = Get-Content (Join-Path $PSScriptRoot "AppxManifest.xml") -Raw
$manifestXml = $manifestXml -creplace 'ProcessorArchitecture="[^"]+"', "ProcessorArchitecture=`"$Arch`""
$manifestXml = $manifestXml -creplace '(?<=\s)Version="[^"]+"', "Version=`"$msixVersion`""
$manifestPath = Join-Path $stageDir "AppxManifest.xml"
Set-Content -Path $manifestPath -Value $manifestXml -Encoding UTF8

Copy-Item $exePath (Join-Path $stageDir "wheel.exe") -Force

# Generate exact-resolution icon assets from master 512x512 icon.png
$masterIcon = [System.Drawing.Image]::FromFile((Join-Path $repoRoot "src-tauri\icons\icon.png"))
try {
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "StoreLogo.png") 50
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "StoreLogo.scale-200.png") 100

  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square150x150Logo.png") 150
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square150x150Logo.scale-200.png") 300

  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.png") 44
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.scale-200.png") 88
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.targetsize-48_altform-unplated.png") 48
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.targetsize-64_altform-unplated.png") 64
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.targetsize-96_altform-unplated.png") 96
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.targetsize-256_altform-unplated.png") 256
  Write-ResizedPng $masterIcon (Join-Path $assetsDir "Square44x44Logo.targetsize-256.png") 256
} finally {
  $masterIcon.Dispose()
}

# Compile resources.pri so Windows 11 Start Search resolves scale-200 and targetsize-256 assets!
$priConfig = Join-Path $stageDir "priconfig.xml"
$priOut = Join-Path $stageDir "resources.pri"
& $makePri.FullName createconfig /cf $priConfig /dq en-US /o
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& $makePri.FullName new /pr $stageDir /cf $priConfig /of $priOut /mn $manifestPath /o
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Remove-Item $priConfig -Force -ErrorAction SilentlyContinue

if (Test-Path $outMsix) { Remove-Item $outMsix -Force }
& $makeAppx.FullName pack /d $stageDir /p $outMsix /o
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Remove-Item $stageDir -Recurse -Force
Get-Item $outMsix | Select-Object Name, Length
