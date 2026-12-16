param(
    [Parameter(Mandatory)][string]$Path,
    [Parameter(Mandatory)][int]$LogicalProcessors
)
$ErrorActionPreference = 'Stop'
function Get-Percentile([double[]]$Values, [int]$Percent) {
    if (!$Values.Count) { throw 'No observations' }
    [array]::Sort($Values)
    if ($Percent -eq 50 -and $Values.Count % 2 -eq 0) {
        return ($Values[$Values.Count / 2 - 1] + $Values[$Values.Count / 2]) / 2
    }
    return $Values[[math]::Ceiling($Values.Count * $Percent / 100) - 1]
}
if ($LogicalProcessors -lt 1) { throw 'Invalid processor count' }
$rows = @(Import-Csv -LiteralPath $Path)
if (!$rows.Count) { throw 'Empty CSV' }
foreach ($group in ($rows | Group-Object build,profile,scenario,interval_ms,seconds,run)) {
    $data = $group.Group
    $first = $data[0]
    $expected = [int]$first.seconds * 1000 / [int]$first.interval_ms
    if ($data.Count + [int]$first.missed_total -ne $expected) { throw 'Incomplete run' }
    $next = 0
    foreach ($row in $data) {
        $next += [int]$row.missed_before
        if ([int]$row.tick -ne $next -or $next -ge $expected -or $row.capacity -ne 'pass' -or
            $row.rows -ne '10000' -or $row.cpu_matches -ne '2' -or $row.ram_matches -ne '4990' -or
            $row.missed_total -ne $first.missed_total) { throw "Invalid sample $next" }
        $next++
    }
    $total = foreach ($row in $data) {
        ([double]$row.generate_ns + [double]$row.sort_ns + [double]$row.filter_ns) / 1e6
    }
    [pscustomobject]@{
        Run = $group.Name
        Samples = $data.Count
        Missed = [int]$first.missed_total
        MedianMs = Get-Percentile $total 50
        P95Ms = Get-Percentile $total 95
        SortP95Ms = (Get-Percentile $data.sort_ns 95) / 1e6
        FilterP95Ms = (Get-Percentile $data.filter_ns 95) / 1e6
        GenerateP95Ms = (Get-Percentile $data.generate_ns 95) / 1e6
    }
}
$base = Join-Path (Split-Path -Parent (Resolve-Path -LiteralPath $Path).Path) ([IO.Path]::GetFileNameWithoutExtension($Path))
$resources = @(Import-Csv -LiteralPath "$base-resources.csv")
if ($resources.Count -lt 2) { throw 'Insufficient resource samples' }
$interval, $count, $processorTime, $lifetime = (Get-Content -LiteralPath "$base-run.txt") -split ' '
if ($resources.Count -ne [int]$count -or $interval -ne $rows[0].interval_ms) { throw 'Mismatched resource log' }
$elapsed = [timespan]::Parse($lifetime, [cultureinfo]::InvariantCulture).TotalMilliseconds
$cpuMs = [double]::Parse($processorTime, [cultureinfo]::InvariantCulture)
if ($elapsed -le 0 -or $cpuMs -lt 0) { throw 'Invalid resource window' }
$cpu = 100 * $cpuMs / $elapsed / $LogicalProcessors
$memory = Get-Percentile $resources.privateBytes 95
[pscustomobject]@{
    ResourceSamples = $resources.Count
    WindowMs = $elapsed
    ProcessesMedian = Get-Percentile $resources.processes 50
    CpuPercent = if ($cpuMs -gt 0) { $cpu }
    CpuDeltaPoints = if ($cpuMs -gt 0) { $cpu - 0.1 }
    CpuCounterMs = $cpuMs
    PrivateP95Bytes = $memory
    PrivateDeltaBytes = $memory - 30000000
}
