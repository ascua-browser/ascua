# Regenera los rásteres de la marca a partir de assets/brand/*.svg:
#   assets/ascua.ico, assets/logo.png, docs/assets/logo.png y docs/assets/favicon.svg
# Uso: pwsh scripts/marca.ps1   (rasteriza con Edge sin interfaz; sin dependencias)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot -Parent
$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
          "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw 'No se encuentra msedge.exe' }

$completa = Get-Content -Raw "$raiz\assets\brand\ascua-mark.svg"
$mini = Get-Content -Raw "$raiz\assets\brand\ascua-mark-mini.svg"

# 16–32 px: la variante simplificada con los vértices en píxeles enteros.
# Contorno y núcleo, en píxeles de cada tamaño (del dibujo de 64: x * lado / 64).
$ajustes = @{
    16 = '8,0 14,3 16,9 12,15 5,16 0,11 1,4',          '8,4 12,7 11,12 5,12 4,7'
    20 = '9,0 17,4 20,11 14,19 6,20 0,14 1,5',         '9,5 15,9 13,15 7,15 5,9'
    24 = '11,0 21,4 24,14 17,23 7,24 0,17 1,6',        '11,6 18,10 16,18 8,18 6,11'
    32 = '15,0 28,6 32,18 23,30 10,31 1,22 1,9',       '15,7 24,14 22,24 11,24 7,15'
}
function Get-Trazo([string]$puntos, [int]$lado) {
    $c = [cultureinfo]::InvariantCulture
    'M' + (($puntos -split ' ' | ForEach-Object {
        ($_ -split ',' | ForEach-Object { ([double]$_ * 64 / $lado).ToString($c) }) -join ' '
    }) -join ' L') + ' Z'
}

$dibujos = [ordered]@{}
foreach ($lado in 16, 20, 24, 32) {
    $trazos = $ajustes[$lado] | ForEach-Object { Get-Trazo $_ $lado }
    $i = 0
    $dibujos["$lado"] = [regex]::Replace($mini, ' d="[^"]*"', {
        $d = " d=`"$($trazos[$script:i])`""; $script:i++; $d })
}
foreach ($lado in 40, 48, 64, 256, 512) { $dibujos["$lado"] = $completa }
# El SVG se rasteriza al tamaño final, no se reescala un mapa de bits.
foreach ($lado in @($dibujos.Keys)) {
    $dibujos[$lado] = $dibujos[$lado] -replace 'width="64" height="64">', "width=`"$lado`" height=`"$lado`">"
}

# Todos en una sola captura, cada uno en una posición entera, y luego se recortan.
$sitio = @{}
$x = 0
$cuerpo = foreach ($lado in $dibujos.Keys) {
    $sitio[$lado] = $x
    "<div style='position:absolute;left:${x}px;top:0;width:${lado}px;height:${lado}px'>$($dibujos[$lado])</div>"
    # Los identificadores se repiten, pero las definiciones son idénticas.
    $x += [int]$lado + 8
}

Add-Type -AssemblyName System.Drawing
$tmp = Join-Path ([IO.Path]::GetTempPath()) "ascua-marca-$([guid]::NewGuid())"
New-Item -ItemType Directory $tmp | Out-Null
$png = @{}
try {
    "<!doctype html><meta charset='utf-8'><style>body{margin:0}svg{display:block}</style>$cuerpo" |
        Set-Content "$tmp\marca.html"
    # Perfil propio: no toca el Edge del usuario.
    $argumentos = '--headless=new', '--disable-gpu', '--no-first-run', '--hide-scrollbars',
        '--force-device-scale-factor=1', '--default-background-color=00000000',
        "--user-data-dir=`"$tmp\perfil`"", "--window-size=$x,900",
        "--screenshot=`"$tmp\marca.png`"", ([uri]"$tmp\marca.html").AbsoluteUri
    Start-Process $edge -ArgumentList $argumentos -Wait
    $limite = (Get-Date).AddSeconds(20)
    while (-not (Test-Path "$tmp\marca.png") -and (Get-Date) -lt $limite) { Start-Sleep -Milliseconds 200 }
    $hoja = [System.Drawing.Bitmap]::new("$tmp\marca.png")
    foreach ($lado in $dibujos.Keys) {
        $n = [int]$lado
        $recorte = $hoja.Clone([System.Drawing.Rectangle]::new($sitio[$lado], 0, $n, $n),
            [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $flujoPng = [IO.MemoryStream]::new()
        $recorte.Save($flujoPng, [System.Drawing.Imaging.ImageFormat]::Png)
        $png[$lado] = $flujoPng.ToArray()
        $recorte.Dispose()
    }
    $hoja.Dispose()
}
finally {
    Start-Sleep -Milliseconds 500
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

# .ico con una entrada PNG por tamaño.
$tamanos = 16, 20, 24, 32, 40, 48, 64, 256
$flujo = [IO.MemoryStream]::new()
$w = [IO.BinaryWriter]::new($flujo)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$tamanos.Count)
$posicion = 6 + 16 * $tamanos.Count
$imagenes = foreach ($lado in $tamanos) {
    $bytes = $png["$lado"]
    $b = [byte]($lado % 256)   # 256 se escribe como 0
    $w.Write($b); $w.Write($b); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$bytes.Length); $w.Write([uint32]$posicion)
    $posicion += $bytes.Length
    , $bytes
}
foreach ($bytes in $imagenes) { $w.Write([byte[]]$bytes) }
$w.Flush()
[IO.File]::WriteAllBytes("$raiz\assets\ascua.ico", $flujo.ToArray())

$grande = $png['512']
[IO.File]::WriteAllBytes("$raiz\assets\logo.png", $grande)
[IO.File]::WriteAllBytes("$raiz\docs\assets\logo.png", $grande)
Copy-Item "$raiz\assets\brand\ascua-mark-mini.svg" "$raiz\docs\assets\favicon.svg"
"Marca regenerada ($($tamanos -join ', ') px)"
