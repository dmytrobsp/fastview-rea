# cleanup.ps1: stop every CASTOR (ours) and the original program (its process name is the executable's) and stuck keys.ps1 runs.
$names = 'castor', 'FastView'
Get-Process $names -ErrorAction SilentlyContinue | Stop-Process -Force
Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -like '*keys.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
"left: " + (Get-Process $names -ErrorAction SilentlyContinue | Measure-Object).Count
