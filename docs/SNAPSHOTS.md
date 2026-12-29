# Local snapshots

Open **Settings → Local data → Snapshots**. **Save** captures the supported files already saved to disk. Save your studio edits in their own editor first. Select a snapshot to see the UTC creation time and the proposed file changes. **Refresh** reads the current settings again. No light, fan, macro or device command is sent.

**Remove** asks for confirmation and moves one verified snapshot to the local `snapshot-trash` folder. **Undo removal** brings back the most recently removed snapshot while this page remains open. It uses a free slot and never overwrites a newer snapshot. Older removals stay in the trash until you manage them yourself. With Prisme closed, you can copy one back to an unused `snapshot-NN.dpapi` name in the same settings folder, choosing two digits from 01 through 16. Never replace an occupied slot. If a file is unreadable or incompatible, it remains in place and counts against the 16 slots.

## Review and restore

Use PowerShell in the directory containing `Prisme.exe`. Restore requires all instances of Prisme using the same data to be closed, including the tray window. A conflicting lock immediately returns an error. The UI shows the restore command when changes are pending. The CLI offers the same review.

```powershell
.\Prisme.exe --list-snapshots
.\Prisme.exe --inspect-snapshot 1
```

Check the slot, time, number of changes and each file. `present` means the file already exists on disk. `changed` means it will be added or replaced. When `needs_free_slot` is true, keep one slot available for the protective copy. Copy the 16-character `code` from your review into the following command. The code is tied to the encrypted snapshot and the current recoverable files. Review again after any change.

```powershell
.\Prisme.exe --restore-snapshot 1 --confirm CODE
```

- To save from the CLI, close Prisme and run `.\Prisme.exe --create-snapshot`. Listing and inspection are read-only.
- A restore that changes an existing configuration first saves a protective snapshot. Keep one slot free. On success, `previous` gives that slot, or `null` if the previous set was empty or no changes were needed.
- A restore replaces complete files, including all slots in a collection. An absent file in the snapshot leaves its current counterpart in place. All restored rules and any retained rules are disabled. Restoring a previous snapshot applies the same merge rules and can leave files added by a subsequent restore.
- Formatting and default values can change during validation. Changes include normalization, even when the visible values are identical. The next launch uses the saved preview preferences. Outputs and macro execution still require explicit activation.
- The CLI reports fixed filenames, counts, UTC Unix timestamps in seconds and review codes. It does not print profile values, labels or absolute paths.

## What a snapshot can contain

Prisme reads a closed list of files in `%LOCALAPPDATA%\Prisme`. The version 1 envelope is limited to 48 MiB before encryption. Each destination and its size limit are defined by Prisme.

| Files | Contents | Maximum per file |
| --- | --- | --- |
| `collections.json` | Saved profiles, scenes, startup preview, profile layouts and playlist exclusions | 4 MiB |
| `plans.json` | Saved layouts | 256 KiB |
| `macros.json` | Validated layers and rules with execution disabled | 4 MiB |
| `langue.txt` | Supported UI language | 16 bytes |
| `favoris.json`, `favoris-signalrgb.json` | Built-in favorites and imported favorite exclusions | 16 KiB |
| `signalrgb.json` | Validated working copy of the lighting import | 2 MiB |
| `signalrgb-copy-01.json` through `signalrgb-copy-16.json` | Validated named copies | 2 MiB + 256 bytes |

Invalid current files stop capture and restoration. Unsupported formats, unknown versions, oversized files, broken rule references and media-control macros are rejected. Missing optional files are allowed. Existing SignalRGB copies are decoded and filtered. Permission history, launch flags, conflict overrides and audio activation preferences are stripped. Lighting layout, controller configuration and reference data can remain. No live SignalRGB read is needed.

The separate `profile.json` beside the executable, local hardware and account credentials, fan profile archives, device ownership, capture permissions, local API activation, standalone exports and external media files are excluded. Names you assigned to scenes, layouts or rules and executable basenames used by application triggers can be present in the protected data. Do not put secrets in labels.

Snapshot files and recovery journals use Windows DPAPI for the current user. Keep them private. Recovery depends on that Windows profile and its keys. These files are unsuitable for transferring profiles to another user or for recovery after losing the Windows account. Prisme only accepts fixed local paths and rejects redirected folders and file links implemented with reparse points.

## Interrupted operations

Prisme prepares replacement files, retains each original under a temporary name, verifies the installed contents and then marks the transaction committed. On failure before commit, it attempts to restore the exact old files and remove additions. This rollback preserves even the original macro settings. A completed restore always disables restored rules.

The encrypted recovery journal records fingerprints of the Windows file identities for the journal itself, the originals and the reserved replacement files. Before moving or deleting a file during recovery, Prisme checks the content and file identity through the same exclusive handle. A different file with identical contents is left untouched. If a conflict blocks one file, Prisme can recover the other files and keeps the journal for the next attempt. The operation requires a local volume supporting Windows file IDs. Multiple hard links and older recovery journals without identity checks are rejected.

If an interrupted operation leaves a recovery journal, close Prisme and run the following command.

```powershell
.\Prisme.exe --recover-snapshot --confirm
```

Before commit this reverts the interrupted restore. After commit it finishes cleanup. Recovery can resume after another interruption. Do not edit or remove the journal, staged files or retained originals. If a file was changed externally, is inaccessible or the journal is damaged, recovery can stop and keep the studio locked. Preserve the entire folder before seeking assistance. Temporary files in the settings folder can contain ordinary application data, just like the originals. Process interruption tests cover both sides of commit. Disk failure, loss of DPAPI keys and an operating system crash with unflushed filesystem metadata can still require an independent backup.
