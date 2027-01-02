# Distribución: firma y winget

Estado al 2027-01-02, versión 0.4.0. **No se ha enviado, dado de alta ni aceptado nada.** Detalle: [SignPath](signpath.md), [winget](../../packaging/winget/README.md).

## Recomendación

1. **winget primero, ya.** No hay requisito documentado de firma, los manifiestos validan y no depende de tener reputación.
2. **SignPath más adelante.** Hoy falla el requisito de reputación (repositorio de cuatro días, sin estrellas) y el rechazo no admite recurso. Volver a mirarlo en unos meses, con usuarios, descargas y alguna mención externa (**suposición**: no hay un umbral publicado). Estar en winget suma descargas, pero no sustituye a lo demás.

## winget

| Requisito | Estado |
|---|---|
| Instalador EXE, silencioso, con URL HTTPS versionada del editor y SHA256 | Cumple |
| Manifiestos 1.28.0 | Cumple (`winget validate` correcto) |
| Instala y desinstala sin preguntar, para usuario | Cumple según el código de Velopack; sin probar en Sandbox |
| Firma | No se exige en la documentación consultada |
| Análisis antivirus y SmartScreen de la URL | Dudoso hasta enviarlo: un binario nuevo sin firma puede dar falso positivo |
| La aplicación arranca en la máquina de validación | Dudoso (**suposición**: la interfaz necesita OpenGL, que una máquina virtual puede no tener) |
| CLA de Microsoft | Pendiente, en persona |
| Identificador `AscuaBrowser.Ascua` libre | Cumple (ni manifiesto ni pull request encontrado) |

## SignPath

No cumple: reputación. Dudosos: cargador de WebView2 (propietario), fuente con licencia no OSI, firmar binarios de Velopack, política de privacidad en la instalación, cambios sin aviso. Pendientes: publicar la política de firma, actualizar `PRIVACY.md`, cuenta con doble factor. El resto se cumple.

## Qué tienes que hacer en persona, en orden

| Paso | Tiempo según la documentación |
|---|---|
| 1. Revisar esta rama y decidir si se publica (la web se sirve desde `docs/`, así que estas notas también quedarían visibles) | |
| 2. Probar los manifiestos en Windows Sandbox | |
| 3. Fork, pull request y CLA en `microsoft/winget-pkgs` | Sin plazo publicado; sin respuesta a una petición de cambios se cierra a los 10 días |
| 4. En cada versión: actualizar el manifiesto, a mano o con `wingetcreate` | |
| 5. Más adelante: actualizar `PRIVACY.md`, preguntar a SignPath por WebView2, la fuente y Velopack, y rellenar el formulario | Sin plazo publicado |
| 6. Si aceptan: doble factor, secreto y variable en GitHub, configuraciones de artefacto, activar `release-firmado.yml`, quitar el aviso de «aún sin firmar» | |
| 7. En cada versión firmada: aprobar dos peticiones | El flujo propuesto espera 2 h cada una |

Aunque se firme, SmartScreen seguirá avisando hasta que haya reputación, y el editor será «SignPath Foundation».
