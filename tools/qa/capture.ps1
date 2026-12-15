# Run in PowerShell 7 at the project root. The qa feature is excluded from dist.
param([string]$Out=".lab\captures-$(Get-Date -Format yyyyMMdd-HHmmss)", [string[]]$Only=@(), [switch]$SkipBuild)
$ErrorActionPreference="Stop"
if(!$SkipBuild){
    cargo build --release --locked --offline --features qa --bin IMAGEIN
    if($LASTEXITCODE){throw "QA build failed"}
}
$folder=(New-Item -ItemType Directory -Path $Out).FullName
$inputDir=(New-Item -ItemType Directory -Path "$folder\input").FullName
$pass="Field School.png"
Copy-Item -LiteralPath "docs\$pass" -Destination $inputDir
$cases=[ordered]@{ quick=$pass; inspect=$pass; ready=$pass; compare=$pass; saved=$pass; empty=""; appearance=""; explorer="";
    original=$pass; dawn=$pass; details=$pass; invalid=$pass; custom=$pass; webp=$pass; error=$pass; bounds=$pass; rapid=$pass;
    small=$pass; scale=$pass; "quick-small"=$pass; missing="Missing.jpg"; corrupt="Corrupt.png"; multiple=$pass }
Set-Content -Path "$inputDir\Corrupt.png" -Value 'not a photo'
if(Test-Path .lab\Signature.png){
    Copy-Item -LiteralPath .lab\Signature.png -Destination $inputDir
    $cases['alpha']='Signature.png'
    $cases['transparent']='Signature.png'
}
if(Test-Path .lab\Flowers.jpg){$cases['phone']=(Resolve-Path .lab\Flowers.jpg).Path}
if(Test-Path .lab\dawn.png){$cases['screen']=(Resolve-Path .lab\dawn.png).Path}
try{
    $env:IMAGEIN_QA_DIR=$folder
    foreach($name in $cases.Keys){
        if($Only.Count -and $name -notin $Only){continue}
        $env:IMAGEIN_QA=$name
        $opts=@{}
        if($cases[$name]){
            $file=$cases[$name]
            if(![IO.Path]::IsPathFullyQualified($file)){$file=Join-Path $inputDir $file}
            $argv='"'+$file+'"'
            if($name -eq 'multiple'){$argv+=' '+$argv}
            if($name -in @('quick','inspect','saved','error','invalid','original','details','custom','webp','rapid','quick-small','missing','corrupt','multiple','transparent','alpha','bounds')){$argv='--quick '+$argv}
            $opts.ArgumentList=$argv
        }
        $p=Start-Process -FilePath "$PWD\target\release\IMAGEIN.exe" @opts -PassThru -Wait -RedirectStandardError "$folder\$name.log"
        if($p.ExitCode -or !(Test-Path "$folder\$name.png")){
            Get-Content "$folder\$name.log"
            throw "Failed $name"
        }
        Write-Output "$name ok"
    }
}finally{
    Remove-Item -LiteralPath Env:IMAGEIN_QA -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath Env:IMAGEIN_QA_DIR -ErrorAction SilentlyContinue
}
Write-Output $folder
