# Compila en release y empaqueta con Velopack, igual que release.yml pero sin
# publicar ni instalar nada. Requiere `vpk` (herramienta de .NET).
#
#   ./scripts/pack.ps1 [-Salida <carpeta>]
param([string]$Salida = 'target\velopack')

$ErrorActionPreference = 'Stop'
if (-not (Get-Command vpk -ErrorAction SilentlyContinue)) {
    throw 'No se encuentra vpk. Con el SDK de .NET: dotnet tool install -g vpk --version 1.2.161'
}

# Una salida relativa lo es respecto de donde se llama al script.
$Salida = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Salida)
$raiz = Split-Path -Parent $PSScriptRoot

Push-Location $raiz
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'cargo build falló' }
    $paquete = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages[0]

    # Carpeta nueva en cada ejecución: solo entra el ejecutable.
    $publish = Join-Path $raiz "target\publish-$([guid]::NewGuid())"
    New-Item -ItemType Directory -Path $publish | Out-Null
    try {
        Copy-Item 'target\release\ascua.exe' $publish
        vpk pack `
            --packId AscuaBrowser `
            --packVersion $paquete.version `
            --packDir $publish `
            --runtime win-x64 `
            --mainExe ascua.exe `
            --packTitle 'Ascua' `
            --packAuthors 'Ascua Browser' `
            --icon 'assets\ascua.ico' `
            --outputDir $Salida
        if ($LASTEXITCODE -ne 0) { throw 'vpk pack falló' }
    }
    finally {
        Remove-Item -Recurse -Force $publish
    }
}
finally {
    Pop-Location
}
