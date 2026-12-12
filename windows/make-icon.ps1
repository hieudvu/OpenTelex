# Make windows\OpenTelex.ico from the macOS app icon (assets\app-icon\build\OpenTelexLegacy.icns).
# The .ico is committed; run this again only when the app icon changes.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Set-Location $PSScriptRoot

# .icns: "icns", length, then (type, length, data) entries; the big ones are PNGs
$bytes = [IO.File]::ReadAllBytes((Resolve-Path '..\assets\app-icon\build\OpenTelexLegacy.icns'))
$png = $null
for ($at = 8; $at -lt $bytes.Length; ) {
    $length = [int]$bytes[$at + 4] -shl 24 -bor [int]$bytes[$at + 5] -shl 16 -bor [int]$bytes[$at + 6] -shl 8 -bor [int]$bytes[$at + 7]
    $data = $bytes[($at + 8)..($at + $length - 1)]
    if ($data[1] -eq 0x50 -and $data[2] -eq 0x4E -and $data[3] -eq 0x47 -and ($null -eq $png -or $data.Length -gt $png.Length)) { $png = $data }
    $at += $length
}
$source = [Drawing.Bitmap]::new([IO.MemoryStream]::new([byte[]]$png))

# macOS leaves a transparent margin around the squircle; Windows icons fill the square
$left = $source.Width; $top = $source.Height; $right = 0; $bottom = 0
for ($y = 0; $y -lt $source.Height; $y += 2) {
    for ($x = 0; $x -lt $source.Width; $x += 2) {
        if ($source.GetPixel($x, $y).A -gt 8) {
            if ($x -lt $left) { $left = $x }; if ($x -gt $right) { $right = $x }
            if ($y -lt $top) { $top = $y }; if ($y -gt $bottom) { $bottom = $y }
        }
    }
}
$side = [Math]::Max($right - $left, $bottom - $top) + 2
$body = [Drawing.Rectangle]::new(($left + $right - $side) / 2, ($top + $bottom - $side) / 2, $side, $side)

$sizes = 16, 20, 24, 32, 40, 48, 64, 96, 128, 256
$images = foreach ($size in $sizes) {
    $bitmap = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $graphics.InterpolationMode = 'HighQualityBicubic'
    $graphics.PixelOffsetMode = 'HighQuality'
    $graphics.SmoothingMode = 'HighQuality'
    $graphics.CompositingQuality = 'HighQuality'
    $graphics.DrawImage($source, [Drawing.Rectangle]::new(0, 0, $size, $size), $body, 'Pixel')
    $graphics.Dispose()
    $stream = [IO.MemoryStream]::new()
    if ($size -ge 256) {
        # only the big one is a PNG: some readers (GDI+, old shell code) take small PNGs for garbage
        $bitmap.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    } else {
        # a DIB: header with double height, BGRA rows bottom-up, then an all-clear AND mask
        $dib = [IO.BinaryWriter]::new($stream)
        $dib.Write([uint32]40); $dib.Write([int32]$size); $dib.Write([int32]($size * 2))
        $dib.Write([uint16]1); $dib.Write([uint16]32); $dib.Write([uint32]0)
        $dib.Write([uint32]($size * $size * 4)); $dib.Write([int32]0); $dib.Write([int32]0)
        $dib.Write([uint32]0); $dib.Write([uint32]0)
        $lock = $bitmap.LockBits([Drawing.Rectangle]::new(0, 0, $size, $size), 'ReadOnly', $bitmap.PixelFormat)
        $row = [byte[]]::new($size * 4)
        for ($y = $size - 1; $y -ge 0; $y--) {
            [Runtime.InteropServices.Marshal]::Copy([IntPtr]::Add($lock.Scan0, $y * $lock.Stride), $row, 0, $row.Length)
            $dib.Write($row)
        }
        $bitmap.UnlockBits($lock)
        $dib.Write([byte[]]::new([Math]::Ceiling($size / 32) * 4 * $size))
        $dib.Flush()
    }
    $bitmap.Dispose()
    , $stream.ToArray()
}

# .ico: header, one 16-byte entry per size, then the PNGs
$out = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($out)
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $edge = [byte]($sizes[$i] % 256)
    $writer.Write($edge); $writer.Write($edge); $writer.Write([byte]0); $writer.Write([byte]0)
    $writer.Write([uint16]1); $writer.Write([uint16]32)
    $writer.Write([uint32]$images[$i].Length); $writer.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($image in $images) { $writer.Write($image) }
$writer.Flush()
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'OpenTelex.ico'), $out.ToArray())
"Wrote OpenTelex.ico ($($sizes -join ', ') px, body $body of $($source.Width)px)"
