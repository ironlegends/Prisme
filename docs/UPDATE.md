# Update or roll back Prisme offline

The optional PowerShell script installs one file for the current Windows user: `%LOCALAPPDATA%\Programs\Prisme\Prisme.exe`. It does not download anything, launch Prisme, request elevation or update OpenRGB. Portable copies elsewhere stay unchanged.

## Before switching versions

1. Extract the new release into a **separate folder** on a fixed local drive. Use a trusted script and the expected SHA-256 of **Prisme.exe**, not the ZIP. For the Windows ZIP, first follow the checksum instructions in [QUICKSTART.txt](../QUICKSTART.txt). Use the executable digest in `BUILD.txt`. For a [local build](BUILD.md), use the verified build digest. A hash checks file contents, not the publisher.
2. Save your work. Wait until you can interrupt lighting and accept the [Windows prompt for the RAM](OPENRGB.md#light-the-ram) again if you light it. Stop sync and exit Prisme, including the tray icon. Keep your cooling software running. For an [existing Prisme worker](COOLING.md#existing-installations), leave `Prisme-Cooling.exe` or `Prisme-Ventilation.exe` running. Even a check needs access to the closed executable.
3. Back up [local settings](PRIVACY.md), including any `profile.json` beside the old executable. The script backs up the executable only. [Snapshots](SNAPSHOTS.md) cover selected settings, not the entire folder.

### Upgrading an existing installation

The 0.8.2 update and rollback were tested in isolated folders. Use the same 0.8.2 ZIP for RGB, Cooling and iPhone control. The updater leaves the cooling task, worker, drivers and settings in place. It does not install the guide or create a task. Keep the extracted folder for the guide and rollback tool. Replacing the desktop does not upgrade the worker or enable [single-fan control](COOLING.md#supervised-single-fan). A valid `iphone-origin.txt` beside the installed executable can resume [private phone access](README.md#connect-an-iphone) at the next launch. Review that configuration before opening Prisme.

## Check first

Open PowerShell 7.2 or later on Windows 11 in the folder containing the `tools` directory. Keep the same shell open for the following steps. Use a full local path such as `C:\Releases\Prisme\Prisme.exe`. For an existing installation, check the current hash against your previous build or release record.

```powershell
$tool = '.\tools\update-local.ps1'
$target = Join-Path $env:LOCALAPPDATA 'Programs\Prisme\Prisme.exe'
$new = Read-Host 'Expected SHA-256 of the new Prisme.exe'
$update = @{ Source = Read-Host 'Full path to the new Prisme.exe'; Sha256 = $new }
if (Test-Path -LiteralPath $target) {
    Get-FileHash -LiteralPath $target -Algorithm SHA256
    $old = Read-Host 'Expected SHA-256 of the installed Prisme.exe'
    $update.ExpectedInstalledSha256 = $old
}
& $tool @update
```

Look for **Check** and verify the target, hash and proposed backup path. Keep both hashes for rollback. A check creates no backup or installation directory. If the file is busy, a hash differs or a path is rejected, stop. Use ordinary local folders without junctions, symbolic links or hard-linked files. Do not replace an unexpected backup or run another updater at the same time.

## Apply the checked change

Only after a successful check, run:

```powershell
& $tool @update -Apply
```

Expect **Installed** on first use or **Updated** on replacement. The script saves or verifies the previous executable as `Prisme.<old SHA-256>.bak` beside the target. It checks the staged file before renaming it and reads back the installed file. If interrupted, verify which hash is installed before proceeding. Keep the backups.

```powershell
& $target --version | ConvertFrom-Json
```

When ready to resume, open the installed copy and check your layout and output selection before syncing again.

## Restore a previous executable

Close Prisme again. Set `$old` to the saved digest you want back and `$new` to the digest currently installed. Do not pass a source path. The script looks up its own local backup. A first installation has no previous executable to restore.

```powershell
$restore = @{ Rollback = $true; Sha256 = $old; ExpectedInstalledSha256 = $new }
& $tool @restore
```

After **Check**, verify the target and desired hash. Apply only if they match:

```powershell
& $tool @restore -Apply
```

**Restored** means the previous executable is back and the outgoing version has its own backup. Settings remain as they were. If the older version cannot read them, use your separate pre-update copy with Prisme closed.

[Back to the guide](README.md)
