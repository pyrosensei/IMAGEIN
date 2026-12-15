# Run after tools/fixtures.ps1 from the project root.
$ErrorActionPreference="Stop"
cargo build --locked --release --features qa
if ($LASTEXITCODE) { throw "QA build failed" }
$cases=[ordered]@{ empty=""; dawn="Field School.png"; compare="Field School.png"; focus="Field School.png"; small="Field School.png"; transparent="Signature.png"; appearance="" }
$cases["scale"]="Field School.png"
$cases["saved"]=""
if(Test-Path .lab\Flowers.jpg){$cases["phone"]="Flowers.jpg";$cases["error"]="Flowers.jpg"}
foreach($scene in $cases.Keys){
    $env:FITS_QA=$scene
    $opts=@{}
    if($cases[$scene]){$opts.ArgumentList='"'+(Resolve-Path (Join-Path .lab $cases[$scene])).Path+'"'}
    $p=Start-Process -FilePath "$PWD\target\release\fits.exe" @opts -Wait -PassThru -RedirectStandardError "$PWD\.lab\$scene.log"
    if($p.ExitCode -or !(Test-Path ".lab\$scene.png")){Get-Content ".lab\$scene.log";throw "Failed $scene"}
    Write-Output "$scene rendered"
}
Remove-Item Env:FITS_QA
