# Mide la memoria de Ascua, Brave y Chrome con las mismas pestañas.
#
#   pwsh scripts/medir-ram.ps1 [-Ascua <ascua.exe>] [-Repeticiones 3] [-Trabajo <carpeta>]
#
# Qué hace en cada repetición y con cada navegador instalado:
#   1. Arranca un perfil nuevo dentro de la carpeta de trabajo (nunca el tuyo).
#      Ascua se ejecuta como una copia llamada ascua-ram.exe, con su propia
#      ASCUA_DATA_DIR y las listas de bloqueo descargadas en la carpeta de trabajo.
#   2. Abre las mismas 8 páginas, servidas por este script en tu equipo, en las
#      direcciones 127.0.0.1 … 127.0.0.8 (para el navegador, ocho sitios distintos).
#   Antes, cada perfil se estrena con una pestaña vacía durante 25 s y se cierra.
#   3. Espera 360 s sin tocar nada y mide. Ascua suspende las 7 que no se ven a
#      los 300 s como mucho (antes si el equipo anda justo de memoria).
#   4. Suma el conjunto de trabajo privado (la columna «Memoria» del
#      Administrador de tareas) de todo el árbol de procesos.
#   5. Cierra solo los procesos que ha arrancado, por su id.
#
# «Ascua-sin-suspender» es el mismo Ascua con la suspensión apagada.
# El panel del asistente está cerrado. No toques las ventanas mientras mide.
# Cada navegador y repetición lleva unos 7 minutos. La columna Recursos dice
# cuántos de los 56 archivos (8 páginas y 48 imágenes) pidió el navegador: si no
# son todos, la medida no vale (las páginas no se han cargado) y no entra en la
# mediana.
#requires -Version 7
param(
    [string]$Ascua = (Join-Path $PSScriptRoot '..\target\release\ascua.exe'),
    [string]$Brave = "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe",
    [string]$Chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
    [ValidateSet('Ascua', 'Ascua-sin-suspender', 'Brave', 'Chrome')][string[]]$Navegadores = @('Ascua', 'Ascua-sin-suspender', 'Brave', 'Chrome'),
    [int]$Repeticiones = 3,
    [int]$Espera = 360,
    [int]$Puerto = 47801,
    [string]$Trabajo = (Join-Path ([IO.Path]::GetTempPath()) "ascua-ram-$(Get-Date -Format yyyyMMdd-HHmmss)")
)
$ErrorActionPreference = 'Stop'
$Trabajo = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Trabajo)
New-Item -ItemType Directory -Force $Trabajo, "$Trabajo\sitio", "$Trabajo\filtros" | Out-Null

# Con la variable puesta, Chrome y Brave escribirían las claves TLS de todo.
Remove-Item env:SSLKEYLOGFILE -ErrorAction SilentlyContinue

