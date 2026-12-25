[CmdletBinding()]
param(
    [string]$OutPng = ""
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

if ([string]::IsNullOrWhiteSpace($OutPng)) {
    $OutPng = Join-Path $PSScriptRoot "..\assets\icon-source.png"
}

$outDir = Split-Path -Parent $OutPng
if (-not [string]::IsNullOrWhiteSpace($outDir) -and -not (Test-Path -LiteralPath $outDir)) {
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
}

function New-RoundedRectPath {
    param(
        [float]$X,
        [float]$Y,
        [float]$Width,
        [float]$Height,
        [float]$Radius
    )
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $Radius * 2.0
    $path.AddArc($X, $Y, $d, $d, 180, 90)
    $path.AddArc($X + $Width - $d, $Y, $d, $d, 270, 90)
    $path.AddArc($X + $Width - $d, $Y + $Height - $d, $d, $d, 0, 90)
    $path.AddArc($X, $Y + $Height - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

function New-FolderPath {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $r = 36.0
    $d = $r * 2.0

    # Top-left corner of folder tab (204, 264)
    $path.AddArc(204.0, 264.0, $d, $d, 180, 90)
    # Top edge of tab to chamfer start
    $path.AddLine(240.0, 264.0, 412.0, 264.0)
    # Crisp geometric chamfer down to main folder top edge (y = 324)
    $path.AddLine(412.0, 264.0, 472.0, 324.0)
    # Top-right edge to top-right corner
    $path.AddLine(472.0, 324.0, 784.0, 324.0)
    $path.AddArc(820.0 - $d, 324.0, $d, $d, 270, 90)
    # Right edge to bottom-right corner
    $path.AddArc(820.0 - $d, 760.0 - $d, $d, $d, 0, 90)
    # Bottom edge to bottom-left corner
    $path.AddArc(204.0, 760.0 - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

$size = 1024
$bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)

try {
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    # Rounded squircle (~22% corner radius)
    $pad = 24.0
    $sqSize = [float]($size - 2 * $pad)
    $sqRadius = [float][Math]::Round($sqSize * 0.22)

    $outerPath = New-RoundedRectPath -X $pad -Y $pad -Width $sqSize -Height $sqSize -Radius $sqRadius
    $bgBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        [System.Drawing.PointF]::new($pad, $pad),
        [System.Drawing.PointF]::new($pad + $sqSize, $pad + $sqSize),
        [System.Drawing.Color]::FromArgb(255, 0x14, 0x17, 0x1C),
        [System.Drawing.Color]::FromArgb(255, 0x1C, 0x21, 0x28)
    )
    $g.FillPath($bgBrush, $outerPath)
    $bgBrush.Dispose()

    # Neutral metallic inner rim (#4B5563 -> #2B313A)
    $rimInset = 10.0
    $rimPath = New-RoundedRectPath `
        -X ($pad + $rimInset) `
        -Y ($pad + $rimInset) `
        -Width ($sqSize - 2 * $rimInset) `
        -Height ($sqSize - 2 * $rimInset) `
        -Radius ($sqRadius - $rimInset)
    $rimBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        [System.Drawing.PointF]::new($pad, $pad),
        [System.Drawing.PointF]::new($pad + $sqSize, $pad + $sqSize),
        [System.Drawing.Color]::FromArgb(255, 0x4B, 0x55, 0x63),
        [System.Drawing.Color]::FromArgb(255, 0x2B, 0x31, 0x3A)
    )
    $rimPen = New-Object System.Drawing.Pen($rimBrush, 12.0)
    $g.DrawPath($rimPen, $rimPath)
    $rimPen.Dispose()
    $rimBrush.Dispose()
    $rimPath.Dispose()
    $outerPath.Dispose()

    # Bold geometric folder silhouette in Emerald Teal (#34D399 / #10B981)
    $folderPath = New-FolderPath
    $folderBrush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        [System.Drawing.PointF]::new(204.0, 264.0),
        [System.Drawing.PointF]::new(820.0, 760.0),
        [System.Drawing.Color]::FromArgb(255, 0x34, 0xD3, 0x99),
        [System.Drawing.Color]::FromArgb(255, 0x10, 0xB9, 0x81)
    )
    $g.FillPath($folderBrush, $folderPath)
    $folderBrush.Dispose()
    $folderPath.Dispose()

    $resolvedOut = [System.IO.Path]::GetFullPath($OutPng)
    $bmp.Save($resolvedOut, [System.Drawing.Imaging.ImageFormat]::Png)
    Write-Output "Generated $resolvedOut (${size}x${size})"
} finally {
    $g.Dispose()
    $bmp.Dispose()
}
