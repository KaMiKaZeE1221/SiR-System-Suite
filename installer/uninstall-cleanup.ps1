param([Parameter(Mandatory = $true)][string]$InstallDir)

# Run elevated by the uninstaller. Removes only what this SiR System Suite install created;
# the separately installed System Monitor, Task Manager and Latency Monitor are left alone.
$exe = Join-Path $InstallDir 'sir-system-suite.exe'

# Stop this install's packet engine and sensor collector (never another app's copies).
foreach ($name in @('PulseNetworkEngine', 'SiR.SensorHost', 'SiR.Watchdog', 'PresentMon')) {
  Get-Process -Name $name -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) } |
    Stop-Process -Force -ErrorAction SilentlyContinue
}

# Windows Task Manager replacement (Image File Execution Options debugger) pointing at this copy.
$key = 'Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe'
$value = [string](Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).Debugger
if ($value -like '*--task-manager-replacement*' -and $value -like "*$exe*") {
  Remove-ItemProperty -LiteralPath $key -Name 'Debugger' -Force -ErrorAction SilentlyContinue
}

# Network Control's firewall rules and QoS policies.
Get-NetFirewallRule -Group 'SiR Suite Network Control' -ErrorAction SilentlyContinue | Remove-NetFirewallRule -ErrorAction SilentlyContinue
Get-NetQosPolicy -ErrorAction SilentlyContinue | Where-Object Name -Like 'SuiteNet-*' | Remove-NetQosPolicy -Confirm:$false -ErrorAction SilentlyContinue

# WinDivert driver service loaded from this install folder.
$driverPath = Join-Path $InstallDir 'network-engine\WinDivert64.sys'
$driver = Get-CimInstance Win32_SystemDriver -Filter "Name='WinDivert'" -ErrorAction SilentlyContinue
if ($driver -and ([string]$driver.PathName).EndsWith($driverPath, [StringComparison]::OrdinalIgnoreCase)) {
  & sc.exe stop WinDivert | Out-Null
  Start-Sleep -Milliseconds 500
  & sc.exe delete WinDivert | Out-Null
}

# Scheduled task that starts the packet engine without a prompt.
Unregister-ScheduledTask -TaskPath '\SiR System Suite\' -TaskName 'Network Engine' -Confirm:$false -ErrorAction SilentlyContinue
try {
  $service = New-Object -ComObject 'Schedule.Service'
  $service.Connect()
  $folder = $service.GetFolder('\SiR System Suite')
  if ($folder.GetTasks(1).Count -eq 0) { $service.GetFolder('\').DeleteFolder('SiR System Suite', 0) }
} catch { }
