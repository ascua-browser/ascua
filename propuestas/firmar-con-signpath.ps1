# PROPUESTA, sin activar: plantilla de firma que `vpk pack --signTemplate` llama
# una vez por archivo. SignPath no firma en línea (hay que subir un artefacto y
# aprobar la petición a mano), así que se empaqueta dos veces:
#   1. capturar:  copia a $Carpeta cada ejecutable que vpk quiere firmar.
#   2. sustituir: pone en su sitio la copia ya firmada que devolvió SignPath.
# El Setup.exe no pasa por aquí: se firma aparte, cuando ya está construido.
param(
    [Parameter(Mandatory)][ValidateSet('capturar', 'sustituir')][string]$Modo,
    [Parameter(Mandatory)][string]$Carpeta,
    [Parameter(Mandatory)][string]$Archivo
)

$ErrorActionPreference = 'Stop'
$nombre = Split-Path -Leaf $Archivo
if ($nombre -like '*Setup.exe') { exit 0 }

$copia = Join-Path $Carpeta $nombre
if ($Modo -eq 'capturar') {
    New-Item -ItemType Directory -Force $Carpeta | Out-Null
    Copy-Item -LiteralPath $Archivo -Destination $copia -Force
}
else {
    if (-not (Test-Path -LiteralPath $copia)) { throw "Falta la copia firmada de $nombre" }
    Copy-Item -LiteralPath $copia -Destination $Archivo -Force
}
