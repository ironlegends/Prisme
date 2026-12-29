# Une seule tâche connue, même si l’autre est masquée ou désactivée.
function Get-CoolingTask($folder, $dir) {
    $found = $null
    foreach ($name in 'Cooling', 'Ventilation') {
        try {
            $task = $folder.GetTask('Prisme ' + $name)
        } catch {
            # Seule l’absence de la tâche autorise à poursuivre.
            if ($_.Exception.GetBaseException().HResult -eq 0x80070002) { continue }
            throw
        }
        if (!$task -or $found -or !$task.Enabled) { return }
        $actions = $task.Definition.Actions
        if ($actions.Count -ne 1) { return }
        $action = $actions.Item(1)
        $exe = [IO.Path]::Combine($dir, 'Prisme-' + $name + '.exe')
        if ($action.Path -ine $exe -or $action.Arguments -cne '--cooling-owner' -or
            $action.WorkingDirectory -ine $dir) { return }
        $found = $task
    }
    return $found
}
