# Ascua

**Estado: beta** · [Descargar para Windows 11](https://github.com/ascua-browser/ascua/releases/latest/download/AscuaBrowser-win-Setup.exe) (instalador aún sin firmar) · [Reportar un fallo o proponer algo](https://github.com/ascua-browser/ascua/issues/new/choose)

Browser personal ligero para Windows 11: shell en Rust sobre el runtime **WebView2** del sistema (el Chromium de Edge, sin bundlear engine), con adblock nativo ([adblock-rust](https://github.com/brave/adblock-rust), el engine de Brave). No instala servicios de Windows; mientras está abierto, comprueba en segundo plano si hay una versión nueva (una vez al día) y actualiza las listas de bloqueo, y las dos cosas se pueden desactivar.

**Objetivo de diseño:** con las pestañas que no se ven suspendidas, usar 20-30% menos RAM que Brave con las mismas pestañas; la última medición de [RAM](#ram), con la 0.4.0, da un 17 % menos (sin suspenderlas, un 33 % más). La compatibilidad con los sitios es la de WebView2 (Chromium), sin extensiones.

## Estado

MVP completo (Fases 1-3) más trabajo de robustez; en uso diario por el autor.

### Qué tiene

- Navegación multi-tab con sesión guardada (restaurada lazy) y grupos de pestañas
- Barra de URL con autocompletado por historial (frecencia)
- Adblock nativo: filtrado de red + cosmético + scriptlets, listas EasyList/EasyPrivacy/uBO, badge y whitelist por sitio
- Marcadores con carpetas
- Favicons nativos vía API de WebView2
- Suspensión adaptativa de pestañas inactivas
- Incógnito real (InPrivate)
- Prompts de permisos (ubicación, cámara, micro, notificaciones, portapapeles)
- Panel de información del sitio
- Popups y `window.open` se abren como pestañas nuevas, no ventanas aparte
- Recuperación ante crash del renderer (y recreación del engine si muere el browser process)
- Pestañas en una columna lateral plegable (se pliega sola en ventanas estrechas), con la barra de direcciones integrada en la barra de título
- Buscador de pestañas en la columna (Ctrl+Shift+A): filtra por título y dirección, con flechas, Enter y Esc
- Pestañas que se arrastran en la columna: reordenar, meter o sacar de grupos y fijar o desfijar (Esc o soltar fuera cancela; con el buscador en uso no se arrastra)
- Paleta de comandos (Ctrl+K)
- Acceso rápido a [asistentes de IA](#asistente) (ChatGPT, Claude o Grok) en un panel lateral, desde la paleta y desde la nueva pestaña; se puede quitar del todo
- Altavoz en las pestañas que suenan, para silenciarlas una a una
- Pestañas fijadas, en una cuadrícula de iconos arriba de la columna (menú contextual o paleta); se conservan entre arranques
- Descargas con panel propio
- Página de ajustes, con buscador configurable (DuckDuckGo por defecto; Google, Bing, Brave, Startpage o una URL propia)
- Interfaz en español e inglés
- El menú muestra la memoria que usa Ascua
- Instalador y actualizaciones automáticas
- Una sola ventana por perfil: volver a abrir Ascua (o `ascua.exe <dirección o archivo>`) abre una pestaña en la que ya está

### Asistente

Ascua no tiene IA propia, ni claves de API, ni lee el contenido de las páginas: abre la web del asistente que elijas, con la sesión que ya tengas en ella, igual que una pestaña. En Ajustes → Asistente se elige ChatGPT, Claude, Grok o Ninguno; hasta que se elija, la primera vez que se usa pregunta cuál. Con «Ninguno» desaparecen el botón, el atajo, los comandos, el panel y el acceso de la nueva pestaña.

- **Panel lateral** (botón junto a los de la ventana o Ctrl+Shift+E): una tarjeta de 400 px a la derecha de la página, separada 8 px de ella y con el mismo perfil, bloqueador y permisos que las pestañas; su nombre y los botones de cambiar de asistente y abrirlo en una pestaña salen en la barra superior, encima de él. A la web del panel (y solo a ella) se le pide tema oscuro, como el de Ascua; si tiene un tema propio guardado, manda el suyo. Sale si a la página le quedan al menos 480 px (con la columna desplegada, una ventana de 1136 px o más; plegada, de 944); si no, el asistente se abre en una pestaña. Se esconde mientras la página no se ve (Ajustes, paleta, información del sitio, vídeo a pantalla completa) y cuando deja de caber. Escape, con el teclado dentro del panel, lo devuelve a la página. Cerrado, se suspende como una pestaña inactiva; no cuenta como pestaña ni se guarda con la sesión.
- **Paleta**: «Preguntar a …: texto» al final de la lista, «Preguntar sobre esta página» (solo su dirección, sin usuario ni contraseña; no en privadas, páginas de Ascua ni `file:`), «Abrir asistente» y «Cambiar de asistente».

La pregunta viaja en la dirección (`?q=`, hasta 2000 caracteres), un parámetro que ninguno de los tres documenta: Claude la deja escrita sin enviarla, ChatGPT la deja escrita con la sesión iniciada pero la envía sin ella, y con Grok está sin comprobar. Las tres direcciones están en `src/asistente.rs`.

### RAM

Medido el 2 de enero de 2027 con Ascua 0.4.0 y Brave 159.1.101.68 en un AMD Ryzen AI 9 HX 370 con 31 GB y Windows 11 (26300), con el equipo al 82–87 % de memoria ocupada. Las mismas 8 páginas de prueba locales, medidas tras 360 s sin tocar nada; 3 pasadas, en MB:

| Navegador | Memoria (mediana) | Pasadas | Comprometida (mediana) |
|---|---|---|---|
| Ascua, 7 pestañas suspendidas | 330 | 332 / 330 / 330 | 1049 |
| Ascua sin suspender | 527 | 525 / 529 / 527 | 1056 |
| Brave | 396 | 387 / 396 / 402 | 632 |

«Memoria» es el conjunto de trabajo privado de todo el árbol de procesos (la columna «Memoria» del Administrador de tareas). Ascua usa un 17 % menos que Brave con las pestañas suspendidas y un 33 % más sin suspenderlas: el ahorro viene solo de la suspensión. La suspensión saca memoria de la RAM pero no la libera del todo: en memoria privada comprometida Ascua queda por encima de Brave. El panel del asistente está cerrado (abierto suma lo que pese su web). Chrome no se midió: en el equipo de la medición un perfil nuevo no llegaba a cargar las páginas.

Para repetirla (Windows, PowerShell 7; unos 7 minutos por navegador y pasada, sin tocar las ventanas):

```
cargo build --release
pwsh scripts/medir-ram.ps1
```

El script usa perfiles nuevos en la carpeta temporal, descarga las listas de bloqueo para Ascua y cierra solo los procesos que arranca. Brave y Chrome se miden si están instalados; una pasada en la que no se carguen todas las páginas no cuenta.

### Atajos

| Atajo | Acción |
|---|---|
| Ctrl+T | Nueva pestaña |
| Ctrl+W | Cerrar pestaña |
| Ctrl+Tab / Ctrl+Shift+Tab | Siguiente / anterior pestaña |
| Ctrl+1..9 | Ir a pestaña N |
| Ctrl+L | Foco en la barra de URL |
| Ctrl+H | Historial |
| Ctrl+D | Nuevo marcador |
| Ctrl+Shift+B | Panel de marcadores |
| Ctrl+Shift+N | Nueva pestaña de incógnito |
| Ctrl+K / Ctrl+Shift+P | Paleta de comandos |
| Ctrl+Shift+E | Abrir o cerrar el panel del asistente |
| Ctrl+J | Descargas |
| Ctrl+M | Silenciar la pestaña o quitarle el silencio |
| Ctrl+Shift+L | Plegar o desplegar la columna de pestañas |
| Ctrl+Shift+A | Buscar entre las pestañas abiertas (por título o dirección) |
| Ctrl+, | Ajustes |
| Ctrl+R / F5 | Recargar |
| Alt+← / Alt+→ | Atrás / adelante |

### Línea de órdenes y segunda apertura

`ascua.exe <dirección o archivo>` abre en una pestaña nueva una dirección `http`, `https` o `file` local, o un archivo que la página sepa enseñar (HTML, PDF, SVG, texto o imagen). Lo demás se ignora.

Con la misma carpeta de datos solo hay un Ascua: un segundo arranque le pasa lo pedido (sin argumento, una pestaña nueva), la ventana se restaura y sale. Si el primero no responde en 8 segundos, el segundo sale con error sin abrir otra ventana y lo anota en `logs\engine.log`. Con otra `ASCUA_DATA_DIR` se puede tener otro a la vez. Las variables `ASCUA_DEBUG_*` del segundo arranque no se pasan al primero.

### Variables de entorno

| Variable | Default | Qué hace |
|---|---|---|
| `ASCUA_SUSPEND_SECS` | 300 | Segundos de inactividad antes de suspender una pestaña |
| `ASCUA_ADAPTIVE` | 1 | Ajusta la suspensión según la presión de RAM del sistema |
| `ASCUA_ADAPTIVE_QUALITY` | 0 | Escala de rasterización adaptativa (off por defecto) |
| `ASCUA_RENDERER_LIMIT` | 4 | Límite de procesos renderer (`--renderer-process-limit`) |
| `ASCUA_LOAD_ALL` | — | Modo benchmark: carga todas las pestañas sin lazy |
| `ASCUA_NO_UPDATE` | — | Con `1`, no busca ni instala actualizaciones |
| `ASCUA_NO_FILTER_UPDATE` | — | Con `1`, no descarga las listas de bloqueo; usa las que ya haya |
| `ASCUA_LANG` | — | Idioma de la interfaz: `es` o `en` |
| `ASCUA_DATA_DIR` | `%APPDATA%\ascua` | Carpeta de datos alternativa (perfil de pruebas) |
| `ASCUA_NATIVE_TITLEBAR` | — | Con `1`, usa la barra de título de Windows |

Solo para depurar y hacer pruebas:

| Variable | Qué hace |
|---|---|
| `ASCUA_DEBUG_LOG_URLS` | Con `1`, los registros guardan las direcciones completas de las pestañas normales (nunca las de las privadas). Sin ella guardan como mucho el host |
| `ASCUA_DEBUG_URL` | Dirección que abre al arrancar la pestaña activa |
| `ASCUA_DEBUG_PRIVATE` | Con `1`, `ASCUA_DEBUG_URL` se abre en una pestaña privada nueva |
| `ASCUA_DEBUG_OPEN` | Panel que se abre al arrancar: `menu`, `historial`, `marcadores`, `ajustes`, `info`, `comandos`, `descargas`, `lista` (la de pestañas en ventanas estrechas), `menu-pestana`, `menu-grupo`, `nombre-grupo`, `asistente` (el panel, como con su botón), `elegir-asistente` o `confirmar-actualizacion` (el aviso de que hay otra ventana al actualizar). Con `+` se abren dos a la vez, como `menu+asistente` |
| `ASCUA_DEBUG_ASSISTANT` | `chatgpt`, `claude`, `grok` o `none`: asistente elegido, sin guardarlo; vacía, sin elegir |
| `ASCUA_DEBUG_ASSISTANT_URL` | Página que se carga en lugar de la del asistente (para capturas sin cuentas); la pregunta se le añade como `?q=` |
| `ASCUA_DEBUG_FILTER` | Texto con el que arranca el buscador de pestañas de la columna |
| `ASCUA_DEBUG_DRAG` | Pinta una pestaña como si se estuviera arrastrando, sin soltarla: número (desde 0) y punto de la ventana en píxeles lógicos, como `2@120,300` |
| `ASCUA_DEBUG_PIN` | Pestañas de la sesión que se fijan al arrancar, por su número desde 0: `0,2`. Queda guardado |
| `ASCUA_DEBUG_MUTE` | Pestañas de la sesión que arrancan silenciadas, por su número desde 0: `1,3` |
| `ASCUA_DEBUG_COLUMN` | `plegada` o `desplegada`: estado de la columna de pestañas, sin guardarlo |
| `ASCUA_DEBUG_SIZE` | Tamaño inicial de la ventana en píxeles lógicos, como `800x600` |
| `ASCUA_DEBUG_QUERY` | Texto inicial de la paleta (`ASCUA_DEBUG_OPEN=comandos`) o de la búsqueda del historial (`historial`); con `menu-pestana`, número de la pestaña (desde 0) |
| `ASCUA_DEBUG_DOWNLOAD_DIR` | Carpeta de descargas, por encima del ajuste |
| `ASCUA_DEBUG_SCALE` | Escala de la interfaz, como `1.25`, sin tocar la de Windows (la página sigue con la del sistema) |
| `ASCUA_DEBUG_MAXIMIZED` | Con `1`, arranca maximizado |
| `ASCUA_DEBUG_UPDATE` | Solo para capturas: con `al-dia`, el menú y Ajustes muestran «Al día» sin que se haya comprobado nada. No cambia lo que se busca, se descarga o se instala. Cualquier otro valor se ignora |
| `ASCUA_DEBUG_WEBVIEW_ARGS` | Con `1`, se respeta `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (por ejemplo para `--remote-debugging-port`). Sin ella, Ascua quita al arrancar esa y las demás variables `WEBVIEW2_*` del cargador |

Los registros están en `logs\` dentro de la carpeta de datos; cada archivo admite 1 MB y conserva un anterior (`.1`).

### Pendiente

- Zoom por sitio
- Tema claro
- Páginas de error propias

## Instalación y actualizaciones

Descarga el instalador (`AscuaBrowser-win-Setup.exe`) de [los lanzamientos](https://github.com/ascua-browser/ascua/releases) y ejecútalo. Instala Ascua para tu usuario en `%LocalAppData%\AscuaBrowser`; tus datos siguen aparte, en `%APPDATA%\ascua`. El instalador todavía no está firmado, así que Windows SmartScreen puede avisar antes de abrirlo.

Una instalación hecha así se actualiza sola: unos 30 segundos después de arrancar, y luego cada 24 horas, consulta los lanzamientos públicos en GitHub (`api.github.com`), sin ningún identificador, y si hay una versión nueva la descarga. Se instala al reiniciar (desde el menú, la paleta o Ajustes) o en el siguiente arranque, si no hay otra ventana de Ascua abierta. Si al reiniciar para actualizar hay otra abierta, antes se pide confirmación, porque la actualización la cierra.

Para desactivarlo: Ajustes → Actualizaciones, o la variable de entorno `ASCUA_NO_UPDATE=1`. Con el ajuste apagado no se consulta nada, y una versión que ya estuviera descargada no se instala sola al arrancar (solo si lo pides con «reiniciar para actualizar»). Compilado desde el código (`cargo run`) no hay actualizaciones.

## Desinstalación

En Windows: Configuración → Aplicaciones → Aplicaciones instaladas → **Ascua** → Desinstalar. El desinstalador cierra Ascua si está abierto y quita el programa (`%LocalAppData%\AscuaBrowser`), sus accesos directos y su entrada en la lista de aplicaciones.

**No borra tus datos.** Se conservan:

- `%APPDATA%\ascua`: historial, marcadores, sesión, ajustes, cookies, caché, listas de bloqueo y registros.
- Los archivos que hayas descargado.
- El registro del instalador, en `%LocalAppData%\velopack`.

Para borrar tus datos, con Ascua cerrado, pega `%APPDATA%` en la barra de direcciones del Explorador de archivos y elimina la carpeta `ascua`. El registro del instalador es `%LocalAppData%\velopack\velopack_AscuaBrowser.log`.

Si usas la versión portable (`AscuaBrowser-win-Portable.zip`), no hay desinstalador: borra la carpeta donde la descomprimiste y, si quieres, `%APPDATA%\ascua`.

## Privacidad

Ascua no tiene telemetría ni analítica. Por su cuenta consulta GitHub para actualizarse y descarga las listas de bloqueo; las dos cosas se pueden desactivar en Ajustes. Los registros de diagnóstico no guardan direcciones completas y no anotan nada de las pestañas privadas. WebView2, el componente de Microsoft que pinta las páginas, tiene además su propio comportamiento de red. Los detalles están en la [política de privacidad](PRIVACY.es.md) ([in English](PRIVACY.md)).

## Code signing policy

Los binarios publicados **todavía no están firmados**, por eso Windows SmartScreen puede avisar al abrirlos. La firma de código gratuita para proyectos de código abierto de [SignPath Foundation](https://signpath.org/) aún no está concedida. Cuando lo esté, se aplicará esta atribución:

> Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

Roles del proyecto:

| Rol | Quién |
|---|---|
| Autor | [JuanManiglia](https://github.com/JuanManiglia) |
| Revisor | [JuanManiglia](https://github.com/JuanManiglia) |
| Aprobador de cada firma | [JuanManiglia](https://github.com/JuanManiglia) |

Miembros de la organización: <https://github.com/orgs/ascua-browser/people>. Política de privacidad: [PRIVACY.es.md](PRIVACY.es.md) ([in English](PRIVACY.md)). Política completa: [Code signing policy](https://ascua-browser.github.io/ascua/code-signing.html) ([in English](https://ascua-browser.github.io/ascua/en/code-signing.html)).

## Compilar

```
cargo run --release
```

Requisitos: Rust estable ≥ 1.95 (edition 2024), Windows 11 con runtime WebView2 Evergreen (ya viene con el sistema). Para medir la memoria, ver [RAM](#ram).

Para generar el instalador en local, `./scripts/pack.ps1` (requiere `vpk`). Los lanzamientos los publica `.github/workflows/release.yml` al subir un tag `vX.Y.Z` que coincida con la versión de `Cargo.toml`.

El icono y los PNG de la marca salen de los SVG de `assets/brand/`; tras cambiarlos, regenerarlos con `pwsh scripts/marca.ps1` (usa Edge sin interfaz).

## Documentación

El vault de diseño (visión, PRD, TRD, arquitectura, decisiones) vive en un repo/carpeta aparte: `BrowseRust/` (Obsidian). La fuente de verdad de decisiones es su `01-Vision/Decision-Log.md`.

## Licencia

[Mozilla Public License 2.0 (MPL-2.0)](LICENSE) — software libre, gratis para cualquier uso, con el código disponible en este repositorio.
