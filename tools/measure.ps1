# First launch of this binary in the series, then warm repeats. No cache flush.
param([string]$Exe=".\target\release\fits.exe")
$ErrorActionPreference="Stop"
$binary=(Resolve-Path -LiteralPath $Exe).Path
foreach($i in 1..4){
    $t=[Diagnostics.Stopwatch]::StartNew()
    $p=Start-Process -FilePath $binary -PassThru
    while(!$p.HasExited -and !$p.MainWindowHandle -and $t.ElapsedMilliseconds -lt 10000){
        Start-Sleep -Milliseconds 10
        $p.Refresh()
    }
    $ms=$t.ElapsedMilliseconds
    if($p.HasExited -or !$p.MainWindowHandle){throw "No window"}
    Start-Sleep -Seconds 3
    $p.Refresh()
    $cpu=$p.TotalProcessorTime
    Start-Sleep -Seconds 2
    $p.Refresh()
    [pscustomobject]@{
        Run=$i;WindowMs=$ms
        WorkingMiB=[math]::Round($p.WorkingSet64/1MB,1)
        PrivateMiB=[math]::Round($p.PrivateMemorySize64/1MB,1)
        CpuMsInTwoSeconds=($p.TotalProcessorTime-$cpu).TotalMilliseconds
    } | ConvertTo-Json -Compress
    if(!$p.CloseMainWindow() -or !$p.WaitForExit(4000) -or $p.ExitCode){throw "Exit failed"}
}
