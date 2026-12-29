# Check formatting, run Clippy and tests, then build target\release\prisme.exe.
# Usage: pwsh tools/build.ps1 [-Offline]
# Windows 11 x64, PowerShell 7 and MSVC tools. No global installation.
param([switch]$Offline)
$ErrorActionPreference='Stop'
$beforePath=$env:Path
$beforeCargo=$env:CARGO_HOME
$beforeJobs=$env:CARGO_BUILD_JOBS
$beforeFlags=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath (Split-Path $PSScriptRoot -Parent)
try {
    if (Test-Path -LiteralPath '.local\rust\bin\rustc.exe'){
        $env:Path="$PWD\.local\rust\bin;$beforePath"
        if (!$beforeCargo) {$env:CARGO_HOME="$PWD\.local\cargo"}
    }
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue)) {throw 'Rust x64 MSVC is required to rebuild Prisme.'}
    $env:CARGO_BUILD_JOBS='4'
    $extra=@('--locked')
    if($Offline){$extra+='--offline'}
    cargo fmt --check
    if($LASTEXITCODE){throw 'Rust formatting check failed.'}
    cargo clippy --all-targets @extra -- -D warnings
    if($LASTEXITCODE){throw 'Clippy failed.'}
    cargo test @extra
    if($LASTEXITCODE){throw 'Tests failed.'}
    # Some libraries embed source paths in diagnostics. Keep the Windows
    # account name out of the binary.
    $flags = @()
    if ($beforeFlags) { $flags += $beforeFlags.Split([char]31) }
    elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS.Trim() -split '\s+' }
    $registry = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags += "--remap-path-prefix=$HOME=/home"
    $flags += "--remap-path-prefix=$PWD=/prisme"
    $flags += "--remap-path-prefix=$registry=/cargo"
    $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]31
    cargo build --release @extra
    if($LASTEXITCODE){throw 'Build failed.'}
    Get-FileHash -LiteralPath '.\target\release\prisme.exe' -Algorithm SHA256
} finally {
    $env:Path=$beforePath
    $env:CARGO_HOME=$beforeCargo
    $env:CARGO_BUILD_JOBS=$beforeJobs
    $env:CARGO_ENCODED_RUSTFLAGS=$beforeFlags
    Pop-Location
}
