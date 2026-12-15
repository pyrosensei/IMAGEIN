# Optional QA suite. Four local fixtures and v0.1 outputs are not distributed.
param(
    [Parameter(Mandatory)][string]$Baseline,
    [string]$Output=".lab\review-$(Get-Date -Format yyyyMMdd-HHmmss)",
    [switch]$SkipBuild
)
$ErrorActionPreference="Stop"
if(!$SkipBuild){
    cargo build --offline --locked --release --examples
    if($LASTEXITCODE){throw "engine build failed"}
    cargo build --offline --locked --release --manifest-path tools\metric\Cargo.toml --target-dir target\metric
    if($LASTEXITCODE){throw "metric build failed"}
}
$old=(Resolve-Path -LiteralPath $Baseline).Path
$inputs=[ordered]@{photo="Flowers.jpg";pass="Field School.png";screen="dawn.png";alpha="Signature.png"}
$before=foreach($item in $inputs.Values){Get-FileHash -LiteralPath ".lab\$item"}
& .\target\release\examples\evaluate.exe $Output --suite auto,jpg,png,webp 50,100,137,200,500
if($LASTEXITCODE){throw "engine audit failed"}
$dir=(Resolve-Path -LiteralPath $Output).Path
$before | Select-Object Hash,@{n="File";e={[IO.Path]::GetFileName($_.Path)}} | Export-Csv "$dir\inputs.csv"
$rows=Import-Csv "$dir\results.csv"
# Pixel strips use just the three approved fixtures, on the source grid.
$rects=@{photo=@(809,1770,344,300);pass=@(474,320,356,169);screen=@(361,350,370,202)}
foreach($key in $rects.Keys){
    $rect=$rects[$key]
    $source=".lab\"+$inputs[$key]
    foreach($kb in @(50,100,137,200,500)){
        $row=$rows | Where-Object {$_.sample -eq $key -and $_.requested -eq "auto" -and [int]$_.kb -eq $kb}
        if(!$row){throw "Missing $key at $kb KB"}
        $name="$key-$kb"
        & .\target\release\examples\detail.exe "$dir\$name-detail.png" @rect $source "$old\$name.jpg" $row.path
        if($LASTEXITCODE){throw "Detail check failed"}
    }
}
python -B tools\qa\quality.py $dir --baseline $old
if($LASTEXITCODE){throw "quality audit failed"}
foreach($item in $before){if((Get-FileHash -LiteralPath $item.Path).Hash -ne $item.Hash){throw "A source changed"}}
Write-Output $dir
