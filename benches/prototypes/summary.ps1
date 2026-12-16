param([Parameter(Mandatory)][string]$Csv)
$ErrorActionPreference = 'Stop'
$raw = Import-Csv -LiteralPath $Csv
$frames = @($raw | Where-Object phase -eq frame)
$idle = @($raw | Where-Object phase -eq idle)
function Get-Distribution([double[]]$Values) {
    [array]::Sort($Values)
    $n = $Values.Count
    @{
        count = $n
        median = ($Values[[math]::Floor(($n - 1)/2)] + $Values[[math]::Floor($n/2)]) / 2
        p95 = $Values[[math]::Ceiling($n*0.95)-1]
    }
}
$warm = @($raw | Where-Object phase -eq warm)
if ($warm.Count -eq 50 -and $frames.Count -eq 1) {
    $stats = Get-Distribution $warm.latency_ms
    return @{ warmMs = $stats; deviationMs = $stats.p95 - 100 }
}
if ($frames.Count -eq 100 -and !$idle.Count) {
    $opens = for ($i=0; $i -lt 50; $i++) {
        $a,$b = $frames[($i*2)..($i*2+1)]
        if ($a.run -ne "$i" -or $b.run -ne "$i" -or $a.index -ne '0' -or $b.index -ne '1') { throw 'Incomplete launch' }
        [double]$b.elapsed_ms
    }
    $stats = Get-Distribution $opens
    return @{ coldMs = $stats; deviationMs = $stats.p95 - 300 }
}
if ($frames.Count -ne 501 -or $idle.Count -ne 61) { throw 'Incomplete measurement' }
$missed = 0
$durations = for ($i=1; $i -le 500; $i++) {
    if ([int]$frames[$i].index -ne $i) { throw 'Missing frame' }
    $ms = [double]$frames[$i].elapsed_ms - [double]$frames[$i-1].elapsed_ms
    $missed += [math]::Max(0.0, [math]::Round($ms * 144 / 1000) - 1)
    $ms
}
$cpu = ([double]$idle[-1].cpu_100ns - [double]$idle[0].cpu_100ns) / 10000
$wall = [double]$idle[-1].elapsed_ms - [double]$idle[0].elapsed_ms
$private = Get-Distribution $idle.private_ws
@{
    frameMs = Get-Distribution $durations
    inputMs = Get-Distribution $frames[1..500].latency_ms
    missedAt144Hz = $missed
    fps = 500000 / (($durations | Measure-Object -Sum).Sum)
    privateBytes = $private
    privateDeviationBytes = $private.p95 - 30000000
    cycleDelta = if ($idle[0].cycles) { [long]$idle[-1].cycles - [long]$idle[0].cycles }
    idleCpuPercent = if ($cpu -gt 0) { $cpu * 100 / ($wall * [Environment]::ProcessorCount) }
}