# ---- Páginas de prueba: 1 500 bloques de texto, 6 imágenes y unos MB de datos en JavaScript ----
Add-Type -AssemblyName System.Drawing
$azar = [Random]::new(7)
$palabras = 'río monte tren pan cielo mapa clima faro puerto bosque valle nube piedra sal'.Split(' ')
foreach ($s in 1..8) {
    foreach ($i in 1..6) {
        $png = "$Trabajo\sitio\img$s-$i.png"
        if (Test-Path $png) { continue }
        $bmp = [Drawing.Bitmap]::new(1200, 800)
        $g = [Drawing.Graphics]::FromImage($bmp)
        $g.Clear([Drawing.Color]::FromArgb($azar.Next(256), $azar.Next(256), $azar.Next(256)))
        foreach ($n in 1..220) {
            $pincel = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(140, $azar.Next(256), $azar.Next(256), $azar.Next(256)))
            $g.FillEllipse($pincel, $azar.Next(-100, 1200), $azar.Next(-100, 800), $azar.Next(20, 260), $azar.Next(20, 260))
            $pincel.Dispose()
        }
        $bmp.Save($png, [Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
    }
    $fotos = (1..6 | ForEach-Object { "<img src=`"img$s-$_.png`" alt=`"`">" }) -join ''
    $texto = (1..1500 | ForEach-Object {
            $frase = (1..14 | ForEach-Object { $palabras[$azar.Next($palabras.Count)] }) -join ' '
            "<article><h3>Nota $_</h3><p>$frase.</p></article>"
        }) -join ''
    Set-Content -Encoding utf8 "$Trabajo\sitio\p$s.html" @"
<!doctype html><html lang="es"><meta charset="utf-8"><title>Sitio $s</title>
<style>body{font-family:Segoe UI,sans-serif;margin:32px;background:#fbf8f3}
.fotos{display:grid;grid-template-columns:repeat(3,1fr);gap:12px}img{width:100%;border-radius:8px}
main{display:grid;grid-template-columns:repeat(3,1fr);gap:12px}article{background:#fff;padding:12px;border-radius:8px}</style>
<h1>Sitio $s</h1><div class="fotos">$fotos</div><main>$texto</main>
<script>window.datos=Array.from({length:60000},(_,i)=>({id:i,nombre:'elemento '+i,peso:Math.random(),etiquetas:['a','b']}));</script>
</html>
"@
}

Add-Type -TypeDefinition @'
using System; using System.IO; using System.Net; using System.Net.Sockets; using System.Text; using System.Threading.Tasks;
public static class Servidor {
    static readonly System.Collections.Generic.List<TcpListener> escuchas = new System.Collections.Generic.List<TcpListener>();
    static readonly System.Collections.Concurrent.ConcurrentDictionary<string, bool> servidos = new System.Collections.Concurrent.ConcurrentDictionary<string, bool>();
    public static int Servidos { get { return servidos.Count; } }
    public static void Olvidar() { servidos.Clear(); }
    public static void Arrancar(string raiz, int puerto, int sitios) {
        for (int i = 1; i <= sitios; i++) {
            var escucha = new TcpListener(IPAddress.Parse("127.0.0." + i), puerto);
            escucha.Start();
            escuchas.Add(escucha);
            Task.Run(async () => { try { while (true) { var c = await escucha.AcceptTcpClientAsync(); var _ = Atender(c, raiz); } } catch (Exception) { } });
        }
    }
    static async Task Atender(TcpClient cliente, string raiz) {
        try {
            using (cliente) {
                var flujo = cliente.GetStream();
                var peticion = new byte[8192];
                int n = await flujo.ReadAsync(peticion, 0, peticion.Length);
                var partes = Encoding.ASCII.GetString(peticion, 0, n).Split(' ');
                if (partes.Length < 2) return;
                var nombre = Path.GetFileName(partes[1].Split('?')[0]);
                var ruta = Path.Combine(raiz, nombre);
                bool hay = nombre.Length > 0 && File.Exists(ruta);
                var cuerpo = hay ? File.ReadAllBytes(ruta) : new byte[0];
                if (hay) servidos[nombre] = true;
                var tipo = nombre.EndsWith(".png") ? "image/png" : "text/html; charset=utf-8";
                var cabecera = Encoding.ASCII.GetBytes("HTTP/1.1 " + (hay ? "200 OK" : "404 Not Found") + "\r\nContent-Type: " + tipo +
                    "\r\nContent-Length: " + cuerpo.Length + "\r\nConnection: close\r\n\r\n");
                await flujo.WriteAsync(cabecera, 0, cabecera.Length);
                await flujo.WriteAsync(cuerpo, 0, cuerpo.Length);
            }
        } catch (Exception) { }
    }
    public static void Parar() { foreach (var e in escuchas) e.Stop(); escuchas.Clear(); }
}
'@
$urls = 1..8 | ForEach-Object { "http://127.0.0.${_}:$Puerto/p$_.html" }

# ---- Procesos propios: el árbol del que se arrancó y los que llevan la carpeta del perfil ----
function Get-Propios([int]$Raiz, [datetime]$Desde, [string]$Perfil) {
    $todos = Get-CimInstance Win32_Process
    $ids = @{}
    foreach ($p in $todos) {
        if ($p.ProcessId -eq $Raiz -and $p.CreationDate -ge $Desde) { $ids[[int]$p.ProcessId] = $p }
        elseif ($p.CommandLine -and $p.CommandLine.Contains($Perfil)) { $ids[[int]$p.ProcessId] = $p }
    }
    do {
        $nuevos = 0
        foreach ($p in $todos) {
            $padre = $ids[[int]$p.ParentProcessId]
            if ($padre -and -not $ids.ContainsKey([int]$p.ProcessId) -and $p.CreationDate -ge $padre.CreationDate) {
                $ids[[int]$p.ProcessId] = $p; $nuevos++
            }
        }
    } while ($nuevos)
    @($ids.Values)
}

# Dos cifras por navegador, en MB: el conjunto de trabajo privado (la que se
# publica) y la memoria privada comprometida, que no baja cuando Windows recorta
# por falta de RAM y sirve para ver si la primera salió así por presión.
function Get-Memoria($Procesos) {
    $por = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $por[[int]$_.IDProcess] = $_ }
    if (-not $Procesos) { throw 'No queda ningún proceso que medir: ¿se ha cerrado la ventana?' }
    $mios = @($Procesos | ForEach-Object { $por[[int]$_.ProcessId] })
    [pscustomobject]@{
        Privado       = [math]::Round(($mios | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB)
        Comprometido  = [math]::Round(($mios | Measure-Object PrivateBytes -Sum).Sum / 1MB)
    }
}

function Set-EntornoAscua([string]$Perfil, [bool]$Suspende) {
    New-Item -ItemType Directory -Force "$Perfil\filters", "$Perfil\descargas" | Out-Null
    Copy-Item "$Trabajo\filtros\*" "$Perfil\filters\" -Force
    $entorno = @{
        ASCUA_DATA_DIR = $Perfil; ASCUA_DEBUG_DOWNLOAD_DIR = "$Perfil\descargas"
        ASCUA_NO_UPDATE = '1'; ASCUA_NO_FILTER_UPDATE = '1'; ASCUA_LANG = 'es'
        ASCUA_DEBUG_SIZE = '1280x800'; ASCUA_DEBUG_URL = $urls[0]
    }
    # Ninguna otra variable de Ascua debe colarse: se mide como viene de fábrica.
    Get-ChildItem env:ASCUA_* | ForEach-Object { Remove-Item "env:$($_.Name)" }
    if (-not $Suspende) { $entorno.ASCUA_ADAPTIVE = '0'; $entorno.ASCUA_SUSPEND_SECS = '100000' }
    foreach ($k in $entorno.Keys) { Set-Item "env:$k" $entorno[$k] }
}

function Start-Ascua([string]$Perfil, [string]$Exe, [bool]$Suspende) {
    Set-EntornoAscua $Perfil $Suspende
    $raiz = Start-Process $Exe -PassThru
    Start-Sleep 5
    # Las demás, como al abrirlas desde fuera: la misma instancia las añade en pestañas.
    Remove-Item env:ASCUA_DEBUG_URL
    foreach ($u in $urls | Select-Object -Skip 1) { Start-Process $Exe -ArgumentList $u; Start-Sleep 4 }
    $raiz
}

function Start-Chromium([string]$Perfil, [string]$Exe, [string[]]$Direcciones) {
    New-Item -ItemType Directory -Force $Perfil | Out-Null
    Start-Process $Exe -PassThru -ArgumentList (@("--user-data-dir=`"$Perfil`"", '--no-first-run',
            '--no-default-browser-check', '--disable-search-engine-choice-screen', '--window-size=1280,800') + $Direcciones)
}

function Stop-Propios($Raiz, [datetime]$Desde, [string]$Perfil) {
    $Raiz.Refresh()
    if (-not $Raiz.HasExited) { $null = $Raiz.CloseMainWindow(); $null = $Raiz.WaitForExit(15000) }
    Start-Sleep 3
    # Lo que quede de lo que arrancó este script, uno a uno y por id.
    Get-Propios $Raiz.Id $Desde $Perfil | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Start-Sleep 3
}

# El primer arranque de un perfil nuevo crea bases de datos y baja componentes:
# se hace aparte, con una pestaña vacía, antes de medir. Igual para todos.
function Initialize-Perfil([string]$Nombre, [string]$Perfil, [string]$Exe) {
    $desde = (Get-Date).AddSeconds(-2)
    $raiz = if ($Nombre -like 'Ascua*') {
        Set-EntornoAscua $Perfil $true
        Remove-Item env:ASCUA_DEBUG_URL
        Start-Process $Exe -PassThru
    }
    else { Start-Chromium $Perfil $Exe @('about:blank') }
    Start-Sleep 25
    Stop-Propios $raiz $desde $Perfil
    # Que la medida empiece sin la sesión de este arranque.
    if ($Nombre -like 'Ascua*') { Remove-Item "$Perfil\ascua.db*" }
}

$exes = @{ Ascua = $Ascua; 'Ascua-sin-suspender' = $Ascua; Brave = $Brave; Chrome = $Chrome }
$disponibles = @($Navegadores | Where-Object { Test-Path $exes[$_] })
$Navegadores | Where-Object { $_ -notin $disponibles } | ForEach-Object { Write-Warning "$_ no está instalado o no existe ($($exes[$_])): no se mide." }
if ($disponibles -like 'Ascua*') {
    if (Get-Process -Name ascua-ram -ErrorAction SilentlyContinue) { throw 'Ya hay un ascua-ram.exe abierto.' }
    Copy-Item $Ascua "$Trabajo\ascua-ram.exe" -Force
    $exes.Ascua = $exes.'Ascua-sin-suspender' = "$Trabajo\ascua-ram.exe"
    $listas = @{
        'easylist.txt'       = 'https://easylist.to/easylist/easylist.txt'
        'easyprivacy.txt'    = 'https://easylist.to/easylist/easyprivacy.txt'
        'ublock-filters.txt' = 'https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt'
        'resources.json'     = 'https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json'
    }
    foreach ($n in $listas.Keys) {
        if (-not (Test-Path "$Trabajo\filtros\$n")) { Invoke-WebRequest $listas[$n] -OutFile "$Trabajo\filtros\$n" }
    }
}

$so = Get-CimInstance Win32_OperatingSystem
function Get-Carga { [math]::Round(100 * (1 - (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / $so.TotalVisibleMemorySize)) }
$equipo = "$((Get-CimInstance Win32_Processor).Name.Trim()), $([math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)) GB, $($so.Caption) $($so.BuildNumber)"
Write-Host "Equipo: $equipo"
Write-Host "Carpeta de trabajo: $Trabajo"
$disponibles | ForEach-Object { Write-Host "$_ $((Get-Item $exes[$_]).VersionInfo.FileVersion)" }

$csv = "$Trabajo\resultados.csv"
[Servidor]::Arrancar("$Trabajo\sitio", $Puerto, $urls.Count)
try {
    foreach ($rep in 1..$Repeticiones) {
        foreach ($nombre in $disponibles) {
            $perfil = "$Trabajo\perfil-$nombre-$rep"
            if (Test-Path $perfil) { throw "El perfil $perfil ya existe: usa otra carpeta de trabajo." }
            Initialize-Perfil $nombre $perfil $exes[$nombre]
            $desde = (Get-Date).AddSeconds(-2)
            [Servidor]::Olvidar()
            $raiz = if ($nombre -like 'Ascua*') { Start-Ascua $perfil $exes[$nombre] ($nombre -eq 'Ascua') } else { Start-Chromium $perfil $exes[$nombre] $urls }
            try {
                Start-Sleep $Espera
                $propios = Get-Propios $raiz.Id $desde $perfil
                $memoria = Get-Memoria $propios
                $fila = [pscustomobject]@{
                    Navegador = $nombre; Repeticion = $rep; MB = $memoria.Privado; ComprometidoMB = $memoria.Comprometido
                    Procesos = $propios.Count; Renderizadores = @($propios | Where-Object { $_.CommandLine -match '--type=renderer' }).Count
                    Recursos = [Servidor]::Servidos; MemoriaEquipoPct = Get-Carga; Valida = [Servidor]::Servidos -eq 56; Hora = Get-Date -Format 'yyyy-MM-dd HH:mm'
                }
                $fila | Export-Csv $csv -Append -NoTypeInformation
                Write-Host ("{0,-20} rep {1}  {2,5} MB  {3} procesos  {4} recursos  equipo al {5} %" -f $nombre, $rep, $fila.MB, $fila.Procesos, $fila.Recursos, $fila.MemoriaEquipoPct)
                if (-not $fila.Valida) { Write-Warning "$nombre no cargó todas las páginas: esta medida no cuenta." }
            }
            finally { Stop-Propios $raiz $desde $perfil }
        }
    }
}
finally { [Servidor]::Parar() }

Write-Host "`nMedianas (MB)"
Import-Csv $csv | Where-Object Valida -EQ 'True' | Group-Object Navegador | ForEach-Object {
    $v = @($_.Group.MB | ForEach-Object { [int]$_ } | Sort-Object)
    $m = if ($v.Count % 2) { $v[($v.Count - 1) / 2] } else { ($v[$v.Count / 2 - 1] + $v[$v.Count / 2]) / 2 }
    $c = @($_.Group.ComprometidoMB | ForEach-Object { [int]$_ } | Sort-Object)
    $mc = if ($c.Count % 2) { $c[($c.Count - 1) / 2] } else { ($c[$c.Count / 2 - 1] + $c[$c.Count / 2]) / 2 }
    [pscustomobject]@{ Navegador = $_.Name; Mediana = $m; Valores = $v -join ' / '; Comprometido = $mc }
} | Format-Table -AutoSize
Write-Host "Detalle: $csv"
