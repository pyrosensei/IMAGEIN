# Generate the fictional independent registration fixture ONCE, on Windows.
# The comparison reuses its pinned bytes, even when a local font changes.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$folder = Join-Path $PSScriptRoot '..\..\.lab\v03\text-holdout'
$path = Join-Path $folder 'slip.png'
if (Test-Path -LiteralPath $path) { throw 'Use the existing frozen fixture.' }
if (-not (Test-Path -LiteralPath $folder)) {
    New-Item -Path $folder -ItemType Directory | Out-Null
}
$page = [Drawing.Bitmap]::new(1200, 1450, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
$canvas = [Drawing.Graphics]::FromImage($page)
$canvas.TextRenderingHint = 'AntiAlias'
$canvas.SmoothingMode = 'None'
$ink = '#18293E'
$muted = '#435970'
$teal = '#006858'
$blue = '#1549AC'
$wine = '#AE2852'
$rule = '#C6D2DA'
$fontCache = @{}
$paintCache = @{}
function Get-SlipPaint([string]$hex) {
    if (-not $paintCache.ContainsKey($hex)) {
        $paintCache[$hex] = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($hex))
    }
    return $paintCache[$hex]
}
function Write-SlipText([string]$value, [int]$x, [int]$y, [int]$px, [string]$color,
                        [string]$family = 'Segoe UI', [string]$style = 'Regular') {
    $key = "$family-$px-$style"
    if (-not $fontCache.ContainsKey($key)) {
        $fontCache[$key] = [Drawing.Font]::new($family, $px, [Drawing.FontStyle]$style, 'Pixel')
    }
    $canvas.DrawString($value, $fontCache[$key], (Get-SlipPaint $color), $x, $y,
                       [Drawing.StringFormat]::GenericTypographic)
}
function Add-SlipBar([int]$y, [int]$h, [string]$hex) {
    $canvas.FillRectangle((Get-SlipPaint $hex), 48, $y, 1104, $h)
}
try {
    $canvas.Clear([Drawing.Color]::White)
    Add-SlipBar 40 4 $teal
    Write-SlipText 'RIDGEWAY   /   OPEN LABS WEEKEND' 48 62 14 $teal 'Segoe UI' Bold
    Write-SlipText 'Group registration slip' 48 90 33 $ink 'Segoe UI' Bold
    Write-SlipText 'FICTIONAL RECORD    /    FOR TESTING ONLY' 830 64 14 $wine 'Segoe UI' Bold
    Write-SlipText 'Batch   RDG-09-6I01lO    |    Page 1 of 1' 830 98 13 $ink Consolas
    Add-SlipBar 151 1 $rule
    $head = @('VISITING GROUP', 'CAMPUS', 'ARRIVAL WINDOW', 'CONFIRMATION')
    $info = @('Kestrel Field Club', 'North quay / Studio 04', '18 Jul 2027, 08:15 - 08:45', '36 places reserved')
    $note = @('Group reference  KC-021-7Ol', 'Enter at the covered walkway', 'Local time, check-in closes at 09:00', 'Issued 12 Jun 2027 at 11:05')
    for ($col = 0; $col -lt 4; $col++) {
        $x = 48 + $col * 282
        Write-SlipText $head[$col] $x 176 12 $muted 'Segoe UI' Bold
        Write-SlipText $info[$col] $x 198 17 $ink 'Segoe UI' Bold
        Write-SlipText $note[$col] $x 226 13 $muted
    }
    Write-SlipText 'Confirmed sessions' 48 280 20 $ink 'Segoe UI' Bold
    Write-SlipText 'Each row admits one visitor. Match the badge code with the registration desk list.' 48 317 14 $muted
    Add-SlipBar 355 32 '#EFF4F8'
    $columns = @(59, 111, 290, 520, 703, 879, 1010)
    $titles = @('NO.', 'VISITOR ALIAS', 'WORKSHOP', 'TIME   /   ROOM', 'BADGE CODE', 'FEE (INR)', 'STATUS')
    for ($col = 0; $col -lt $columns.Count; $col++) {
        Write-SlipText $titles[$col] $columns[$col] 362 12 $muted 'Segoe UI' Bold
    }
    $aliases = @('Moonstone', 'Copper', 'Cedar', 'Egret', 'Puffin', 'Silverleaf', 'Alpine', 'Clover', 'Osprey')
    $courses = @('Light and pinhole optics', 'Natural dye chemistry', 'Contour maps in practice',
                 'Weather station basics', 'Anatomy of a leaf', 'Shells under magnification',
                 'River sampling kit', 'Field notes in ink', 'Optical illusion studio')
    $venues = @('09:00   /   Lab 11', '10:15   /   Hall 02', '11:30   /   Studio 04', '13:00   /   Lab 01')
    $tokens = @('I0l1O', 'O1Il0', '0Ol1I', '1IO0l', 'lO10I')
    $status = @('Paid in full', 'Fee waiver', 'Paid in full', 'Group invoice')
    $tone = @($teal, $wine, $teal, $blue)
    $total = 0
    for ($i = 0; $i -lt 36; $i++) {
        $y = 396 + 23 * $i
        $code = ($i * 43 + 127) % 997
        $kind = ($i * 7 + 2) % 4
        $amount = if ($kind -eq 1) { 0 } else { 12900 + (($i * 1793 + 61) % 15501) }
        $total += $amount
        $fee = [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0:0.00}', ($amount / 100))
        $tag = 'KC-{0:D3}-{1}' -f $code, $tokens[$i % 5]
        $alias = '{0} {1:D3}' -f $aliases[($i * 5) % 9], $code
        Write-SlipText ('{0:D2}' -f ($i+1)) 59 $y 13 $muted Consolas
        Write-SlipText $alias 111 $y 13 $ink
        Write-SlipText $courses[($i * 2 + 3) % 9] 290 $y 13 $ink
        Write-SlipText $venues[($i + 1) % 4] 520 $y 13 $muted Consolas
        Write-SlipText $tag 703 $y 13 $blue Consolas
        Write-SlipText $fee 879 $y 13 $ink Consolas
        Write-SlipText $status[$kind] 1010 $y 12 $tone[$kind]
        if (($i + 1) % 6 -eq 0) { Add-SlipBar ($y + 19) 1 $rule }
    }
    $formatted = [string]::Format([Globalization.CultureInfo]::InvariantCulture, 'INR {0:N2}', ($total / 100))
    Write-SlipText 'Fees shown include all materials. Waived places contribute zero to the group total.' 48 1245 13 $muted
    Write-SlipText 'GROUP TOTAL' 777 1245 13 $ink 'Segoe UI' Bold
    Write-SlipText $formatted 979 1240 19 $ink Consolas Bold
    Add-SlipBar 1287 1 $rule
    Write-SlipText 'Check-in instructions' 48 1308 16 $ink 'Segoe UI' Bold
    Write-SlipText 'Keep the badge code visible. The desk checks the capital letter O, the digit 0, the capital letter I, the digit 1 and lowercase l separately.' 48 1338 13 $muted
    Write-SlipText 'This fictional sample contains no personal information and cannot be used for admission.' 48 1371 12 $wine
    $canvas.Flush()
    $stream = [IO.File]::Open($path, 'CreateNew', 'Write', 'None')
    try { $page.Save($stream, [Drawing.Imaging.ImageFormat]::Png) }
    finally { $stream.Dispose() }
}
finally {
    $canvas.Dispose()
    $page.Dispose()
    foreach ($font in $fontCache.Values) { $font.Dispose() }
    foreach ($paint in $paintCache.Values) { $paint.Dispose() }
}
Get-FileHash -LiteralPath $path -Algorithm SHA256
