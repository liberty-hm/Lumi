# Делает из картинок PNG значок программы. Размеры до 48 нарисованы отдельно (tools\icon-small.py) и берутся из папки как есть:
# .\tools\icon.ps1 design\icon.png design\small
param([Parameter(Mandatory)][string]$Png, [Parameter(Mandatory)][string]$Small)
Add-Type -AssemblyName System.Drawing
$big = [Drawing.Image]::FromFile((Resolve-Path $Png).Path)
$parts = foreach ($n in 16, 20, 24, 30, 32, 36, 40, 48, 64, 96, 128, 256) {
    $ready = Join-Path $Small "$n.png"
    if ($n -le 48) { [pscustomobject]@{ N = $n; Data = [IO.File]::ReadAllBytes((Resolve-Path $ready).Path) }; continue }
    $src = $big
    $b = New-Object Drawing.Bitmap $n, $n
    $g = [Drawing.Graphics]::FromImage($b)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingQuality = 'HighQuality'
    $a = New-Object Drawing.Imaging.ImageAttributes
    $a.SetWrapMode('TileFlipXY')
    $g.DrawImage($src, (New-Object Drawing.Rectangle 0, 0, $n, $n), 0, 0, $src.Width, $src.Height, 'Pixel', $a)
    $m = New-Object IO.MemoryStream
    $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
    [pscustomobject]@{ N = $n; Data = $m.ToArray() }
    $g.Dispose(); $b.Dispose()
}
$big.Dispose()
$o = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $o
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$parts.Count)
$at = 6 + 16 * $parts.Count
foreach ($p in $parts) {
    $w.Write([byte]($p.N % 256)); $w.Write([byte]($p.N % 256)); $w.Write([uint16]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$p.Data.Length); $w.Write([uint32]$at)
    $at += $p.Data.Length
}
foreach ($p in $parts) { $w.Write($p.Data) }
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot '..\vendor\lumi.ico'), $o.ToArray())
