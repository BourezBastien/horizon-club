# Horizon Club: what each student's PC needs, once, with an administrator's rights (by hand, or
# through a Group Policy start script). One thing:
#
#   - firewall rules, so other students can join the servers hosted from this PC, and see the
#     worlds opened to the LAN.
#
# Horizon Club puts nothing on a PC's desktop since 0.7.1: students open HorizonClub.exe in the
# club's folder. The shortcut this script wrote before (`Horizon Club.lnk` on the Public desktop)
# is taken away when it is still there.
#
#   powershell -ExecutionPolicy Bypass -File setup-pc.ps1
#
# `-Target` named the stable entry point at the root of the club's share, which that shortcut
# pointed at. It is read no more, and stays so that a command written before still runs.
# The rules let in the hosted servers' ports only (TCP 25565 to 25575 by default: the same
# numbers as `first_port` and `last_port` in club.toml), and the LAN discovery datagrams
# (UDP 4445), from the local network only. A world opened to the LAN from the pause menu takes
# a port Windows picks at random: without a rule for the game's own program, which has a
# different path for every student, other students cannot join it. Hosting from the launcher's
# Servers page has no such limit.
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$Target = '',
    [string]$Name = 'Horizon Club',
    [int]$FirstPort = 25565,
    [int]$LastPort = 25575,
    [int]$DiscoveryPort = 4445
)

$ErrorActionPreference = 'Stop'

$identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object System.Security.Principal.WindowsPrincipal($identity)
$administrators = [System.Security.Principal.WindowsBuiltInRole]::Administrator
if (-not $principal.IsInRole($administrators)) {
    throw 'Run this script as an administrator.'
}
if ($LastPort -lt $FirstPort) {
    throw '-LastPort must not be smaller than -FirstPort.'
}

# The shortcut this script wrote until 0.7.1: taken away, so that no PC of the room keeps one.
$desktop = [Environment]::GetFolderPath('CommonDesktopDirectory')
$link = Join-Path $desktop ($Name + '.lnk')
if ($PSCmdlet.ShouldProcess($link, 'Take the shortcut away') -and (Test-Path -LiteralPath $link)) {
    Remove-Item -LiteralPath $link
}

# One rule per protocol: a port range on TCP for the hosted servers, the fixed UDP port for the
# LAN discovery. Both are replaced, so a changed port range takes effect when this runs again.
# They hold on every kind of network: Windows takes a network it does not know for a public one,
# and rules for the domain and private networks alone let nobody in. The local network alone may
# connect.
$rules = @(
    @{ Name = "$Name - hosted servers"; Protocol = 'TCP'; Port = "$FirstPort-$LastPort" },
    @{ Name = "$Name - LAN discovery"; Protocol = 'UDP'; Port = "$DiscoveryPort" }
)
foreach ($rule in $rules) {
    if (-not $PSCmdlet.ShouldProcess($rule.Name, 'Create the firewall rule')) {
        continue
    }
    Get-NetFirewallRule -DisplayName $rule.Name -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    New-NetFirewallRule `
        -DisplayName $rule.Name `
        -Group $Name `
        -Direction Inbound `
        -Action Allow `
        -Profile Any `
        -Protocol $rule.Protocol `
        -LocalPort $rule.Port `
        -RemoteAddress LocalSubnet | Out-Null
}

Write-Output "Shortcut: none. Horizon Club is opened from the club's folder (HorizonClub.exe)."
Write-Output "Firewall: TCP $FirstPort-$LastPort and UDP $DiscoveryPort, inbound, local network only."
