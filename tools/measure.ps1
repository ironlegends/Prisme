# Measure Prisme CPU and memory use against SignalRGB if already running.
# Usage: pwsh tools/measure.ps1 -Seconds 20 [-Synthetic | -Tray] [-Program path]
# Start and close a second Prisme with outputs disabled. -Tray requires no running Prisme instance.
param(
    [ValidateRange(3,600)][int]$Seconds=20,
    [string]$Program=(Join-Path $PSScriptRoot '..\target\release\prisme.exe'),
    [switch]$Synthetic,
    [switch]$Tray
)
$ErrorActionPreference='Stop'
$start=[Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Program).Path)
$start.CreateNoWindow=$true
$start.UseShellExecute=$false
$start.RedirectStandardOutput=$start.RedirectStandardError=$true
$start.StandardOutputEncoding=[Text.Encoding]::UTF8
if ($Tray) {
    if ($Synthetic) {throw 'Choose a single workload.'}
    if (Get-Process -Name Prisme -ErrorAction SilentlyContinue){throw 'Prisme is already running.'}
    if (-not ('PrismeBench' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PrismeBench {
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
}
'@
    }
}else{
    $start.ArgumentList.Add($(if($Synthetic){'--synthese'}else{'--mesure'}))
    $start.ArgumentList.Add($Seconds.ToString())
}
$app=Get-Process -Name SignalRgb -ErrorAction SilentlyContinue | Select-Object -First 1
$p=[Diagnostics.Process]::Start($start)
$stdout=$p.StandardOutput.ReadToEndAsync()
$stderr=$p.StandardError.ReadToEndAsync()
function Read-Usage([Diagnostics.Process]$Proc){
    if(!$Proc -or $Proc.HasExited){return $null}
    try{
        $Proc.Refresh()
        [pscustomobject]@{time=$timer.Elapsed.TotalSeconds;cpu=$Proc.TotalProcessorTime.TotalSeconds;resident=$Proc.WorkingSet64;private=$Proc.PrivateMemorySize64}
    }catch{if(!$Proc.HasExited){throw}}
}
function Get-UsageSummary($Rows){
    if($Rows.Count -lt 2){return $null}
    $a=$Rows[0];$b=$Rows[-1]
    $mid=[Math]::Floor($Rows.Count/2)
    [pscustomobject]@{
        samples=$Rows.Count
        elapsed=[Math]::Round(($b.time-$a.time),2)
        cpuPct=[Math]::Round(100*($b.cpu-$a.cpu)/(($b.time-$a.time)*[Environment]::ProcessorCount),3)
        wsMiB=[Math]::Round(($Rows.resident|Sort-Object)[$mid]/1MB,2)
        privateMiB=[Math]::Round(($Rows.private|Sort-Object)[$mid]/1MB,2)
    }
}
$timer=[Diagnostics.Stopwatch]::StartNew()
$hwnd=[IntPtr]::Zero
try{
    if($Tray){
        if(!$p.WaitForInputIdle(5000)){throw 'Test window is not processing messages.'}
        while(!$p.HasExited -and $timer.Elapsed.TotalSeconds -lt 5){
            $p.Refresh()
            if($p.MainWindowHandle -ne [IntPtr]::Zero){$hwnd=$p.MainWindowHandle;break}
            Start-Sleep -Milliseconds 50
        }
        if($hwnd -eq [IntPtr]::Zero){throw 'Test window not found.'}
        [void][PrismeBench]::ShowWindow($hwnd,6)
        $reduction=[Diagnostics.Stopwatch]::StartNew()
        while([PrismeBench]::IsWindowVisible($hwnd) -and $reduction.Elapsed.TotalSeconds -lt 5){
            Start-Sleep -Milliseconds 50
        }
        if($p.HasExited -or [PrismeBench]::IsWindowVisible($hwnd)){throw 'Could not minimize the window.'}
        $timer.Restart()
    }
    $sample1=@()
    $sample2=@()
    while(!$p.WaitForExit(250)){
        if ($Tray -and $timer.Elapsed.TotalSeconds -ge $Seconds) {
            [void][PrismeBench]::PostMessageW($hwnd,16,0,0)
            if(!$p.WaitForExit(8000)){throw 'Window took too long to close.'}
            break
        }
        if($timer.Elapsed.TotalSeconds -gt ($Seconds+15)){throw 'Measurement timed out.'}
        if($timer.Elapsed.TotalSeconds -ge 1){
            if($v=Read-Usage $p){$sample1+=$v}
            if($w=Read-Usage $app){$sample2+=$w}
        }
    }
    $result=$stdout.GetAwaiter().GetResult()
    if($p.ExitCode -ne 0){throw "$result $($stderr.GetAwaiter().GetResult())"}
    [pscustomobject]@{
        cores=[Environment]::ProcessorCount
        prisme=Get-UsageSummary $sample1
        signalRgb=Get-UsageSummary $sample2
        run=if($Tray){[pscustomobject]@{source='Minimized UI, preview without activation';seconds=$Seconds}}else{$result|ConvertFrom-Json}
    }|ConvertTo-Json -Depth 6
}finally{
    if(!$p.HasExited -and $hwnd -ne [IntPtr]::Zero){
        [void][PrismeBench]::PostMessageW($hwnd,16,0,0)
        [void]$p.WaitForExit(5000)
    }
    if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
    $p.Dispose()
}

