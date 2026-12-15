# Flat installer artwork (no gradients or glows) from the Aletheia logo.
#   powershell -ExecutionPolicy Bypass -File studio\nsis\make-bitmaps.ps1
# Writes sidebar.bmp (328x628, shown at 164x314 on high-DPI) next to this script.
Add-Type -AssemblyName System.Drawing
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$logo = [System.Drawing.Image]::FromFile((Resolve-Path (Join-Path $here '..\icons\icon.png')))
function C([string]$hex) { [System.Drawing.Color]::FromArgb(255, [Convert]::ToInt32($hex.Substring(0,2),16), [Convert]::ToInt32($hex.Substring(2,2),16), [Convert]::ToInt32($hex.Substring(4,2),16)) }
$w = 328; $h = 628
$bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.SmoothingMode = 'AntiAlias'
$g.Clear((C '3b1522'))
$tile = 132
$g.DrawImage($logo, [single](($w - $tile) / 2), [single](170), [single]$tile, [single]$tile)
$g.FillRectangle((New-Object System.Drawing.SolidBrush (C '6e263d')), 0, 0, 4, $h)
$g.Dispose()
$bmp.Save((Join-Path $here 'sidebar.bmp'), [System.Drawing.Imaging.ImageFormat]::Bmp)
$bmp.Dispose(); $logo.Dispose()
Write-Host 'sidebar.bmp'
