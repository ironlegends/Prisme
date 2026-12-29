# Measure GPU memory and 3D engine use for Prisme and SignalRGB with Prisme outputs disabled.
# Usage: pwsh tools/measure-gpu.ps1 -Seconds 20 [-Desktop] [-Program path]
# Ask first. SignalRGB must already be running, which stops Prisme fan control.
# Start and close a second Prisme with outputs disabled. Use the installed copy unless -Program is set.
param(
    [string]$Program=(Join-Path $env:LOCALAPPDATA 'Programs\Prisme\Prisme.exe'),
    [ValidateRange(15,120)][int]$Seconds=20,
    [switch]$Desktop
)
$ErrorActionPreference='Stop'
$other=Get-Process -Name SignalRgb -ErrorAction Stop | Select-Object -First 1
$s=[Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Program).Path)
$s.CreateNoWindow=$true
$s.UseShellExecute=$false
$s.RedirectStandardOutput=$s.RedirectStandardError=$true
$s.StandardOutputEncoding=[Text.Encoding]::UTF8
$s.ArgumentList.Add($(if($Desktop){'--mesure'}else{'--synthese'}))
$s.ArgumentList.Add($Seconds.ToString())
$p=[Diagnostics.Process]::Start($s)
$out=$p.StandardOutput.ReadToEndAsync()
$err=$p.StandardError.ReadToEndAsync()
function Get-ProcessGpuReading($Memory,$Engines,$IdValue) {
    $pattern="^pid_$($IdValue)_"
    $ram=@($Memory |Where-Object Name -Match $pattern)
    $engines3d=@($Engines |Where-Object {($_.Name -match $pattern) -and ($_.Name -like '*engtype_3D')})
    if($ram.Count -ne 1 -or $engines3d.Count -ne 1){return $null}
    [pscustomobject]@{
        dedicatedMiB=[Math]::Round($ram[0].DedicatedUsage/1MB,3)
        sharedMiB=[Math]::Round($ram[0].SharedUsage/1MB,3)
        running=[long]$engines3d[0].RunningTime
        time=[long]$engines3d[0].Timestamp_Sys100NS
    }
}
function Measure-ProcessGpu($Rows){
    $r=@($Rows|Where-Object {$_})
    if ($r.Count -lt 3){throw 'Insufficient GPU counter samples.'}
    $delta=$r[-1].time-$r[0].time
    if($delta -le 0 -or $r[-1].running -lt $r[0].running){throw '3D counter reset.'}
    $i=[Math]::Floor($r.Count/2)
    [pscustomobject]@{
        samples=$r.Count
        seconds=[Math]::Round($delta/1e7,2)
        dedicatedMiB=($r.dedicatedMiB|Sort-Object)[$i]
        sharedMiB=($r.sharedMiB|Sort-Object)[$i]
        engine3dPct=[Math]::Round(100*($r[-1].running-$r[0].running)/$delta,4)
    }
}
try{
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $filter="Name LIKE 'pid_$($p.Id)_%' OR Name LIKE 'pid_$($other.Id)_%'"
    $prisme=@()
    $signal=@()
    Start-Sleep -Milliseconds 1100
    while(!$p.HasExited -and $timer.Elapsed.TotalSeconds -lt $Seconds-1){
        $memory=Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter $filter
        $engines=Get-CimInstance -ClassName Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter $filter
        $prisme+=Get-ProcessGpuReading $memory $engines $p.Id
        $signal+=Get-ProcessGpuReading $memory $engines $other.Id
        Start-Sleep -Milliseconds 750
    }
    if(!$p.WaitForExit(8000)){throw 'Measurement took too long to finish.'}
    $result=$out.GetAwaiter().GetResult()
    if($p.ExitCode -ne 0){throw "$result $($err.GetAwaiter().GetResult())"}
    [pscustomobject]@{
        sha256=(Get-FileHash -LiteralPath $Program).Hash
        prisme=Measure-ProcessGpu $prisme
        signalRgb=Measure-ProcessGpu $signal
        run=($result|ConvertFrom-Json)
    }|ConvertTo-Json -Depth 6
}finally{
    if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
    $p.Dispose()
}
