# Sample per-process counters during playback already in progress.
# Called by video-playback.py or run pwsh tools/video-gpu.ps1 -ProcessId 1234. Read-only.
param([Parameter(Mandatory)][int]$ProcessId,[ValidateRange(10,210)][int]$Seconds=46)
$ErrorActionPreference='Stop'
$p=Get-Process -Id $ProcessId
if($p.Name -notin @('SignalRgb','Prisme')){throw 'Unexpected process.'}
$filter="Name LIKE 'pid_$($p.Id)_%'"
$timer=[Diagnostics.Stopwatch]::StartNew()
$samples=@()
while(!$p.HasExited -and $timer.Elapsed.TotalSeconds -lt $Seconds){
    $ram=@(Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter $filter)
    $eng=@(Get-CimInstance -ClassName Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter $filter |Where-Object Name -Like '*engtype_3D')
    if($ram.Count -eq 1 -and $eng.Count -eq 1){
        $samples+=[pscustomobject]@{
            dedicatedMiB=[Math]::Round($ram[0].DedicatedUsage/1MB,3)
            sharedMiB=[Math]::Round($ram[0].SharedUsage/1MB,3)
            running=[long]$eng[0].RunningTime
            time=[long]$eng[0].Timestamp_Sys100NS
        }
    }
    Start-Sleep -Milliseconds 900
}
if ($p.HasExited -or $samples.Count -lt 5){throw 'Insufficient GPU counter samples.'}
$delta=$samples[-1].time-$samples[0].time
if($delta -le 0 -or $samples[-1].running -lt $samples[0].running){throw '3D counter reset.'}
$i=[Math]::Floor($samples.Count/2)
[pscustomobject]@{
    samples=$samples.Count
    seconds=[Math]::Round($delta/1e7,2)
    dedicatedMiB=($samples.dedicatedMiB|Sort-Object)[$i]
    sharedMiB=($samples.sharedMiB|Sort-Object)[$i]
    engine3dPct=[Math]::Round(100*($samples[-1].running-$samples[0].running)/$delta,4)
}|ConvertTo-Json -Compress
