# fadedcraft on Windows + WSL2: let players on the home network join.
#
# WSL2 sits behind its own NAT, so a game port published inside WSL is reachable
# from Windows itself (WSL forwards it to 127.0.0.1) but not from other machines on
# the network. this forwards each game port from this PC's home-network address to
# 127.0.0.1, opens those ports in the firewall for the local network only, and writes
# the address to C:\ProgramData\fadedcraft\lan-address so fadedcraft can show it.
#
# idempotent: run it at startup and every 30 minutes (install it with -Install),
# so a new DHCP address is picked up. -Uninstall removes the task, the forwards,
# the firewall rule and the address file (fadedcraft moved to another machine).
# needs an elevated shell.

param(
    [int]$FirstPort = 25565,
    [int]$Count = 20,
    [switch]$Install,
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$lastPort = $FirstPort + $Count - 1
$stateDirectory = 'C:\ProgramData\fadedcraft'
$ruleName = 'fadedcraft game ports (local network)'

if ($Uninstall) {
    Unregister-ScheduledTask -TaskName 'fadedcraft LAN forward' -Confirm:$false -ErrorAction SilentlyContinue
    $existing = netsh interface portproxy show v4tov4 | Select-String '^\s*(\S+)\s+(\d+)\s+(\S+)\s+(\d+)' | ForEach-Object { $_.Matches[0] }
    foreach ($rule in $existing) {
        $port = [int]$rule.Groups[2].Value
        if ($port -ge $FirstPort -and $port -le $lastPort) {
            netsh interface portproxy delete v4tov4 listenaddress=$($rule.Groups[1].Value) listenport=$port | Out-Null
        }
    }
    Remove-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue
    Remove-Item -Force -ErrorAction SilentlyContinue "$stateDirectory\lan-address", "$stateDirectory\windows-lan.ps1"
    Write-Output 'removed the fadedcraft LAN forward'
    return
}

if ($Install) {
    New-Item -ItemType Directory -Force -Path $stateDirectory | Out-Null
    Copy-Item -Force $PSCommandPath "$stateDirectory\windows-lan.ps1"
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File `"$stateDirectory\windows-lan.ps1`" -FirstPort $FirstPort -Count $Count"
    $atStartup = New-ScheduledTaskTrigger -AtStartup
    $everyHalfHour = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 30)
    $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    Register-ScheduledTask -TaskName 'fadedcraft LAN forward' -Action $action -Trigger @($atStartup, $everyHalfHour) -Principal $principal -Force | Out-Null
    Write-Output 'installed scheduled task "fadedcraft LAN forward"'
}

# the address other machines on the home network reach this PC at
$lan = Get-NetIPAddress -AddressFamily IPv4 -AddressState Preferred |
    Where-Object { $_.InterfaceAlias -notmatch 'vEthernet|Loopback|Tailscale|WSL' -and $_.PrefixOrigin -in @('Dhcp', 'Manual') } |
    Sort-Object -Property InterfaceMetric |
    Select-Object -First 1 -ExpandProperty IPAddress
if (-not $lan) { throw 'no home-network IPv4 address found' }

# drop forwards for these ports that point from an old address, then forward from the current one
$existing = netsh interface portproxy show v4tov4 | Select-String '^\s*(\S+)\s+(\d+)\s+(\S+)\s+(\d+)' | ForEach-Object { $_.Matches[0] }
foreach ($rule in $existing) {
    $address = $rule.Groups[1].Value
    $port = [int]$rule.Groups[2].Value
    if ($port -ge $FirstPort -and $port -le $lastPort -and $address -ne $lan) {
        netsh interface portproxy delete v4tov4 listenaddress=$address listenport=$port | Out-Null
    }
}
foreach ($port in $FirstPort..$lastPort) {
    netsh interface portproxy add v4tov4 listenaddress=$lan listenport=$port connectaddress=127.0.0.1 connectport=$port | Out-Null
}

if (-not (Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName $ruleName -Direction Inbound -Protocol TCP -LocalPort "$FirstPort-$lastPort" -RemoteAddress LocalSubnet -Action Allow -Profile Any | Out-Null
}

New-Item -ItemType Directory -Force -Path $stateDirectory | Out-Null
Set-Content -Path "$stateDirectory\lan-address" -Value $lan -NoNewline -Encoding ascii
Write-Output "forwarding ${lan}:$FirstPort-$lastPort to WSL"
