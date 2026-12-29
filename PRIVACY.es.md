# Política de privacidad de Ascua

*[Read in English](PRIVACY.md)*

Este documento describe Ascua 0.1.2, el navegador para Windows publicado en <https://github.com/ascua-browser/ascua>.

Ascua **no tiene telemetría, analítica ni informes de fallos propios**, no tiene cuentas de usuario y no sincroniza tus datos con ningún sitio. El proyecto no tiene servidores. Como cualquier navegador, usa la red para las páginas que visitas, y además hace algunas conexiones por su cuenta, que se detallan abajo.

Ascua se apoya en el runtime WebView2 de Microsoft, que tiene su propio comportamiento de red (ver [Microsoft WebView2](#microsoft-webview2)).

## Conexiones que Ascua hace por su cuenta

### 1. Comprobación y descarga de actualizaciones

| | |
|---|---|
| Destino | GitHub: `api.github.com` (lista de lanzamientos de `ascua-browser/ascua`) y los archivos de los lanzamientos alojados en GitHub |
| Motivo | Saber si hay una versión nueva y descargarla |
| Cuándo | Unos 30 segundos después de arrancar, luego cada 24 horas, y cuando lo pides en Ajustes. Solo en copias instaladas o descomprimidas desde un lanzamiento, no en las compiladas desde el código |
| Qué se envía | Una petición HTTPS corriente. Ascua no añade ningún identificador. Como en cualquier conexión, GitHub ve tu dirección IP y las cabeceras habituales |
| Cómo desactivarlo | Ajustes → desactiva "Buscar e instalar actualizaciones automáticamente", o define la variable de entorno `ASCUA_NO_UPDATE=1` |

Con el ajuste apagado no se consulta nada, pero una versión que ya estuviera descargada se instala en el siguiente arranque. `ASCUA_NO_UPDATE=1` también lo impide.

### 2. Listas de bloqueo de anuncios y rastreadores

| | |
|---|---|
| Destinos | `https://easylist.to/easylist/easylist.txt`<br>`https://easylist.to/easylist/easyprivacy.txt`<br>`https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt`<br>`https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json` |
| Motivo | Mantener al día las reglas y los scripts del bloqueador integrado |
| Cuándo | Al arrancar, si falta alguno de estos archivos o tiene más de 7 días |
| Qué se envía | Una descarga HTTPS corriente, a través del proxy del sistema de Windows si hay uno. Ascua no añade ningún identificador ni nada sobre tu navegación. El servidor ve tu dirección IP y las cabeceras habituales |
| Cómo desactivarlo | **Por ahora no hay ningún ajuste para desactivarlo.** Desactivar el bloqueo en un sitio no detiene la descarga |

### 3. Búsquedas

Lo que escribes en la barra de direcciones, la paleta de comandos o la página de nueva pestaña y no es una dirección se envía a tu buscador cuando lo confirmas. El predeterminado es DuckDuckGo; en Ajustes puedes elegir Google, Bing, Brave, Startpage o una URL propia. Las sugerencias de la barra salen de tu historial local: mientras escribes no se envía nada. Se aplica la política de privacidad del buscador.

### Todo lo demás

El resto del tráfico sale de lo que haces tú: las páginas que abres (incluidos sus iconos y demás recursos) y los archivos que descargas. Los accesos directos de la página de nueva pestaña (GitHub, YouTube, Claude, Reddit) solo conectan si pulsas en ellos.

## Datos que se guardan en tu equipo

Todo está en `%APPDATA%\ascua` (o en la carpeta que indique `ASCUA_DATA_DIR`, si la defines):

| Elemento | Contenido |
|---|---|
| `ascua.db` | Pestañas abiertas y grupos, historial, marcadores, ajustes, sitios donde desactivaste el bloqueo y la lista de descargas |
| `webview2-data\` | El perfil de WebView2: cookies, caché, almacenamiento de los sitios y los demás datos que guarda el runtime |
| `filters\` | Las listas de bloqueo descargadas |
| `logs\` | Registros de diagnóstico. **Contienen direcciones web**: las de las peticiones bloqueadas (recortadas) y las de las páginas que intentan abrir ventanas nuevas, **también las de pestañas privadas**. No se envían a ningún sitio y no se rotan ni se borran solos |

Fuera de esa carpeta:

- Los archivos descargados van a tu carpeta de Descargas o a la que elijas en Ajustes.
- El programa instalado, y los paquetes de actualización que descarga, están en `%LocalAppData%\AscuaBrowser`.
- El instalador y actualizador (Velopack) escribe su registro en `%LocalAppData%\velopack`.

**Las pestañas privadas** usan el modo InPrivate de WebView2: no se añaden al historial, a la sesión guardada ni a la lista de descargas, y sus cookies y su caché no se conservan. **No** quedan fuera de los registros de diagnóstico descritos arriba. Los marcadores que añadas y los archivos que descargues desde una pestaña privada se conservan. La navegación privada no te oculta de tu red, tu proveedor de internet ni los sitios que visitas.

### Borrar tus datos

Desde la aplicación puedes borrar las cookies de un sitio (panel de información del sitio), quitar marcadores y vaciar la lista de descargas. Ascua todavía no tiene un botón para borrar el historial ni los registros: para eliminarlo todo, cierra Ascua y borra `%APPDATA%\ascua`. Ver también [cómo desinstalar](README.md#desinstalación).

## Microsoft WebView2

Las páginas las pinta el runtime WebView2, un componente de Microsoft instalado en tu sistema. Tiene su propio comportamiento de red, por ejemplo mediante Microsoft Defender SmartScreen, y Ascua no controla lo que envía a Microsoft. Ascua arranca WebView2 con opciones dirigidas solo al consumo de memoria y no activa ni desactiva SmartScreen ni otros servicios de Microsoft. Consulta [Data and privacy in WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy), de Microsoft.

## Terceros

GitHub, EasyList, el buscador que elijas, los sitios que visites y Microsoft tratan las peticiones que reciben según sus propias políticas. La de GitHub es la [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

## Cambios y dudas

Los cambios de esta política quedan en el historial del repositorio. Las dudas se pueden plantear como [issue](https://github.com/ascua-browser/ascua/issues), que es público.
