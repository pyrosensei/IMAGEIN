# Names are relative to Assets in both the sparse package and external installation.
function Get-ImageinLogoSizes {
    $logos = [ordered]@{'Square44x44Logo.png'=44; 'Square150x150Logo.png'=150; 'StoreLogo.png'=50}
    foreach ($size in 16,20,24,28,30,32,36,40,44,48,60,64,72,80,96,128,256) {
        $logos["Square44x44Logo.targetsize-$size.png"] = $size
        $logos["Square44x44Logo.targetsize-${size}_altform-unplated.png"] = $size
    }
    $logos['Square44x44Logo.scale-200.png'] = 88
    $logos['Square44x44Logo.scale-400.png'] = 176
    return $logos
}
