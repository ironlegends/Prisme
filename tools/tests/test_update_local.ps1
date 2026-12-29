#Requires -Version 7.2
# All executable names refer to inert text fixtures.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$tool = Join-Path (Split-Path $PSScriptRoot -Parent) 'update-local.ps1'
$original = $env:LOCALAPPDATA
$temp = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))
if ($temp -notmatch '^[A-Za-z]:\\' -or
    [IO.DriveInfo]::new($temp.Substring(0, 3)).DriveType -ne [IO.DriveType]::Fixed) {
    throw 'The fixtures require a local temporary folder.'
}
$root = Join-Path $temp ('prisme-update-' + [guid]::NewGuid().ToString('N'))
$local = Join-Path $root 'fake user'
$download = Join-Path $root 'release'
$source = Join-Path $download 'prisme.exe'
$programs = Join-Path $local 'Programs'
$folder = Join-Path $programs 'Prisme'
$target = Join-Path $folder 'Prisme.exe'
$other = Join-Path $root 'other'
$script:checks = 0

function Assert-Fixture([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
    $script:checks++
}
function Get-FixtureDigest([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}
function Assert-Refusal([scriptblock]$Action, [string]$Label) {
    try { $null = & $Action } catch { $script:checks++; return }
    throw "Expected refusal for $Label"
}

try {
    foreach ($directory in $local, $download, $other) {
        $null = [IO.Directory]::CreateDirectory($directory)
    }
    $env:LOCALAPPDATA = $local
    Assert-Fixture ($env:LOCALAPPDATA -eq $local -and $original -ne $local) 'Isolation required'
    [IO.File]::WriteAllText($source, 'synthetic version one')
    $first = Get-FixtureDigest $source
    $v1 = @{ Source = $source; Sha256 = $first }
    $check = & $tool @v1
    Assert-Fixture ($check.Mode -eq 'Check' -and $check.Target -ceq $target) 'Wrong dry run'
    $guarded = Join-Path $root 'verified-folder'
    $moved = Join-Path $root 'displaced-folder'
    $null = [IO.Directory]::CreateDirectory($guarded)
    $guard = [PrismeOfflineUpdateV1]::DirectoryHandle($guarded)
    try {
        Assert-Refusal { [IO.Directory]::Move($guarded, $moved) } 'directory rename while held'
        Assert-Fixture ([IO.Directory]::Exists($guarded)) 'Directory lock released too early'
    } finally { $guard.Dispose() }
    [IO.Directory]::Move($guarded, $moved)
    Assert-Fixture ([IO.Directory]::Exists($moved)) 'Unexpected lock after release'
    Assert-Fixture (-not [IO.Directory]::Exists($programs)) 'Check created a directory'
    Assert-Refusal { & $tool -Source $source -Apply } 'missing checksum'
    Assert-Refusal { & $tool -Source $source -Sha256 '1234' -Apply } 'short checksum'
    Assert-Refusal { & $tool -Source $source -Sha256 ('0' * 64) -Apply } 'wrong checksum'
    Assert-Refusal { & $tool @v1 -ExpectedInstalledSha256 $first -Apply } 'missing expected target'
    foreach ($unsafe in @('prisme.exe', '\\invalid.example\volume\Prisme.exe', '\\?\C:\Prisme.exe',
                           "$download\..\release\Prisme.exe", ($source + ':stream'), "$download\NUL.exe")) {
        Assert-Refusal { & $tool -Source $unsafe -Sha256 $first -Apply } 'unsafe path'
    }
    Assert-Fixture (-not [IO.Directory]::Exists($programs)) 'Refusal changed the destination'
    $junction = Join-Path $root 'junction'
    $null = New-Item -ItemType Junction -Path $junction -Target $download
    try {
        Assert-Refusal { & $tool -Source "$junction\Prisme.exe" -Sha256 $first -Apply } 'source junction'
    } finally { [IO.Directory]::Delete($junction) }
    $null = New-Item -ItemType Junction -Path $programs -Target $other
    try {
        Assert-Refusal { & $tool @v1 -Apply } 'destination junction'
        Assert-Fixture (-not [IO.Directory]::Exists("$other\Prisme")) 'Directory escape'
    } finally { [IO.Directory]::Delete($programs) }
    $installed = & $tool @v1 -Apply
    Assert-Fixture ($installed.Mode -eq 'Installed' -and (Get-FixtureDigest $target) -eq $first) 'Install failed'
    $sentinel = Join-Path $folder 'keep.txt'
    [IO.File]::WriteAllText($sentinel, 'unchanged')
    [IO.File]::WriteAllText($source, 'synthetic version two')
    $second = Get-FixtureDigest $source
    $v2 = @{ Source = $source; Sha256 = $second.ToLowerInvariant(); ExpectedInstalledSha256 = $first }
    Assert-Refusal { & $tool -Source $source -Sha256 $second -Apply } 'missing old checksum'
    Assert-Refusal { & $tool -Source $source -Sha256 $second -ExpectedInstalledSha256 $second -Apply } 'unexpected current file'
    $held = [IO.File]::Open($target, 'Open', 'Read', 'Read')
    try {
        Assert-Refusal { & $tool @v2 } 'occupied target during check'
        Assert-Refusal { & $tool @v2 -Apply } 'occupied target'
    } finally { $held.Dispose() }
    $linked = Join-Path $other 'hardlink'
    foreach ($path in $source, $target) {
        $null = New-Item -ItemType HardLink -Path $linked -Target $path
        try {
            Assert-Refusal { & $tool @v2 -Apply } 'multiple file links'
        } finally { [IO.File]::Delete($linked) }
    }
    $check = & $tool @v2
    Assert-Fixture ($check.Mode -eq 'Check' -and (Get-FixtureDigest $target) -eq $first) 'Update check mutated target'
    Assert-Fixture ($check.Backup -ceq (Join-Path $folder "Prisme.$first.bak")) 'Backup outside installation directory'
    Assert-Fixture ([IO.Directory]::GetFileSystemEntries($folder).Count -eq 2) 'Check created backups'
    $updated = & $tool @v2 -Apply
    Assert-Fixture ($updated.Mode -eq 'Updated' -and (Get-FixtureDigest $target) -eq $second) 'Update failed'
    Assert-Fixture ((Get-FixtureDigest $updated.Backup) -eq $first) 'Bad backup'
    $restore = @{ Rollback = $true; Sha256 = $first; ExpectedInstalledSha256 = $second }
    $null = & $tool @restore
    Assert-Fixture ((Get-FixtureDigest $target) -eq $second) 'Check restored a file'
    [IO.File]::WriteAllText($updated.Backup, 'damaged')
    Assert-Refusal { & $tool @restore -Apply } 'damaged backup'
    Assert-Refusal { & $tool @restore -Apply -Source $source } 'external rollback path'
    Assert-Fixture ((Get-FixtureDigest $target) -eq $second) 'Restore failure changed active binary'
    [IO.File]::WriteAllText($updated.Backup, 'synthetic version one')
    $rolledBack = & $tool @restore -Apply
    Assert-Fixture ($rolledBack.Mode -eq 'Restored' -and (Get-FixtureDigest $target) -eq $first) 'Restore failed'
    Assert-Fixture ((Get-FixtureDigest $rolledBack.Backup) -eq $second) 'Restore lost outgoing binary'
    [IO.File]::WriteAllText($updated.Backup, 'stale backup')
    Assert-Refusal { & $tool @v2 -Apply } 'untrusted existing backup'
    Assert-Fixture ([IO.File]::ReadAllText($updated.Backup) -ceq 'stale backup') 'Overwrote an unexpected backup'
    [IO.File]::WriteAllText($updated.Backup, 'synthetic version one')
    $null = & $tool @v2 -Apply
    Assert-Fixture ([IO.File]::ReadAllText($sentinel) -ceq 'unchanged') 'Unrelated file changed'
    Assert-Fixture ([IO.Directory]::GetFileSystemEntries($folder).Count -eq 4) 'Staging file or duplicate backup left behind'
    # Simulate a name being reused while the updater holds the verified file.
    $race = Join-Path $other 'Prisme.exe'
    [IO.File]::WriteAllText($race, 'was verified')
    $old = [PrismeOfflineUpdateV1]::ReadFile($race, $true)
    $stage = [PrismeOfflineUpdateV1]::Stage((Join-Path $other 'staging.tmp'))
    try {
        [IO.File]::Move($race, (Join-Path $other 'moved'))
        [IO.File]::WriteAllText($race, 'new owner')
        Assert-Refusal { [PrismeOfflineUpdateV1]::Publish($stage, $race, $old) } 'destination identity changed'
        Assert-Fixture ([IO.File]::ReadAllText($race) -ceq 'new owner') 'Replaced an unexpected file'
    } finally {
        try {
            if ($stage.CanRead) { [PrismeOfflineUpdateV1]::Discard($stage) }
        } finally { $stage.Dispose(); $old.Dispose() }
    }
    Assert-Fixture (-not [IO.File]::Exists((Join-Path $other 'staging.tmp'))) 'Failed publication left a staging file'
} finally {
    $env:LOCALAPPDATA = $original
    if ([IO.Directory]::Exists($root)) {
        $actual = [IO.Path]::GetFullPath($root)
        if ([IO.Path]::GetDirectoryName($actual) -ne $temp -or
            [IO.Path]::GetFileName($actual) -notmatch '^prisme-update-[0-9a-f]{32}$') { throw 'Unexpected test folder' }
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
Assert-Fixture ($env:LOCALAPPDATA -eq $original -and -not [IO.Directory]::Exists($root)) 'Cleanup failed'
"OK - $script:checks assertions on isolated offline fixtures"
