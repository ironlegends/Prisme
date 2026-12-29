# Checks the phone's private route on this PC.
# Usage: pwsh tools/mobile-studio-preflight.ps1 [-Expected Absent|DeviceOnly]. Exit code 2 on state mismatch.
# Read-only preflight. Never emits device identifiers, a policy document, or commands to apply it.
[CmdletBinding()]
param([ValidateSet('Absent','DeviceOnly')][string]$Expected='Absent')
$ErrorActionPreference='Stop'
$port=10443
$cli=Join-Path $env:ProgramFiles 'Tailscale\tailscale.exe'
$version=@(& $cli version 2>$null)
if ($LASTEXITCODE -or $version[0] -ne '1.106.4') { throw 'Local filter format not qualified for this Tailscale version.' }

function Read-LocalJson([string[]]$Command) {
    $lines=& $cli @Command 2>$null
    if ($LASTEXITCODE) { throw 'Local Tailscale receipt unavailable.' }
    try { return ,(ConvertFrom-Json -InputObject ($lines -join [Environment]::NewLine) -AsHashtable -NoEnumerate) }
    catch { throw 'Unrecognized local Tailscale receipt.' }
}
function Get-OneIPv4($Addresses) {
    $values=@(foreach ($address in $Addresses) {
        $parsed=$null
        if ([Net.IPAddress]::TryParse($address,[ref]$parsed) -and
            $parsed.AddressFamily -eq [Net.Sockets.AddressFamily]::InterNetwork) { $parsed.ToString() }
    })
    if ($values.Count -ne 1) { throw 'A single IPv4 is required on each device.' }
    return $values[0]
}
function Test-PilotScope($Rules,[string]$Phone,[string]$Pc) {
    $matches=@(foreach ($rule in $Rules) {
        if ($rule -isnot [System.Collections.IDictionary] -or !$rule.Contains('Dsts')) { throw 'Unrecognized compiled rule.' }
        foreach ($dest in $rule.Dsts) {
            if (!$dest.Net -or $dest.Ports.First -isnot [ValueType] -or $dest.Ports.Last -isnot [ValueType]) {
                throw 'Unrecognized compiled destination.'
            }
            if ($dest.Ports.First -le $port -and $dest.Ports.Last -ge $port) {
                @($rule.IPProto).Count -eq 1 -and $rule.IPProto[0] -eq 6 -and !$rule.SrcCaps -and
                    @($rule.Srcs).Count -eq 1 -and $rule.Srcs[0] -in @($Phone,"$Phone/32") -and
                    $dest.Net -in @($Pc,"$Pc/32") -and $dest.Ports.First -eq $port -and $dest.Ports.Last -eq $port
            }
        }
    })
    if (!$matches.Count) { return 'Absent' }
    if ($matches.Count -eq 1 -and $matches[0]) { return 'DeviceOnly' }
    return 'OtherOrBroader'
}

function Test-ReservedPort($Config) {
    if ($Config -isnot [System.Collections.IDictionary]) { throw 'Unrecognized Serve/Funnel receipt.' }
    if ($port.ToString() -in $Config.TCP.Keys -or
        @($Config.Web.Keys | Where-Object { $_ -like "*:$port" }).Count -gt 0 -or
        @($Config.AllowFunnel.Keys | Where-Object { $_ -like "*:$port" -and $Config.AllowFunnel[$_] }).Count -gt 0) { return $true }
    foreach ($nested in @($Config.Foreground.Values)+@($Config.Services.Values)) {
        if ($null -ne $nested -and (Test-ReservedPort $nested)) { return $true }
    }
    return $false
}

$status=Read-LocalJson @('status','--json')
if ($status.BackendState -ne 'Running' -or !$status.Self.UserID -or !$status.Self.DNSName -or !$status.MagicDNSSuffix -or
    !$status.Self.DNSName.TrimEnd('.').EndsWith('.'+$status.MagicDNSSuffix)) { throw 'Local tailnet identity not verified.' }
$phones=@($status.Peer.Values | Where-Object { $_.OS -eq 'iOS' -and $_.UserID -eq $status.Self.UserID -and !$_.Tags })
if ($phones.Count -ne 1) { throw 'The owner iPhone is ambiguous in the local device list.' }
$iphone=Get-OneIPv4 $phones[0].TailscaleIPs
$pc=Get-OneIPv4 $status.Self.TailscaleIPs
if ($iphone -eq $pc) { throw 'The two device addresses must be distinct.' }
$scope=Test-PilotScope (Read-LocalJson @('debug','localapi','GET','/localapi/v0/debug-packet-filter-matches')) $iphone $pc
$serve=Read-LocalJson @('serve','status','--json')
$funnel=Read-LocalJson @('funnel','status','--json')
$inUse=(Test-ReservedPort $serve) -or (Test-ReservedPort $funnel)
$sockets=@(& netstat.exe -an)
if ($LASTEXITCODE) { throw 'Local socket list unavailable.' }
$inUse=$inUse -or @($sockets | Where-Object { $_ -match "^\s*TCP\s+\S+:$port\s+" }).Count -gt 0
[pscustomobject]@{Port=$port; PortClear=!$inUse; ExpectedScope=$Expected; CompiledScope=$scope; Matches=(!$inUse -and $scope -eq $Expected)}
if ($inUse -or $scope -ne $Expected) { exit 2 }
