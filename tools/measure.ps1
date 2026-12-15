# PowerShell 7. Separate control readiness, preview and memory. No cache purge.
param([string]$Exe="target\release\IMAGEIN.exe",[string]$Baseline="",[string]$Output=".lab\measure-$(Get-Date -Format yyyyMMdd-HHmmss)",
      [int]$Runs=3,[string[]]$Samples=@('empty','pass','photo','screen','alpha'))
$ErrorActionPreference="Stop"
$dir=(New-Item -ItemType Directory -Path $Output).FullName
$built=(Resolve-Path -LiteralPath $Exe).Path
$inputs=@{empty="";pass="docs\Field School.png";photo=".lab\Flowers.jpg";screen=".lab\dawn.png";alpha=".lab\Signature.png"}
$builds=[ordered]@{}
if($Baseline){$builds['v0.1']=(Resolve-Path -LiteralPath $Baseline).Path}
$builds['full']=$built
$builds['quick']=$built
$freq=[Diagnostics.Stopwatch]::Frequency
function Get-ImageinMarker([string[]]$lines,[string]$tag,[long]$from) {
    $line=$lines | Where-Object {$_ -match "^$tag [0-9]+$"} | Select-Object -First 1
    if($line){return [Math]::Round((([long]($line.Split(' ')[1]))-$from)*1000.0/$freq,2)}
}
foreach($mode in $builds.Keys){
    $file=$builds[$mode]
    foreach($sample in $Samples){
        if($mode -eq 'quick' -and $sample -eq 'empty'){continue}
        if($sample -notin $inputs.Keys){throw "Unknown input $sample"}
        if($inputs[$sample] -and !(Test-Path -LiteralPath $inputs[$sample])){continue}
        foreach($i in 1..$Runs){
            $log="$dir\$mode-$sample-$i.log"
            $opts=@{FilePath=$file;RedirectStandardError=$log;PassThru=$true}
            $argv=if($mode -eq 'v0.1'){''}elseif($mode -eq 'quick'){'--timings --quick '}else{'--timings '}
            if($inputs[$sample]){$argv+='"'+(Resolve-Path -LiteralPath $inputs[$sample]).Path+'"'}
            if($argv){$opts.ArgumentList=$argv}
            $beg=[Diagnostics.Stopwatch]::GetTimestamp()
            $p=Start-Process @opts
            $limit=$beg+$freq*12
            while(!$p.HasExited -and !$p.MainWindowHandle -and [Diagnostics.Stopwatch]::GetTimestamp() -lt $limit){
                Start-Sleep -Milliseconds 10
                $p.Refresh()
            }
            $handle=[math]::Round(([Diagnostics.Stopwatch]::GetTimestamp()-$beg)*1000.0/$freq,2)
            if($p.HasExited -or !$p.MainWindowHandle){throw "No app window for $file"}
            Start-Sleep -Milliseconds 2600
            $p.Refresh()
            $cpu=$p.TotalProcessorTime
            Start-Sleep -Seconds 2
            $p.Refresh()
            $idle=[math]::Round(($p.TotalProcessorTime-$cpu).TotalMilliseconds,2)
            $ws=[math]::Round($p.WorkingSet64/1MB,1)
            $priv=[math]::Round($p.PrivateMemorySize64/1MB,1)
            $peak=[math]::Round($p.PeakWorkingSet64/1MB,1)
            if(!$p.CloseMainWindow() -or !$p.WaitForExit(10000) -or $p.ExitCode){throw 'App did not quit normally'}
            $events=Get-Content -LiteralPath $log
            $record=[pscustomobject]@{
                Mode=$mode;Sample=$sample;Run=$i;Cache=if($i -eq 1){'first'}else{'warm'}
                HandleMs=$handle;ControlsMs=Get-ImageinMarker $events 'controls' $beg
                PreviewMs=Get-ImageinMarker $events 'ready' $beg
                WorkingMiB=$ws;PrivateMiB=$priv;PeakMiB=$peak;IdleCpuMs2s=$idle
                Executable=(Get-FileHash -LiteralPath $file).Hash
            }
            $record | Export-Csv -Path "$dir\results.csv" -Append
            $record | Select-Object Mode,Sample,Run,ControlsMs,PreviewMs,WorkingMiB,PeakMiB,IdleCpuMs2s | ConvertTo-Json -Compress
        }
    }
}
Write-Output $dir
