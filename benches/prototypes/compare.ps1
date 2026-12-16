param(
    [Parameter(Mandatory)][string]$Bin,
    [Parameter(Mandatory)][string]$Workload,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateSet('native','software','egui','slint')][string[]]$Variants = @('native','software','egui','slint'),
    [ValidateSet('cold','steady','warm')][string[]]$Phases = @('cold','steady','warm')
)
$ErrorActionPreference = 'Stop'
$directory = New-Item -ItemType Directory -Path $OutputDirectory
$runner = Join-Path $Bin 'measure.exe'
$prior = $env:SHANAMI_SOFTWARE
try {
    foreach ($kind in $Variants) {
        $env:SHANAMI_SOFTWARE = $null
        $name = $kind
        if ($kind -eq 'software') {
            $env:SHANAMI_SOFTWARE = '1'
            $name = 'native'
        }
        $exe = Join-Path $Bin "$name-list.exe"
        Get-FileHash -LiteralPath $runner,$exe,$Workload | Export-Csv "$directory/$kind-hashes.csv" -NoTypeInformation
        foreach ($phase in $Phases) {
            $runs,$steps,$seconds = if ($phase -eq 'cold') { 50,1,0 } elseif ($phase -eq 'warm') { 1,50,0 } else { 1,500,60 }
            $file = "$directory/$kind-$phase"
            & $runner $exe $Workload $runs $steps $seconds $phase > "$file.csv" 2> "$file.log"
            if ($LASTEXITCODE) {
                Write-Warning "$kind $phase incomplete. See $file.log"
                continue
            }
            & "$PSScriptRoot/summary.ps1" "$file.csv" | ConvertTo-Json | Tee-Object "$file.json"
        }
    }
} finally {
    $env:SHANAMI_SOFTWARE = $prior
}

