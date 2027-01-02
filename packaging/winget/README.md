# Ascua en winget

Manifiestos de `AscuaBrowser.Ascua`, **sin enviar**. Cada versión va en su carpeta (`0.4.0/`): versión, instalador, `en-US` (por defecto) y `es-ES`. Esquema 1.28.0, el que pide hoy la [plantilla de pull request](https://github.com/microsoft/winget-pkgs/blob/master/.github/PULL_REQUEST_TEMPLATE.md).

## Enviar la primera vez (lo hace el dueño)

1. Comprobar que nadie lo ha enviado ya: `winget search ascua` y los [pull requests abiertos](https://github.com/microsoft/winget-pkgs/pulls?q=AscuaBrowser).
2. Validar: `winget validate --manifest packaging\winget\0.4.0` (el aviso sobre la dependencia no validada es normal).
3. Probar en Windows Sandbox, no en el equipo de trabajo, con [`SandboxTest.ps1`](https://github.com/microsoft/winget-pkgs/blob/master/doc/tools/SandboxTest.md) del repositorio `winget-pkgs`. Mirar que instala sin preguntar, que Ascua abre, que `winget list` lo muestra como 0.4.0 y que desinstala.
4. Hacer un fork de `microsoft/winget-pkgs`, crear una rama y copiar los cuatro archivos a `manifests/a/AscuaBrowser/Ascua/0.4.0/`. Un pull request lleva una sola versión de un solo paquete.
5. Abrir el pull request con el título `New package: AscuaBrowser.Ascua version 0.4.0`.
6. Aceptar en persona el [CLA de Microsoft](https://cla.opensource.microsoft.com/) cuando lo pida el bot (etiqueta `Needs-CLA`). Suele ser una sola vez.
7. Atender las [validaciones automáticas y la revisión de un moderador](https://learn.microsoft.com/en-us/windows/package-manager/package/repository). Con `Needs-Author-Feedback`, el bot cierra el pull request si no hay respuesta en 10 días.

## En cada versión

Cambian `PackageVersion` (cuatro archivos), `InstallerUrl`, `InstallerSha256`, `ReleaseDate` y `ReleaseNotesUrl`.

La suma, desde PowerShell, en una carpeta nueva y vacía:

```powershell
gh release download v0.4.0 -R ascua-browser/ascua -p AscuaBrowser-win-Setup.exe
(Get-FileHash .\AscuaBrowser-win-Setup.exe -Algorithm SHA256).Hash
```

Después de la primera versión aceptada se puede usar [`wingetcreate`](https://github.com/microsoft/winget-create):

```powershell
wingetcreate update AscuaBrowser.Ascua -v X.Y.Z -u https://github.com/ascua-browser/ascua/releases/download/vX.Y.Z/AscuaBrowser-win-Setup.exe --submit
```

Pide un token **clásico** de GitHub con `public_repo` ([detalle](https://github.com/microsoft/winget-create/blob/main/doc/token.md)); en local es preferible el inicio de sesión que ofrece la propia herramienta.

Para automatizarlo existe [`winget-releaser`](https://github.com/vedantmgoyal9/winget-releaser): necesita que ya haya una versión en `winget-pkgs`, un fork propio y un token clásico con `public_repo` y `workflow` guardado como secreto. No está añadido a ningún flujo. Al ser una acción de terceros con acceso a ese token, fijarla a un commit.

## Cómo se comporta el instalador

Salido del código de Velopack 1.2.161 ([setup.rs](https://github.com/velopack/velopack/blob/1.2.161/src/bins/src/setup.rs), [install.rs](https://github.com/velopack/velopack/blob/1.2.161/src/bins/src/commands/install.rs), [registry.rs](https://github.com/velopack/velopack/blob/1.2.161/src/bins/src/windows/registry.rs)); no se ha ejecutado el instalador.

| | |
|---|---|
| Silencioso | `--silent`; además `--installto <carpeta>` y `--log <archivo>` |
| Ámbito | Usuario (`HKCU`, `%LocalAppData%\AscuaBrowser`), sin elevación |
| En «Aplicaciones instaladas» | Clave `AscuaBrowser`, nombre `Ascua`, editor `Ascua Browser`, versión `X.Y.Z` |
| Desinstalación silenciosa | `Update.exe --uninstall --silent` (queda en `QuietUninstallString`) |
| Al terminar en silencio | No abre Ascua |
| Si ya estaba instalado | En silencio **cierra Ascua** y sustituye el programa; los datos de `%APPDATA%\ascua` no se tocan |

**Actualización propia y `winget upgrade`.** El actualizador de Velopack reescribe la versión en el registro al actualizar, así que winget ve la versión real. El manifiesto lleva `RequireExplicitUpgrade: true` para que `winget upgrade --all` no cierre el navegador; `winget upgrade AscuaBrowser.Ascua` sigue funcionando.

**Firma.** Al firmar el instalador cambia la suma: una versión ya enviada no se vuelve a firmar ni se sustituye; la firma empieza en la versión siguiente. El editor del registro seguirá siendo `Ascua Browser` (sale de `--packAuthors`), aunque el certificado diga «SignPath Foundation».

## Ejemplos consultados

Aplicaciones Velopack en `winget-pkgs`, con los mismos parámetros (pull requests abiertos al consultar): [Kwarkly.Routey](https://github.com/microsoft/winget-pkgs/pull/525712), [LoadedTechnologies.Loaded](https://github.com/microsoft/winget-pkgs/pull/524976), [xKrysti4n.diff](https://github.com/microsoft/winget-pkgs/pull/520953). Squirrel, ya publicadas: `Discord.Discord`, `Figma.Figma`.
