# Original fictional fine-print and transparency fixtures. Run from the project root.
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force .lab | Out-Null
if ((Test-Path '.lab\Field School.png') -or (Test-Path '.lab\Signature.png')) {
    throw "Fixture files already exist. Use a fresh checkout to regenerate them."
}
function New-Brush($c) { [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($c)) }
function Write-Label($s,$x,$y,$px,$color,$family="Segoe UI") {
    $font=[Drawing.Font]::new($family,$px,[Drawing.GraphicsUnit]::Pixel)
    $b=New-Brush $color
    $g.DrawString($s,$font,$b,$x,$y)
    $font.Dispose()
    $b.Dispose()
}
$bmp=[Drawing.Bitmap]::new(1024,656)
$g=[Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode="AntiAlias"
$g.TextRenderingHint="AntiAliasGridFit"
$g.Clear([Drawing.Color]::FromArgb(248,246,234))
$ink="#143c39"
$g.FillRectangle((New-Brush "#C4E8E7"),0,0,440,656)
$g.FillEllipse((New-Brush "#FF6537"),92,105,212,212)
$g.SetClip([Drawing.Rectangle]::new(0,0,440,656))
$g.FillPolygon((New-Brush "#649997"),[Drawing.Point[]]@("0,330","110,248","178,309","352,145","440,240","440,656","0,656"))
$g.FillPolygon((New-Brush "#18615C"),[Drawing.Point[]]@("0,495","150,340","239,405","440,245","440,656","0,656"))
$g.FillPolygon((New-Brush $ink),[Drawing.Point[]]@("0,373","440,558","440,656","0,656"))
$g.ResetClip()
Write-Label "RIVER    /    FIELD NOTES" 35 35 15 $ink "Segoe UI Semibold"
Write-Label "07" 20 449 140 "#F8F6EA" "Georgia"
Write-Label "FIELD SCHOOL    /    STUDENT PASS" 493 55 17 $ink "Segoe UI Semibold"
Write-Label "Mira Sen" 482 116 77 $ink "Georgia"
Write-Label "River ecology    •    Winter term" 490 230 26 $ink
$g.FillRectangle((New-Brush $ink),498,302,464,2)
Write-Label "LAB  07    /    NORTH CAMPUS" 494 334 18 $ink "Segoe UI Semibold"
Write-Label "Report at 08:30 on Monday, 14 December." 494 380 16 $ink
Write-Label "Bring your notebook and a pencil. Gate B-18." 494 405 16 $ink
Write-Label "Reference    RS-2048-7K   /   Section 03" 494 432 14 $ink "Consolas"
$rng=[Random]::new(23)
for($i=498;$i -lt 950;$i+=$rng.Next(2,6)){
    $w=$rng.Next(1,6)
    $g.FillRectangle((New-Brush $ink),$i,510,$w,54)
    $i+=$w
}
Write-Label "Sample only    /    Fictional data" 494 587 15 $ink
# A deterministic paper grain in the illustration for a realistic PNG budget.
$g.Dispose()
$bounds=[Drawing.Rectangle]::new(0,0,440,656)
$data=$bmp.LockBits($bounds,[Drawing.Imaging.ImageLockMode]::ReadWrite,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
$pixels=[byte[]]::new($data.Stride*656)
[Runtime.InteropServices.Marshal]::Copy($data.Scan0,$pixels,0,$pixels.Length)
for($row=0;$row -lt 656;$row++){
    for($i=$row*$data.Stride;$i -lt $row*$data.Stride+1760;$i+=4){
        $grain=$rng.Next(-9,10)
        for($ch=0;$ch -lt 3;$ch++){
            $pixels[$i+$ch]=[math]::Clamp([int]$pixels[$i+$ch]+$grain,0,255)
        }
    }
}
[Runtime.InteropServices.Marshal]::Copy($pixels,0,$data.Scan0,$pixels.Length)
$bmp.UnlockBits($data)
$bmp.Save("$PWD\.lab\Field School.png")
$bmp.Dispose()
$bmp=[Drawing.Bitmap]::new(660,200)
$g=[Drawing.Graphics]::FromImage($bmp)
$g.TextRenderingHint="AntiAliasGridFit"
Write-Label "Mira Sen" 50 20 100 "#193179" "Segoe Script"
$bmp.Save("$PWD\.lab\Signature.png")
$g.Dispose()
$bmp.Dispose()
