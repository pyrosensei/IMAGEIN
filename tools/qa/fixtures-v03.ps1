# Original, fictional engine holdouts. No file picker or real images are used.
# Generate once from Windows PowerShell 7. Later QA runs reuse these exact bytes.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$folder = Join-Path $PSScriptRoot '..\..\.lab\v03\holdouts\fixtures'
if (Test-Path -LiteralPath $folder) { throw "The holdout fixtures already exist. Reuse them." }
New-Item -ItemType Directory -Path $folder | Out-Null

function New-SampleSurface([int]$width,[int]$height) {
    $img = [Drawing.Bitmap]::new($width,$height,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $ctx = [Drawing.Graphics]::FromImage($img)
    $ctx.SmoothingMode = 'AntiAlias'
    $ctx.TextRenderingHint = 'AntiAliasGridFit'
    return $img,$ctx
}
function Write-Print($ctx,[string]$text,[int]$x,[int]$y,[int]$px,[string]$hex) {
    $font=[Drawing.Font]::new('Consolas',$px,[Drawing.GraphicsUnit]::Pixel)
    $brush=[Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($hex))
    $ctx.DrawString($text,$font,$brush,$x,$y)
    $brush.Dispose()
    $font.Dispose()
}
function Add-SampleGrain($img,[int]$range) {
    $rng=[Random]::new(88137)
    $region=[Drawing.Rectangle]::new(0,0,$img.Width,$img.Height)
    $locked=$img.LockBits($region,'ReadWrite','Format32bppArgb')
    try {
        $rgb=[byte[]]::new($locked.Stride*$img.Height)
        [Runtime.InteropServices.Marshal]::Copy($locked.Scan0,$rgb,0,$rgb.Length)
        for ($i=0;$i -lt $rgb.Length;$i+=4) {
            $delta=$rng.Next(-$range,$range+1)
            # All colors are inset from 0/255 by at least the grain range.
            $rgb[$i]+=$delta
            $rgb[$i+1]+=$delta
            $rgb[$i+2]+=$delta
        }
        [Runtime.InteropServices.Marshal]::Copy($rgb,0,$locked.Scan0,$rgb.Length)
    } finally { $img.UnlockBits($locked) }
}
function Save-SamplePng($img,[string]$name) {
    $img.Save((Join-Path $folder $name),[Drawing.Imaging.ImageFormat]::Png)
    $img.Dispose()
}

# At the source grid the smallest colored strokes are around a pixel wide.
$img,$ctx=New-SampleSurface 1433 895
$ctx.Clear([Drawing.Color]::FromArgb(251,250,245))
$colors=@('#093bb8','#c32f48','#05675d','#4a2670')
Write-Print $ctx 'HARBOR SURVEY     /     SAMPLE LOCATIONS     /     FICTIONAL READINGS' 32 24 21 '#112539'
for ($col=0;$col -lt 4;$col++) {
    $x=32+350*$col
    Write-Print $ctx ("SECTOR " + [char](65+$col) + "    TIDE      TEMP     pH") $x 74 14 '#112539'
    for ($row=0;$row -lt 40;$row++) {
        $code=($row*31+$col*73+149)%1000
        $phrase='T{0:D3}  {1:D2}.{2:D2} m   {3:D2}.{4} C    {5}.{6}   0O1Il' -f $code,($code%14),($code%100),(15+$code%13),($code%10),(6+$code%3),(($code*7)%10)
        Write-Print $ctx $phrase $x (103+19*$row) (10+($row%4)) $colors[($col+$row)%4]
    }
}
$ctx.Dispose()
Save-SamplePng $img 'tiny-type.png'

# Smooth neighboring colors plus ±2 levels of uniform luma dither.
$img,$ctx=New-SampleSurface 1457 967
$area=[Drawing.Rectangle]::new(0,0,$img.Width,$img.Height)
$blend=[Drawing.Drawing2D.LinearGradientBrush]::new($area,[Drawing.Color]::FromArgb(83,178,188),[Drawing.Color]::FromArgb(233,189,159),[single]31)
$ctx.FillRectangle($blend,$area)
$blend.Dispose()
$ctx.Dispose()
Add-SampleGrain $img 2
Save-SamplePng $img 'gradient.png'

# Semitransparent edges cross an opaque marker on a clear canvas.
$img,$ctx=New-SampleSurface 1217 733
$ctx.Clear([Drawing.Color]::FromArgb(0,0,0,0))
for ($i=0;$i -lt 24;$i++){
    $pen=[Drawing.Pen]::new([Drawing.Color]::FromArgb((52+$i*8),27,(70+$i*5),156),[single](0.85+($i%5)*0.5))
    $ctx.DrawBezier($pen,65,(240+9*$i),284,(-185+13*$i),773,(865-8*$i),1141,(255+8*$i))
    $pen.Dispose()
}
$spot=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255,199,66,83))
$ctx.FillEllipse($spot,304,315,102,102)
$spot.Dispose()
Write-Print $ctx 'SAMPLE   054' 471 566 18 '#102060'
$ctx.Dispose()
Save-SamplePng $img 'edges.png'

# Store this upright chart rotated left, then add orientation 6 in a minimal
# little-endian EXIF block. The top marker should be amber and the foot blue.
$img,$ctx=New-SampleSurface 971 1603
$ctx.Clear([Drawing.Color]::FromArgb(36,90,162))
$brush=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(217,154,52))
$ctx.FillRectangle($brush,0,0,971,470)
$brush.Dispose()
$rng=[Random]::new(3483)
for ($i=0;$i -lt 3400;$i++) {
    $c=[Drawing.Color]::FromArgb($rng.Next(75,215),$rng.Next(32,223),$rng.Next(32,223),$rng.Next(32,223))
    $pen=[Drawing.Pen]::new($c,[single]($rng.Next(6,37)/10))
    $d=$rng.Next(13,87)
    $ctx.DrawArc($pen,$rng.Next(20,895),$rng.Next(210,1335),$d,($d*2),$rng.Next(0,360),220)
    $pen.Dispose()
}
$ctx.Dispose()
Add-SampleGrain $img 10
$img.RotateFlip([Drawing.RotateFlipType]::Rotate270FlipNone)
$jpeg=[Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$options=[Drawing.Imaging.EncoderParameters]::new(1)
$options.Param[0]=[Drawing.Imaging.EncoderParameter]::new([Drawing.Imaging.Encoder]::Quality,[long]82)
$stream=[IO.MemoryStream]::new()
$img.Save($stream,$jpeg,$options)
$img.Dispose()
$options.Dispose()
$bytes=$stream.ToArray()
$stream.Dispose()
$exif=[Convert]::FromHexString('FFD8FFE1002245786966000049492A0008000000010012010300010000000600000000000000')
$dest=[IO.File]::Open((Join-Path $folder 'turned.jpg'),[IO.FileMode]::CreateNew)
try {
    $dest.Write($exif)
    $dest.Write($bytes,2,$bytes.Length-2)
} finally { $dest.Dispose() }
Get-ChildItem -LiteralPath $folder -File | Select-Object Name,Length
