param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9_-]+$')][string]$ProfileId,
    [Parameter(Mandatory)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$hash = (Get-FileHash -LiteralPath $exe).Hash
$directory = New-Item -ItemType Directory -Path $OutputDirectory
$machine = Get-CimInstance Win32_ComputerSystem
@{
    profile = $ProfileId
    build = $hash
    os = Get-CimInstance Win32_OperatingSystem | Select-Object Caption, BuildNumber
    cpu = (Get-CimInstance Win32_Processor).Name
    threads = $machine.NumberOfLogicalProcessors
    memory = (Get-CimInstance Win32_PhysicalMemory | Measure-Object Capacity -Sum).Sum
    video = Get-CimInstance Win32_VideoController | Select-Object Name, CurrentHorizontalResolution, CurrentVerticalResolution, CurrentRefreshRate
    storage = Get-PhysicalDisk | Select-Object FriendlyName, MediaType, BusType
} | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $directory 'machine.json')
foreach ($ms in 100, 1000) {
    $file = Join-Path $directory "synthetic-$ms"
    $p = Start-Process -FilePath $exe -WindowStyle Hidden -ArgumentList "--measure $hash $ProfileId $ms 60 1" -RedirectStandardOutput "$file.csv" -PassThru
    $samples = while (!$p.HasExited) {
        $mem = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
        $p.Refresh()
        if ($null -ne $mem -and !$p.HasExited) {
            [pscustomobject]@{
                time = (Get-Date).ToString('o')
                privateBytes = $mem.WorkingSetPrivate
                cpuMs = $p.TotalProcessorTime.TotalMilliseconds
                processes = (Get-Process).Count
            }
        }
        Start-Sleep -Milliseconds 900
    }
    $p.WaitForExit()
    $samples | Export-Csv "$file-resources.csv" -NoTypeInformation
    if ($p.ExitCode -ne 0) { throw "Benchmark exit $($p.ExitCode)" }
    "$ms $($samples.Count) $($p.TotalProcessorTime.TotalMilliseconds) $($p.ExitTime-$p.StartTime)" | Set-Content "$file-run.txt"
    & "$PSScriptRoot/summarize.ps1" "$file.csv" $machine.NumberOfLogicalProcessors | ConvertTo-Json | Tee-Object "$file-summary.json"
}
