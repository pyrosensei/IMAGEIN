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
    if($name -eq "libwebp-sys"){
        $files=@($files)+@(Get-Item -LiteralPath "$($folder.FullName)\vendor\COPYING","$($folder.FullName)\vendor\PATENTS")
    }
    if(!$files){
        # Some published crates declare licenses without a bundled
        # license file. Reference the complete standard text in this bundle.
        if($name -eq "clipboard-win" -and $lic -eq "BSL-1.0"){
            $standard=(Get-Item "$root\registry\src\*\error-code-3.4.0\LICENSE"|Select-Object -First 1)
        }elseif($name -in @("enough","quantette") -and $lic -eq "MIT OR Apache-2.0"){
            $standard=(Get-Item "$root\registry\src\*\image-0.25.*\LICENSE-APACHE"|Select-Object -First 1)
        }elseif($name -in @("winapi-x86_64-pc-windows-gnu","winapi-i686-pc-windows-gnu") -and $lic -eq "MIT/Apache-2.0"){
            # These import libraries belong to winapi-rs and share its notices.
            $standard=(Get-Item "$root\registry\src\*\winapi-0.3.9\LICENSE-APACHE"|Select-Object -First 1)
        }else{throw "Missing notice for $name"}
        $contents=(Get-Content -LiteralPath $standard.FullName -Raw).Trim()
        $notices[$contents]+=" $name-$ver (standard license text)"
    }
    foreach($file in $files){
        $content=(Get-Content -LiteralPath $file.FullName -Raw).Trim()
        $rel=[IO.Path]::GetRelativePath($folder.FullName,$file.FullName).Replace('\','/')
        $notices[$content]+=" $name-$ver/$rel"
    }
    "$name $ver   $lic   https://crates.io/crates/$name/$ver"
}
@("IMAGEIN - third-party notices for Windows x64","Includes build dependencies and the bundled libwebp notices.","This software is based in part on the work of the Independent JPEG Group.","",$index,"",$(foreach($n in $notices.Keys){"---";$notices[$n];"";$n;""})) | Set-Content THIRD-PARTY.txt -Encoding utf8
