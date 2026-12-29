# Build the optional Windows first-run guide, bound to one studio executable.
[CmdletBinding(DefaultParameterSetName='Build')]
param(
    [Parameter(Mandatory, ParameterSetName='Build')][string]$Prisme,
    [Parameter(Mandatory, ParameterSetName='Build')][string]$Output,
    [Parameter(Mandatory, ParameterSetName='Test')][switch]$Test
)
$ErrorActionPreference = 'Stop'
$temp = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
try {
    $mode = @('/target:winexe')
    if ($Test) {
        $Prisme = "$temp\Prisme.exe"
        Set-Content -LiteralPath $Prisme -Value 'fixture'
        $Output = "$temp\test.exe"
        $mode = '/target:exe', '/main:FirstRunTest', "$PSScriptRoot\tests\test_first_run.cs"
    }
    $Output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
    if (Test-Path -LiteralPath $Output) { throw 'Choose a new output file.' }
    $sha = (Get-FileHash -LiteralPath $Prisme -Algorithm SHA256).Hash
    $constants = foreach ($line in Get-Content "$PSScriptRoot\prepare_openrgb.py") {
        if ($line -cmatch '^(URL|SHA256|FILTRE_SHA256|PREFIXE) = ("[^"]+")$') {
            "internal const string $line;"
        }
    }
    "static class Inputs { internal const string Studio = ""$sha""; $constants }" |
        Set-Content "$temp\Inputs.cs" -Encoding utf8
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /codepage:65001 /platform:x64 /optimize+ `
        /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll "/out:$temp\guide.exe" `
        "/resource:$PSScriptRoot\..\locales\start.txt,start.txt" @mode "$temp\Inputs.cs" "$PSScriptRoot\first-run.cs"
    if ($LASTEXITCODE) { throw 'Build failed.' }
    [IO.File]::Move("$temp\guide.exe", $Output)
    if ($Test) {
        & $Output
        if ($LASTEXITCODE) { throw 'First-run test failed.' }
    }
} finally {
    Remove-Item -LiteralPath $temp.FullName -Recurse -Force
}
