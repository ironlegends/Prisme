#Requires -Version 7.2
# Replace the installed Prisme or roll back after verifying hashes.
# See docs/UPDATE.md. Without -Apply, only verify.
# Windows only. Check by default. No process launch, download or elevation.
[CmdletBinding()]
param(
    [string]$Source,
    [string]$Sha256,
    [string]$ExpectedInstalledSha256,
    [switch]$Rollback,
    [switch]$Apply
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-PrismePath([string]$Path) {
    # Reject special namespaces, relative paths and streams before any filesystem lookup.
    if ($Path -cnotmatch '\A[A-Za-z]:\\[^\\]' -or $Path.Substring(3) -match '[:/<>"|?*\x00-\x1F]') {
        throw 'Use a fully qualified path on a fixed local drive.'
    }
    foreach ($part in $Path.Substring(3).Split('\')) {
        if (-not $part -or $part -match '[ .]$' -or
            $part.Split('.')[0].TrimEnd() -match '^(CON|AUX|PRN|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[0-9¹²³])$') {
            throw 'Invalid or reserved path component.'
        }
    }
    if ([IO.DriveInfo]::new($Path.Substring(0, 3)).DriveType -ne [IO.DriveType]::Fixed) {
        throw 'A fixed local drive is required.'
    }
}

if (-not $IsWindows) { throw 'Windows is required.' }
$pattern = '\A[0-9a-fA-F]{64}\z'
$expected = $PSBoundParameters.ContainsKey('ExpectedInstalledSha256')
if ($Sha256 -cnotmatch $pattern -or ($expected -and $ExpectedInstalledSha256 -cnotmatch $pattern)) {
    throw 'Supply the expected SHA-256 as exactly 64 hexadecimal digits.'
}
$Sha256 = $Sha256.ToUpperInvariant()
$ExpectedInstalledSha256 = $ExpectedInstalledSha256.ToUpperInvariant()
$local = $env:LOCALAPPDATA
Assert-PrismePath $local
$folder = [IO.Path]::Combine($local, 'Programs', 'Prisme')
$target = [IO.Path]::Combine($folder, 'Prisme.exe')
if ($Rollback) {
    if ($PSBoundParameters.ContainsKey('Source') -or -not $expected) {
        throw 'Rollback requires both hashes and reads the local backup automatically.'
    }
    $Source = [IO.Path]::Combine($folder, "Prisme.$Sha256.bak")
} else {
    Assert-PrismePath $Source
    if ([IO.Path]::GetFileName($Source) -ne 'Prisme.exe' -or $Source -eq $target) {
        throw 'Choose a separate local Prisme.exe file.'
    }
}

# Open each path component without following reparse points. Retain directory
# handles through publication and check the link count on each opened file.
if (-not ('PrismeOfflineUpdateV1' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class PrismeOfflineUpdateV1 {
    [StructLayout(LayoutKind.Sequential)]
    struct FileInfo {
        public uint Attributes;
        public System.Runtime.InteropServices.ComTypes.FILETIME Created, Accessed, Written;
        public uint Volume, SizeHigh, SizeLow, Links, IndexHigh, IndexLow;
    }

    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern SafeFileHandle CreateFileW(string name, uint access, FileShare share,
        IntPtr security, FileMode mode, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool GetFileInformationByHandle(SafeFileHandle file, out FileInfo info);

    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool SetFileInformationByHandle(SafeFileHandle file, int infoClass,
        byte[] buffer, uint size);

    public static FileStream Stage(string path) {
        // GENERIC_READ | GENERIC_WRITE | DELETE. Rename the verified handle itself.
        var file = CreateFileW(path, 0xc0010000u, FileShare.None, IntPtr.Zero,
                               FileMode.CreateNew, 0x00200000, IntPtr.Zero);
        if (file.IsInvalid) {
            int error = Marshal.GetLastWin32Error();
            file.Dispose();
            throw new Win32Exception(error);
        }
        try { return new FileStream(file, FileAccess.ReadWrite); }
        catch { file.Dispose(); throw; }
    }

    static void VerifyTarget(string path, FileStream current) {
        // Keep the checked handle open. A second attributes-only handle confirms
        // that the directory entry still identifies the same single-link file.
        using var named = CreateFileW(path, 0x80, FileShare.ReadWrite | FileShare.Delete,
                                     IntPtr.Zero, FileMode.Open, 0x02200000, IntPtr.Zero);
        if (named.IsInvalid || !GetFileInformationByHandle(named, out var found) ||
            !GetFileInformationByHandle(current.SafeFileHandle, out var original))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        if (found.Links != 1 || (found.Attributes & 0x410) != 0 ||
            found.Volume != original.Volume || found.IndexHigh != original.IndexHigh ||
            found.IndexLow != original.IndexLow)
            throw new IOException("The installed file changed during staging.");
    }

    public static void Publish(FileStream file, string path, FileStream current) {
        // FILE_RENAME_INFO: flags, aligned null root handle, byte length, UTF-16 path.
        // POSIX semantics let us retain the checked old image handle during replacement.
        byte[] name = System.Text.Encoding.Unicode.GetBytes(path);
        int offset = 2 * IntPtr.Size;
        byte[] info = new byte[offset + 4 + name.Length + 2];
        info[0] = current != null ? (byte)3 : (byte)0;
        BitConverter.GetBytes(name.Length).CopyTo(info, offset);
        name.CopyTo(info, offset + 4);
        if (current != null) VerifyTarget(path, current);
        if (!SetFileInformationByHandle(file.SafeFileHandle, 22, info, (uint)info.Length))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        // A PowerShell interruption after this call must never discard a published file.
        file.Dispose();
    }

    public static void Discard(FileStream file) {
        if (!SetFileInformationByHandle(file.SafeFileHandle, 4, new byte[] {1,0,0,0}, 4))
            throw new Win32Exception(Marshal.GetLastWin32Error());
    }

    static SafeFileHandle Open(string path, bool directory, bool current) {
        // GENERIC_READ | GENERIC_WRITE for the installed file refuses an image in use.
        uint access = current ? 0xc0000000u : 0x80000000u;
        // The rename itself needs write access to its parent directory. Keep a
        // data handle there and deny DELETE, so the folder cannot be renamed.
        var share = current ? FileShare.Delete : directory ? FileShare.ReadWrite : FileShare.Read;
        // FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS
        var file = CreateFileW(path, access, share, IntPtr.Zero, FileMode.Open, 0x02200000, IntPtr.Zero);
        if (file.IsInvalid) {
            int error = Marshal.GetLastWin32Error();
            file.Dispose();
            if (error == 2 || error == 3) return null;
            throw new Win32Exception(error, "Cannot access a local path. Close Prisme and check permissions.");
        }
        try {
            if (!GetFileInformationByHandle(file, out var info))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            if ((info.Attributes & 0x400) != 0 || ((info.Attributes & 0x10) != 0) != directory ||
                (!directory && info.Links != 1))
                throw new IOException("Unexpected path type, reparse point or multiple file links.");
            return file;
        } catch { file.Dispose(); throw; }
    }

    public static SafeFileHandle DirectoryHandle(string path) => Open(path, true, false);
    public static FileStream ReadFile(string path, bool current) {
        var file = Open(path, false, current);
        if (file == null) return null;
        try { return new FileStream(file, FileAccess.Read); }
        catch { file.Dispose(); throw; }
    }
}
'@
}

function Protect-PrismeFolder([string]$Path, [switch]$Optional, [switch]$Create) {
    $here = $Path.Substring(0, 3)
    foreach ($part in @('') + $Path.Substring(3).Split('\')) {
        if ($part) { $here = [IO.Path]::Combine($here, $part) }
        $handle = [PrismeOfflineUpdateV1]::DirectoryHandle($here)
        if (-not $handle -and $Create) {
            $null = [IO.Directory]::CreateDirectory($here)
            $handle = [PrismeOfflineUpdateV1]::DirectoryHandle($here)
        }
        if (-not $handle) {
            if ($Optional) { return $false }
            throw 'A required local directory is missing.'
        }
        $held.Push($handle)
    }
    return $true
}

function Assert-PrismeDigest([IO.FileStream]$Stream, [string]$Hash) {
    if (-not $Stream -or $Stream.Length -eq 0) { throw 'Missing or empty file.' }
    $Stream.Position = 0
    $algorithm = [Security.Cryptography.SHA256]::Create()
    try { $actual = [Convert]::ToHexString($algorithm.ComputeHash($Stream)) }
    finally { $algorithm.Dispose() }
    if ($actual -cne $Hash) { throw 'SHA-256 mismatch. Check the source, installed file and backup.' }
    $Stream.Position = 0
}

function Publish-PrismeFile([IO.FileStream]$InputStream, [string]$Path, [string]$Hash, [IO.FileStream]$Existing) {
    $stage = [IO.Path]::Combine($folder, '.prisme-' + [guid]::NewGuid().ToString('N') + '.tmp')
    $stream = [PrismeOfflineUpdateV1]::Stage($stage)
    try {
        $InputStream.Position = 0
        $InputStream.CopyTo($stream)
        $stream.Flush($true)
        Assert-PrismeDigest $stream $Hash
        # Same directory and volume. Only a verified installed binary can be replaced.
        [PrismeOfflineUpdateV1]::Publish($stream, $Path, $Existing)
    } finally {
        try {
            if ($stream.CanRead) { [PrismeOfflineUpdateV1]::Discard($stream) }
        } finally { $stream.Dispose() }
    }
}

$held = [Collections.Generic.Stack[IDisposable]]::new()
try {
    $null = Protect-PrismeFolder $local
    $null = Protect-PrismeFolder ([IO.Path]::GetDirectoryName($Source))
    $candidate = [PrismeOfflineUpdateV1]::ReadFile($Source, $false)
    if ($candidate) { $held.Push($candidate) }
    Assert-PrismeDigest $candidate $Sha256

    $exists = Protect-PrismeFolder $folder -Optional
    $current = $null
    $backup = $null
    $saved = $null
    if ($exists) {
        $current = [PrismeOfflineUpdateV1]::ReadFile($target, $true)
        if ($current) { $held.Push($current) }
    }
    if ($current) {
        if (-not $expected) { throw 'Existing installation requires -ExpectedInstalledSha256.' }
        Assert-PrismeDigest $current $ExpectedInstalledSha256
        if ($Sha256 -eq $ExpectedInstalledSha256) { throw 'This version is already installed.' }
        $backup = [IO.Path]::Combine($folder, "Prisme.$ExpectedInstalledSha256.bak")
        $saved = [PrismeOfflineUpdateV1]::ReadFile($backup, $false)
        if ($saved) {
            $held.Push($saved)
            Assert-PrismeDigest $saved $ExpectedInstalledSha256
        }
    } elseif ($expected) {
        throw 'Expected an installed Prisme.exe but found none.'
    }

    $mode = 'Check'
    if ($Apply) {
        if (-not $exists) { $null = Protect-PrismeFolder $folder -Create }
        if ($current -and -not $saved) {
            Publish-PrismeFile $current $backup $ExpectedInstalledSha256 $null
            $saved = [PrismeOfflineUpdateV1]::ReadFile($backup, $false)
            if ($saved) { $held.Push($saved) }
            Assert-PrismeDigest $saved $ExpectedInstalledSha256
        }
        Publish-PrismeFile $candidate $target $Sha256 $current
        $installed = [PrismeOfflineUpdateV1]::ReadFile($target, $false)
        if ($installed) { $held.Push($installed) }
        Assert-PrismeDigest $installed $Sha256
        $mode = if ($Rollback) { 'Restored' } elseif ($current) { 'Updated' } else { 'Installed' }
    }
    [pscustomobject]@{ Mode = $mode; Target = $target; Sha256 = $Sha256; Backup = $backup }
} finally {
    while ($held.Count) { $held.Pop().Dispose() }
}
