# Check the embedded task selector against inert objects only, without Task Scheduler or a worker.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../../src/ui/instruments/deck/task.ps1"
$dir = 'C:\Program Files\Prisme Ventilation'
function New-TestTask($name) {
    $action = [pscustomobject]@{
        Path = "$dir\Prisme-$name.exe"
        Arguments = '--cooling-owner'
        WorkingDirectory = $dir
    }
    $actions = [pscustomobject]@{ Count = 1; Action = $action }
    $actions | Add-Member ScriptMethod Item { if ($args[0] -eq 1) { $this.Action } }
    [pscustomobject]@{ Name = "Prisme $name"; Enabled = $true; Definition = @{ Actions = $actions } }
}
$folder = [pscustomobject]@{ Tasks = @{} }
$folder | Add-Member ScriptMethod GetTask {
    $item = $this.Tasks[$args[0]]
    if (!$item) { throw [IO.FileNotFoundException]::new() }
    if ($item -is [Exception]) { throw $item }
    $item
}
$old = New-TestTask Ventilation
$new = New-TestTask Cooling
if (Get-CoolingTask $folder $dir) { throw 'Missing task' }
foreach ($task in $old, $new) {
    $folder.Tasks = @{ $task.Name = $task }
    if ((Get-CoolingTask $folder $dir) -ne $task) { throw 'Expected the installed task' }
}
$folder.Tasks[$old.Name] = $old
if (Get-CoolingTask $folder $dir) { throw 'Ambiguous tasks' }
$folder.Tasks[$old.Name] = [UnauthorizedAccessException]::new()
try {
    $null = Get-CoolingTask $folder $dir
    throw 'Access denied must abort the restart'
} catch {
    if ($_.Exception.GetBaseException() -isnot [UnauthorizedAccessException]) { throw }
}
$folder.Tasks = @{ $new.Name = $new }
$new.Definition.Actions.Action.Path = "$dir\Prisme-Ventilation.exe"
if (Get-CoolingTask $folder $dir) { throw 'Mismatched executable' }
$folder.Tasks = @{ $old.Name = $old }
$old.Definition.Actions.Action.Arguments = '--cooling-preview'
if (Get-CoolingTask $folder $dir) { throw 'Unexpected arguments' }
