# Le bouton du bureau relance uniquement la tâche installée. Ne jamais forcer la fin du moteur.
$ErrorActionPreference = 'Stop'
$dir = 'C:\Program Files\Prisme Ventilation'
$stop = [IO.Path]::Combine($dir, 'stop')
$service = New-Object -ComObject Schedule.Service
$service.Connect()
$folder = $service.GetFolder('\')
$task = Get-CoolingTask $folder $dir
if (!$task) { exit 1 }
$exe = $task.Definition.Actions.Item(1).Path

function Get-CoolingWorkers {
    [Diagnostics.Process]::GetProcessesByName('Prisme-Cooling')
    [Diagnostics.Process]::GetProcessesByName('Prisme-Ventilation')
}
$running = @(Get-CoolingWorkers)
if ($running.Length -gt 1 -or [IO.File]::Exists($stop)) { exit 1 }
if ($running.Length -eq 1) {
    $worker = $running[0]
    $null = $worker.Handle
    if ($worker.MainModule.FileName -ine $exe -or $task.State -ne 4) { exit 1 }
    [IO.File]::Open($stop, 'CreateNew', 'Write').Dispose()
    try {
        if (!$worker.WaitForExit(15000) -or $worker.ExitCode -ne 0) { exit 1 }
        [IO.File]::Delete($stop)
    } finally {
        $worker.Dispose()
    }
}
for ($i = 0; $i -lt 50 -and $task.State -eq 4; $i++) { [Threading.Thread]::Sleep(100) }
$task = Get-CoolingTask $folder $dir
if (!$task -or $task.Definition.Actions.Item(1).Path -ine $exe -or
    $task.State -ne 3 -or @(Get-CoolingWorkers).Length) { exit 1 }
$null = $task.Run($null)
exit 0
