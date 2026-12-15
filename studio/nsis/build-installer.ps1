# Builds the Aletheia installer with the custom theme, all on D:.
#   powershell -ExecutionPolicy Bypass -File studio\nsis\build-installer.ps1 [-SkipCargo]
# Tauri renders the NSIS script; this adds the theme hooks to each page, then compiles it.
param([switch]$SkipCargo, [string]$Target = 'D:\AletheiaBuild\release-target', [string]$Out = 'D:\AletheiaBuild\installer-out')
$ErrorActionPreference = 'Stop'
$studio = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$tauri  = Join-Path $studio '..\..\installer-tools\node_modules\.bin\tauri.cmd'
$makensis = Join-Path $env:LOCALAPPDATA 'tauri\NSIS-3.13\makensis.exe'
$env:CARGO_TARGET_DIR = $Target
$env:TEMP = 'D:\AletheiaBuild\tmp'; $env:TMP = $env:TEMP
New-Item -ItemType Directory -Force $env:TEMP, $Out | Out-Null
$version = (Get-Content (Join-Path $studio 'tauri.conf.json') -Raw | ConvertFrom-Json).version
Set-Location $studio

if (-not $SkipCargo) {
  $u = $env:USERPROFILE
  $env:RUSTFLAGS = "--remap-path-prefix=$u=~ --remap-path-prefix=$u\.cargo\registry\src=cargo"
  & npm --prefix ui run build; if ($LASTEXITCODE) { throw 'ui build failed' }
  & cargo build --release --locked; if ($LASTEXITCODE) { throw 'cargo build failed' }
}
& $tauri bundle --bundles nsis --config tauri.nsis.conf.json --config tauri.ffmpeg.conf.json --config tauri.runtime.conf.json --no-sign --no-binary-patching --ci
if ($LASTEXITCODE) { throw 'tauri bundle failed' }

# Attach the theme to each page of the rendered script.
$dir = Join-Path $Target 'release\nsis\x64'
$nsi = Join-Path $dir 'installer.nsi'
$text = [IO.File]::ReadAllText($nsi, [Text.Encoding]::UTF8)
function Patch([string]$anchor, [string]$prefix) {
  if (-not $script:text.Contains($anchor)) { throw "Installer script changed: anchor not found: $anchor" }
  $script:text = $script:text.Replace($anchor, "$prefix`r`n$anchor")
}
$show = '!define MUI_PAGE_CUSTOMFUNCTION_SHOW ThemeShow'
Patch '!insertmacro MUI_PAGE_WELCOME' ("!define MUI_WELCOMEPAGE_TITLE `"Welcome to Aletheia ${version}`"`r`n!define MUI_WELCOMEPAGE_TEXT `"This installs Aletheia for your account. No administrator rights are needed.`$\r`$\n`$\r`$\nC" + [char]0xE9 + "line's AI model downloads later, inside the app, only if you want it.`$\r`$\n`$\r`$\nUpgrading keeps your projects, settings and downloaded models.`"`r`n$show")
Patch '!insertmacro MUI_PAGE_LICENSE "${LICENSE}"' $show
Patch '!insertmacro MUI_PAGE_DIRECTORY' $show
Patch '!insertmacro MUI_PAGE_INSTFILES' '!define MUI_PAGE_CUSTOMFUNCTION_SHOW ThemeShowInst'
Patch '!insertmacro MUI_PAGE_FINISH' $show
[IO.File]::WriteAllText($nsi, $text, (New-Object Text.UTF8Encoding $true))

Push-Location $dir
& $makensis /INPUTCHARSET UTF8 /OUTPUTCHARSET UTF8 installer.nsi
$code = $LASTEXITCODE
Pop-Location
if ($code) { throw "makensis failed ($code)" }
$built = Join-Path $dir "nsis-output.exe"
$final = Join-Path $Out "Aletheia-$version-Setup.exe"
Copy-Item $built $final -Force
"{0}`nSHA-256 {1}`n{2:N1} MiB" -f $final, (Get-FileHash $final -Algorithm SHA256).Hash, ((Get-Item $final).Length / 1MB)
