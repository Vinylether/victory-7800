param(
    [Parameter(Mandatory)][string]$GameExe,
    [Parameter(Mandatory)][string]$Config,
    [Parameter(Mandatory)][string]$FidelityFxDir,
    [string]$Binary = (Join-Path $PSScriptRoot '..\target\release\victory.exe'),
    [string]$Profile = (Join-Path $PSScriptRoot '..\profiles\w7800-native1080.json'),
    [long]$AffinityMask = 0
)
$ErrorActionPreference = 'Stop'
foreach ($file in @($GameExe, $Config, $Binary, $Profile)) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing file: $file" }
}
if (!(Test-Path -LiteralPath $FidelityFxDir -PathType Container)) { throw "Missing SDK directory: $FidelityFxDir" }
$settings = Get-Content -LiteralPath $Profile -Raw | ConvertFrom-Json
$saved = @{}
Get-ChildItem Env:VICTORY_* | ForEach-Object { $saved[$_.Name] = $_.Value }
$process = [Diagnostics.Process]::GetCurrentProcess()
$previousAffinity = $process.ProcessorAffinity
try {
    Get-ChildItem Env:VICTORY_* | ForEach-Object { Remove-Item -LiteralPath "Env:$($_.Name)" }
    foreach ($entry in $settings.PSObject.Properties) {
        if ($entry.Name -notlike 'VICTORY_*') { throw "Unexpected profile key: $($entry.Name)" }
        [Environment]::SetEnvironmentVariable($entry.Name, [string]$entry.Value, 'Process')
    }
    $env:VICTORY_CONFIG = (Resolve-Path -LiteralPath $Config).Path
    $env:VICTORY_FIDELITYFX_DIR = (Resolve-Path -LiteralPath $FidelityFxDir).Path
    if ($AffinityMask -ne 0) {
        $available = $previousAffinity.ToInt64() -band $AffinityMask
        if ($available -eq 0) { throw 'Requested affinity has no available processors' }
        $process.ProcessorAffinity = [IntPtr]$available
    }
    & $Binary run $GameExe --execute --console series-x
    if ($LASTEXITCODE -ne 0) { throw "VIctory exited with code $LASTEXITCODE" }
} finally {
    $process.ProcessorAffinity = $previousAffinity
    Get-ChildItem Env:VICTORY_* | ForEach-Object { Remove-Item -LiteralPath "Env:$($_.Name)" }
    foreach ($entry in $saved.GetEnumerator()) {
        [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
    }
}
