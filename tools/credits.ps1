# Assemble notices from the resolved Windows graph. Run after the locked build.
$ErrorActionPreference='Stop'
$root=if($env:CARGO_HOME){$env:CARGO_HOME}else{"$HOME\.cargo"}
$lines=cargo tree --locked --offline --prefix none --edges normal,build --format '{p}|{l}'
if($LASTEXITCODE){throw 'Cannot read Cargo tree'}
$entries=$lines -replace ' \(\*\)$','' -replace ' \(proc-macro\)','' | Sort-Object -Unique
$notices=[ordered]@{}
$index=foreach($line in $entries){
    if ($line -notmatch '^(\S+) v(\S+)\|(.+)$'){continue}
    $name=$Matches[1];$ver=$Matches[2];$lic=$Matches[3]
    $folder=Get-Item "$root\registry\src\*\$name-$ver" | Select-Object -First 1
    if(!$folder){throw "No source for $name"}
    $files=Get-ChildItem -LiteralPath $folder.FullName -File | Where-Object Name -Match '^(licen[cs]e|copying|notice|copyright)'
    if($name -eq "epaint_default_fonts"){$files=@($files)+@(Get-ChildItem "$($folder.FullName)\fonts\*.txt")}
    if(!$files){Write-Warning "See upstream license for $name"}
    foreach($file in $files){
        $content=(Get-Content -LiteralPath $file.FullName -Raw).Trim()
        $notices[$content]+=" $name-$ver/$($file.Name)"
    }
    "$name $ver   $lic   https://crates.io/crates/$name/$ver"
}
@("Fits - third-party notices for Windows x64","Includes build dependencies and embedded font notices.","",$index,"",$(foreach($n in $notices.Keys){"---";$notices[$n];"";$n;""})) | Set-Content THIRD-PARTY.txt -Encoding utf8
