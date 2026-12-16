# Ascua — medición de RAM comparada (protocolo PRD §2 del vault)
#
# Uso:
#   1. Abre en Ascua y en Brave (y opcionalmente Chrome/Edge) LAS MISMAS tabs (misma lista de URLs).
#   2. Espera ~1 min a que asienten.
#   3. pwsh bench/measure-ram.ps1
#
# Suma el working set de TODO el árbol de procesos de cada browser.
# Para Ascua: ascua.exe + los procesos msedgewebview2.exe cuyo command line
# apunta a nuestra user data folder (ascua\webview2-data) — así NO se cuelan
# WebView2 de otras apps (Widgets, Office, etc.).

$ErrorActionPreference = 'SilentlyContinue'

function Sum-MB {
    param($Procs)
    if (-not $Procs) { return 0 }
    [math]::Round((($Procs | Measure-Object -Property WorkingSet64 -Sum).Sum) / 1MB, 1)
}

# --- Ascua: shell + sus procesos WebView2 (filtrados por user data folder) ---
$ascuaShell = @(Get-Process -Name ascua)
$ascuaWvIds = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -match 'ascua\\webview2-data' } |
    Select-Object -ExpandProperty ProcessId
$ascuaWv = @($ascuaWvIds | ForEach-Object { Get-Process -Id $_ })
$ascuaProcs = @($ascuaShell) + @($ascuaWv)

$browsers = [ordered]@{
    'Ascua'    = $ascuaProcs
    'Brave'   = @(Get-Process -Name brave)
    'Chrome'  = @(Get-Process -Name chrome)
    'Edge'    = @(Get-Process -Name msedge)
    'Firefox' = @(Get-Process -Name firefox)
}

$stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
Write-Host ""
Write-Host "RAM por browser — $stamp" -ForegroundColor Cyan
Write-Host ("{0,-10} {1,10} {2,10}" -f 'Browser', 'Procesos', 'RAM (MB)')
Write-Host ("-" * 34)

$results = @()
foreach ($name in $browsers.Keys) {
    $procs = $browsers[$name] | Where-Object { $_ }
    if ($procs.Count -eq 0) { continue }
    $mb = Sum-MB $procs
    Write-Host ("{0,-10} {1,10} {2,10}" -f $name, $procs.Count, $mb)
    $results += [pscustomobject]@{ Timestamp = $stamp; Browser = $name; Processes = $procs.Count; RamMB = $mb }
}

if ($ascuaProcs.Count -gt 0 -and ($browsers['Brave'] | Where-Object { $_ }).Count -gt 0) {
    $k = Sum-MB $ascuaProcs
    $b = Sum-MB $browsers['Brave']
    if ($b -gt 0) {
        $delta = [math]::Round((1 - $k / $b) * 100, 1)
        Write-Host ""
        Write-Host ("Ascua vs Brave: {0}% menos RAM (objetivo: 20-30%)" -f $delta) -ForegroundColor Yellow
    }
}

# Histórico CSV al lado del script
$csv = Join-Path $PSScriptRoot 'ram-history.csv'
$results | Export-Csv -Path $csv -Append -NoTypeInformation
Write-Host ""
Write-Host "Guardado en $csv"
