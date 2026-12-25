# Draws the SiR System Suite icon: an orange "SiR" on a dark navy disc with an orange ring.
# Every size is drawn on its own (not scaled down from 256 px), so small sizes stay sharp.
# Writes a multi-size .ico (PNG frames) and a 256 px .png.
#   powershell -File scripts/make-icon.ps1 -Out assets\suite.ico -Png assets\suite.png
param(
    [Parameter(Mandatory)] [string]$Out,
    [string]$Png,
    [string]$Preview
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$Orange = [Drawing.Color]::FromArgb(255, 0xF2, 0x6A, 0x0C)
$OrangeHi = [Drawing.Color]::FromArgb(255, 0xFF, 0x8A, 0x2A)
$NavyIn = [Drawing.Color]::FromArgb(255, 0x1B, 0x22, 0x36)
$NavyOut = [Drawing.Color]::FromArgb(255, 0x0B, 0x0E, 0x18)

function New-Frame([int]$s) {
    $bmp = New-Object Drawing.Bitmap $s, $s, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([Drawing.Color]::Transparent)

    # Disc, with a soft light-to-dark fill so it is not flat at large sizes.
    $disc = New-Object Drawing.RectangleF 0, 0, $s, $s
    $path = New-Object Drawing.Drawing2D.GraphicsPath
    $path.AddEllipse($disc)
    $fill = New-Object Drawing.Drawing2D.PathGradientBrush $path
    $fill.CenterColor = $NavyIn
    $fill.SurroundColors = @($NavyOut)
    $fill.CenterPoint = New-Object Drawing.PointF ($s * 0.5), ($s * 0.38)
    $g.FillEllipse($fill, $disc)

    # Ring: thick enough to read at 16 px, thinner relative to the disc as it grows.
    $ring = if ($s -le 24) { 1.0 } else { [Math]::Max(1.5, $s * 0.055) }
    $inset = $ring / 2
    # At 24 px and below the ring would crowd the letters, so the disc stands alone there.
    if ($s -gt 24) {
        $pen = New-Object Drawing.Pen $Orange, $ring
        $g.DrawEllipse($pen, $inset, $inset, $s - $ring, $s - $ring)
    }

    # "SiR" as a path, scaled to fill a fixed share of the disc's width.
    $family = New-Object Drawing.FontFamily 'Bahnschrift'
    $text = New-Object Drawing.Drawing2D.GraphicsPath
    # Winding fill: the font's overlapping strokes (the R's leg) must not cut holes.
    $text.FillMode = 'Winding'
    $format = [Drawing.StringFormat]::GenericTypographic
    $text.AddString('SiR', $family, [int][Drawing.FontStyle]::Bold, 100, (New-Object Drawing.PointF 0, 0), $format)
    $b = $text.GetBounds()
    $share = if ($s -le 24) { 0.84 } elseif ($s -le 48) { 0.74 } else { 0.66 }
    $scale = ($s * $share) / $b.Width
    $m = New-Object Drawing.Drawing2D.Matrix
    $m.Translate(-$b.X - $b.Width / 2, -$b.Y - $b.Height / 2, 'Append')
    $m.Scale($scale, $scale, 'Append')
    # Whole-pixel baseline and left edge, so the strokes land on the pixel grid.
    $h = $b.Height * $scale; $wd = $b.Width * $scale
    $m.Translate([Math]::Round(($s - $wd) / 2) + $wd / 2, [Math]::Round(($s - $h) / 2) + $h / 2, 'Append')
    $text.Transform($m)
    $tb = $text.GetBounds()
    $brush = New-Object Drawing.Drawing2D.LinearGradientBrush $tb, $OrangeHi, $Orange, 90.0
    $g.FillPath($brush, $text)

    $g.Dispose()
    return $bmp
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$frames = foreach ($s in $sizes) {
    $bmp = New-Frame $s
    $ms = New-Object IO.MemoryStream
    $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    if ($s -eq 256 -and $Png) { $bmp.Save($Png, [Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
    , @($s, $ms.ToArray())
}

# ICO container with PNG frames.
$fs = [IO.File]::Create($Out)
$w = New-Object IO.BinaryWriter $fs
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($f in $frames) {
    $s = $f[0]; $data = $f[1]
    $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32)
    $w.Write([UInt32]$data.Length); $w.Write([UInt32]$offset)
    $offset += $data.Length
}
foreach ($f in $frames) { $w.Write([byte[]]$f[1]) }
$w.Close()

if ($Preview) {
    # Each size at 1:1 and enlarged 4x (nearest neighbour), on dark and light strips.
    $sheet = New-Object Drawing.Bitmap 1500, 640
    $g = [Drawing.Graphics]::FromImage($sheet)
    $g.InterpolationMode = 'NearestNeighbor'
    $g.PixelOffsetMode = 'Half'
    $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(32, 32, 32))), 0, 0, 1500, 320)
    $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(240, 240, 240))), 0, 320, 1500, 320)
    $x = 10
    foreach ($s in 16, 20, 24, 32, 48) {
        $bmp = New-Frame $s
        foreach ($band in 0, 320) {
            $g.DrawImage($bmp, $x, $band + 10, $s, $s)
            $g.DrawImage($bmp, (New-Object Drawing.Rectangle $x, ($band + 70), ($s * 4), ($s * 4)))
        }
        $x += $s * 4 + 20
        $bmp.Dispose()
    }
    $big = New-Frame 256
    $g.DrawImage($big, 1220, 10, 256, 256)
    $g.DrawImage($big, 1220, 330, 256, 256)
    $g.Dispose()
    $sheet.Save($Preview, [Drawing.Imaging.ImageFormat]::Png)
}
