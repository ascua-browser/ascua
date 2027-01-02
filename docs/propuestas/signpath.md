# SignPath Foundation: notas para decidir y solicitar

Consultado el 2027-01-02. «Documentado» es lo que dice la fuente enlazada; lo marcado como **suposición** es lectura propia.

## Requisitos de admisión

Fuente: [condiciones](https://signpath.org/terms) (la página se declara borrador).

| Requisito | Estado | Nota |
|---|---|---|
| Sin malware ni programas no deseados | Cumple | |
| Licencia OSI en todos los componentes, sin doble licencia comercial | Dudoso | Ascua es MPL-2.0 y los crates declaran licencias libres. Las fuentes que trae `egui` (`epaint_default_fonts`) incluyen una con Ubuntu Font Licence, que no es OSI |
| Sin componentes propietarios (salvo bibliotecas del sistema) | Dudoso | `ascua.exe` enlaza el cargador de WebView2 de Microsoft (`WebView2LoaderStatic.lib`, binario que trae `webview2-com-sys`). Preguntarlo |
| Mantenido activamente | Cumple | |
| Ya publicado en la forma que se firmará | Cumple | Instalador 0.4.0 en GitHub |
| Funcionalidad descrita en la página de descarga | Cumple | Web y README |
| Reputación verificable para ejecutables | **No cumple** | Repositorio creado el 2026-12-29, 0 estrellas, 0 forks, descargas de unidades, un mantenedor |
| El equipo que firma es el que desarrolla | Cumple | |
| Firmar solo binarios construidos de código propio | Dudoso | `Update.exe`, el stub y `Setup.exe` son plantillas de Velopack (que las publica sin firmar) |
| Nombre y versión de producto fijados en los metadatos | Cumple en `ascua.exe`, stub y `Setup.exe`; no en `Update.exe` | `Update.exe` dice `Velopack 1.2.161` |
| Sin herramientas de intrusión | Cumple | |
| Privacidad: describirla; si se envían datos del usuario, mostrarla al instalar y poder desactivarlo | Dudoso | No hay telemetría y las conexiones propias se desactivan, pero el instalador no enseña la política. `PRIVACY.md` dice describir la 0.1.3: actualizarla antes de solicitar |
| Avisar de cambios en el sistema | Dudoso | El instalador de Velopack crea accesos directos y la entrada de desinstalación sin preguntar |
| Desinstalación | Cumple | |
| Autenticación en varios pasos (repositorio y SignPath) | GitHub cumple (la organización la exige); SignPath pendiente | |
| Roles de autor, revisor y aprobador | Cumple con esta rama | Una persona en los tres. La fuente no dice que haga falta más de una (**suposición**: es admisible) |
| Página «Code signing policy» con atribución, roles y privacidad | Preparada | Falta publicarla. Las notas de cada lanzamiento deberían enlazarla (la condición nombra las páginas de descarga) |
| Aprobación manual de cada versión; origen verificable | Preparado en la propuesta | |

La aceptación es discrecional y sin recurso.

## Campos del formulario

[signpath.org/apply](https://signpath.org/apply). \* = obligatorio según la etiqueta visible. No se ha rellenado nada.

| Campo | Qué poner o decidir |
|---|---|
| Project Name\* | Una búsqueda en Google debe identificar el proyecto |
| Repository URL\* | `https://github.com/ascua-browser/ascua` |
| Homepage URL\* | `https://ascua-browser.github.io/ascua/` |
| Download URL | La web; debe mencionar que se usa SignPath Foundation para firmar |
| Privacy Policy URL | `PRIVACY.md` en GitHub |
| Wikipedia URL | Vacío |
| Tagline\* | Una frase |
| Category\* | Lista: Accessibility, AI Tools, Audio, Developer Tools, Educational, Gaming, Graphics, Productivity, Science, Other |
| Description\* | Un párrafo, sin detalles de versión |
| Reputation\* | Pruebas de uso o confianza: prensa, descargas, métricas de GitHub, debates |
| Maintainer Type | «Individual maintainer(s)» |
| Build System\* | «GitHub Actions» |
| First Name\*, Last Name\*, Email\* | Datos de la cuenta que se creará (los pone el dueño) |
| Company Name | Vacío |
| Primary Discovery Channel\* y fuente exacta | Lo decide el dueño |
| Casilla\*: leído y aceptado el código de conducta; el certificado va a nombre de la Fundación y puede revocarse | La marca el dueño |
| Casilla\*: consentimiento para guardar datos personales | La marca el dueño |
| Casilla opcional: otras comunicaciones | |

El envío pasa por reCAPTCHA. No se documenta cuánto tarda la respuesta.

## Integración

- [GitHub Actions](https://docs.signpath.io/trusted-build-systems/github): `signpath/github-action-submit-signing-request@v3`; se sube el artefacto con `actions/upload-artifact` (v4 o posterior) y se pasa su `artifact-id`. Verificación de origen: en proyectos de código abierto todos los trabajos deben correr en ejecutores de GitHub. Hace falta añadir el sistema de construcción «GitHub.com» en la organización de SignPath.
- [Configuración de artefactos](https://docs.signpath.io/artifact-configuration/reference): XML; `authenticode-sign` y restricciones `product-name` y `product-version`. No hay tipo de archivo que abra el `Setup.exe` de Velopack para firmar lo de dentro (**suposición** a partir de la lista de tipos).
- [Velopack](https://docs.velopack.io/packaging/signing): `--signParams` (signtool), `--signTemplate` (comando externo con `{{file}}`), `--azureTrustedSignFile`, `--signExclude`, `--signParallel`. En [el código](https://github.com/velopack/velopack/blob/1.2.161/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs), `vpk pack` firma primero los ejecutables de la carpeta (`ascua.exe`, `Squirrel.exe` = `Update.exe`, stub), después crea el `.nupkg` y el portable, y al final firma `Setup.exe`.
- Como SignPath no firma en línea, [`release-firmado.yml`](release-firmado.yml) empaqueta dos veces y pide dos aprobaciones: ejecutables y, después, `Setup.exe`. Las dos pasadas de `vpk pack` con la plantilla se ensayaron en local sin firmar nada; la parte de SignPath no se puede probar sin cuenta. `Update.exe` queda sin firmar hasta que SignPath diga si lo admite.

## Editor y SmartScreen

- El certificado se emite a **SignPath Foundation**, que figura como editor ([condiciones](https://signpath.org/terms)).
- **Firmar no quita el aviso desde el primer día.** [Microsoft](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation): con certificado OV o EV el archivo aparece como no reconocido hasta acumular reputación, y EV ya no da paso libre. Sin firma, cada versión empieza de cero; firmando, la reputación del editor puede pasar a versiones nuevas. Smart App Control puede bloquear directamente lo no firmado sin reputación.

## Alternativas

| Opción | Precio | Quién puede | Fuente |
|---|---|---|---|
| SignPath Foundation | Gratis | Proyectos de código abierto que acepte | [condiciones](https://signpath.org/terms) |
| Azure Artifact Signing | Desde 9,99 USD/mes | Personas físicas: **solo EE. UU. y Canadá**. Organizaciones: EE. UU., Canadá, UE, Reino Unido, Australia, Nueva Zelanda, Japón, Corea del Sur, Singapur, Suiza, Noruega e Israel. Validación: 1 a 30 días hábiles | [requisitos](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart), [precio](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) |
| Certum Open Source, en la nube | 49 EUR | Solo personas físicas; el nombre lleva «Open Source Developer»; app móvil para el código de acceso (**suposición**: mal encaje con CI sin nadie delante) | [tienda](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) |
| Certum Open Source, código | 25 EUR, más tarjeta y lector propios | Igual | [tienda](https://shop.certum.eu/open-source-code-signing-code.html) |
| Certum estándar (de pago) | Desde 139 EUR, con tarjeta y lector | Personas u organizaciones | [tienda](https://shop.certum.eu/standard-code-signing-code.html) |

Los precios son los que mostraban las páginas al consultarlas; confirmarlos antes de comprar.
