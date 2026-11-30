param([Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

# Draw the project's monogram at the native shell icon sizes.
$sizes = 16, 24, 32, 48, 64, 128, 256
$images = [Collections.Generic.List[byte[]]]::new()
$background = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(31, 30, 55))
$foreground = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(226, 218, 255))
$letterV = [Drawing.PointF[]]@(
    [Drawing.PointF]::new(11, 18)
    [Drawing.PointF]::new(19, 18)
    [Drawing.PointF]::new(27, 40)
    [Drawing.PointF]::new(35, 18)
    [Drawing.PointF]::new(43, 18)
    [Drawing.PointF]::new(31, 47)
    [Drawing.PointF]::new(23, 47)
)
$outline = [Drawing.Drawing2D.GraphicsPath]::new()
$outline.AddArc(2, 2, 20, 20, 180, 90)
$outline.AddArc(42, 2, 20, 20, 270, 90)
$outline.AddArc(42, 42, 20, 20, 0, 90)
$outline.AddArc(2, 42, 20, 20, 90, 90)
$outline.CloseFigure()
try {
    foreach ($size in $sizes) {
        $bitmap = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        $image = [IO.MemoryStream]::new()
        try {
            $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
            $graphics.ScaleTransform($size / 64.0, $size / 64.0)
            $graphics.FillPath($background, $outline)
            $graphics.FillPolygon($foreground, $letterV)
            $graphics.FillRectangle($foreground, 46, 18, 7, 29)
            $bitmap.Save($image, [Drawing.Imaging.ImageFormat]::Png)
            $images.Add($image.ToArray())
        } finally {
            $image.Dispose()
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    }
} finally {
    $outline.Dispose()
    $foreground.Dispose()
    $background.Dispose()
}

$stream = [IO.File]::Create([IO.Path]::GetFullPath($Output))
$icon = [IO.BinaryWriter]::new($stream)
try {
    $icon.Write([uint16]0)
    $icon.Write([uint16]1)
    $icon.Write([uint16]$images.Count)
    $offset = 6 + 16 * $images.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $dimension = [byte]($sizes[$i] % 256)
        $icon.Write($dimension)
        $icon.Write($dimension)
        $icon.Write([byte]0)
        $icon.Write([byte]0)
        $icon.Write([uint16]1)
        $icon.Write([uint16]32)
        $icon.Write([uint32]$images[$i].Length)
        $icon.Write([uint32]$offset)
        $offset += $images[$i].Length
    }
    foreach ($image in $images) { $icon.Write($image) }
} finally {
    $icon.Dispose()
}
