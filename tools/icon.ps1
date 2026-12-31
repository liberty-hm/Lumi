# Делает из картинок PNG значок программы. Вторая, с рисунком покрупнее, идёт на размеры до 48:
# .\tools\icon.ps1 design\icon.png design\icon-small.png
param([Parameter(Mandatory)][string]$Png, [string]$Small = $Png)
Add-Type -AssemblyName System.Drawing
$big = [Drawing.Image]::FromFile((Resolve-Path $Png).Path)
$near = [Drawing.Image]::FromFile((Resolve-Path $Small).Path)
$parts = foreach ($n in 16, 20, 24, 32, 40, 48, 64, 96, 128, 256) {
    $src = if ($n -le 48) { $near } else { $big }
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
$big.Dispose(); $near.Dispose()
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
