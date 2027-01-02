# Política de privacidad de Ascua

*[Read in English](PRIVACY.md)*

Este documento describe Ascua 0.4.0, el navegador para Windows publicado en <https://github.com/ascua-browser/ascua>.

Ascua **no tiene telemetría, analítica ni informes de fallos propios**, no tiene cuentas de usuario y no sincroniza tus datos con ningún sitio. El proyecto no tiene servidores. Como cualquier navegador, usa la red para las páginas que visitas, y además hace algunas conexiones por su cuenta, que se detallan abajo.

Ascua se apoya en el runtime WebView2 de Microsoft, que tiene su propio comportamiento de red (ver [Microsoft WebView2](#microsoft-webview2)).

## Conexiones que Ascua hace por su cuenta

### 1. Comprobación y descarga de actualizaciones

| | |
|---|---|
| Destino | GitHub: `api.github.com` (lista de lanzamientos de `ascua-browser/ascua`) y los archivos de los lanzamientos alojados en GitHub |
| Motivo | Saber si hay una versión nueva y descargarla |
| Cuándo | Unos 30 segundos después de arrancar, luego cada 24 horas, al volver a activar el ajuste y cuando lo pides en Ajustes. Solo en copias instaladas o descomprimidas desde un lanzamiento, no en las compiladas desde el código |
| Qué se envía | Una petición HTTPS corriente. Ascua no añade ningún identificador. Como en cualquier conexión, GitHub ve tu dirección IP y las cabeceras habituales |
| Cómo desactivarlo | Ajustes → desactiva "Buscar e instalar actualizaciones automáticamente", o define la variable de entorno `ASCUA_NO_UPDATE=1` |

Con el ajuste apagado no se consulta nada, y una versión que ya estuviera descargada no se instala sola al arrancar: solo si lo pides con «reiniciar para actualizar».

### 2. Listas de bloqueo de anuncios y rastreadores

| | |
|---|---|
| Destinos | `https://easylist.to/easylist/easylist.txt`<br>`https://easylist.to/easylist/easyprivacy.txt`<br>`https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt`<br>`https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json` |
| Motivo | Mantener al día las reglas y los scripts del bloqueador integrado |
| Cuándo | Al arrancar, si falta alguno de estos archivos o tiene más de 7 días; también justo después de volver a activar el ajuste |
| Qué se envía | Una descarga HTTPS corriente, a través del proxy del sistema de Windows si hay uno. Ascua no añade ningún identificador ni nada sobre tu navegación. El servidor ve tu dirección IP y las cabeceras habituales |
| Cómo desactivarlo | Ajustes → Bloqueo de anuncios → desactiva "Actualizar las listas de bloqueo", o define la variable de entorno `ASCUA_NO_FILTER_UPDATE=1`. Desactivar el bloqueo en un sitio no detiene la descarga |

Apagado no se hace ninguna petición y se siguen usando las listas ya descargadas, por antiguas que sean. Si no hay ninguna descargada, las peticiones de red no se filtran y la aplicación lo dice.

### 3. Búsquedas

Lo que escribes en la barra de direcciones, la paleta de comandos o la página de nueva pestaña y no es una dirección se envía a tu buscador cuando lo confirmas. El predeterminado es DuckDuckGo; en Ajustes puedes elegir Google, Bing, Brave, Startpage o una URL propia. Las sugerencias de la barra salen de tu historial local: mientras escribes no se envía nada. Se aplica la política de privacidad del buscador.

### Asistente

Ascua no tiene IA propia y nunca envía por su cuenta el contenido de una página a nadie. Si eliges un asistente (ChatGPT, Claude o Grok), su web solo se abre cuando usas el botón del asistente, el atajo de teclado, un comando o el acceso de la nueva pestaña, con tu sesión, como cualquier otra. Se muestra en un panel lateral, o en una pestaña si la ventana es demasiado estrecha o lo pides.

Al preguntar desde la paleta de comandos, la pregunta va en la dirección que se carga, y algunas de esas webs la envían en cuanto se abre:

| Comando | Qué va en la dirección |
|---|---|
| Preguntar al asistente lo que has escrito | Tu texto, hasta 2000 caracteres |
| «Preguntar sobre esta página» | La dirección de la página sin usuario ni contraseña, con su ruta, consulta y fragmento. Nunca el contenido. Solo se ofrece en páginas web (`http` o `https`) de pestañas que no son privadas |

El asistente nunca es privado: usa las mismas cookies y caché que tus pestañas normales, también si preguntas lo que has escrito con una pestaña privada delante. Lo que ves en el panel lateral no se añade al historial de Ascua ni a la sesión guardada. Cuando el asistente se abre en una pestaña, es una pestaña normal: su dirección, que puede incluir tu pregunta, se guarda en el historial y en la sesión.

Se aplica la política de privacidad del asistente. Con «Ninguno» en Ajustes no hay botón, atajo, comandos, panel ni acceso en la nueva pestaña.

### Todo lo demás

El resto del tráfico sale de lo que haces tú: las páginas que abres (incluidos sus iconos y demás recursos) y los archivos que descargas. Los accesos directos de la página de nueva pestaña (GitHub, YouTube, Reddit y el asistente que elijas) solo conectan si pulsas en ellos.

## Comunicación dentro de tu equipo

Solo hay un Ascua en marcha por cada carpeta de datos. Si lo arrancas otra vez, por ejemplo al abrir con él un enlace o un archivo, el proceso nuevo le pasa al que ya está abierto lo que has pedido y termina. Usa un canal con nombre de Windows que rechaza las conexiones remotas: nada sale a la red. El mensaje solo lleva la dirección web o el archivo local que hay que abrir, o la petición de una pestaña nueva, y se abre en una pestaña normal.

Para no instalar una actualización con otra copia en marcha, Ascua también comprueba qué programas se están ejecutando en el equipo. Esa lista no se guarda ni se envía.

## Datos que se guardan en tu equipo

Todo está en `%APPDATA%\ascua` (o en la carpeta que indique `ASCUA_DATA_DIR`, si la defines):

| Elemento | Contenido |
|---|---|
| `ascua.db` | Pestañas abiertas y grupos, historial, marcadores, ajustes, sitios donde desactivaste el bloqueo y la lista de descargas |
| `webview2-data\` | El perfil de WebView2: cookies, caché, almacenamiento de los sitios y los demás datos que guarda el runtime |
| `filters\` | Las listas de bloqueo descargadas |
| `logs\` | Registros de diagnóstico. De las pestañas normales guardan **como mucho el nombre del host**, no direcciones completas, por ejemplo de las peticiones bloqueadas y de las páginas que abren ventanas nuevas. **De las pestañas privadas no se registra ninguna dirección, host ni título.** Cada archivo está limitado a 1 MB; al llenarse pasa a `<nombre>.1`, sustituyendo al anterior. No se envían a ningún sitio. Los registros que dejaron versiones anteriores, que podían contener direcciones completas, se vacían una vez al arrancar la 0.1.3 |

Si defines la variable de entorno `ASCUA_DEBUG_LOG_URLS=1`, pensada solo para depurar, los registros guardan las direcciones completas de las pestañas normales (nunca las de las privadas).

Fuera de esa carpeta:

- Los archivos descargados van a tu carpeta de Descargas o a la que elijas en Ajustes.
- El programa instalado, y los paquetes de actualización que descarga, están en `%LocalAppData%\AscuaBrowser`.
- El instalador y actualizador (Velopack) escribe su registro en `%LocalAppData%\velopack`.

**Las pestañas privadas** usan el modo InPrivate de WebView2: no se añaden al historial, a la sesión guardada ni a la lista de descargas, sus cookies y su caché no se conservan, y los registros de diagnóstico no anotan sus direcciones, hosts ni títulos. Si desactivas el bloqueo de un sitio desde una pestaña privada, el cambio dura hasta que cierras Ascua y no se guarda. Los marcadores que añadas y los archivos que descargues desde una pestaña privada se conservan. La navegación privada no te oculta de tu red, tu proveedor de internet ni los sitios que visitas.

### Borrar tus datos

Desde la aplicación puedes borrar las cookies de un sitio (panel de información del sitio), quitar marcadores y vaciar la lista de descargas. Ascua todavía no tiene un botón para borrar el historial ni los registros: para eliminarlo todo, cierra Ascua y borra `%APPDATA%\ascua`. Ver también [cómo desinstalar](README.md#desinstalación).

## Microsoft WebView2

Las páginas las pinta el runtime WebView2, un componente de Microsoft instalado en tu sistema. Tiene su propio comportamiento de red, por ejemplo mediante Microsoft Defender SmartScreen, y Ascua no controla lo que envía a Microsoft. Ascua arranca WebView2 con opciones dirigidas solo al consumo de memoria y no activa ni desactiva SmartScreen ni otros servicios de Microsoft. Consulta [Data and privacy in WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy), de Microsoft.

## Terceros

GitHub, EasyList, el buscador y el asistente que elijas, los sitios que visites y Microsoft tratan las peticiones que reciben según sus propias políticas. La de GitHub es la [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

## Cambios y dudas

Los cambios de esta política quedan en el historial del repositorio. Las dudas se pueden plantear como [issue](https://github.com/ascua-browser/ascua/issues), que es público.
