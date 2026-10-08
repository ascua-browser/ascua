# 風 Kaze

Browser personal ligero para Windows 11: shell en Rust sobre el runtime **WebView2** del sistema (el Chromium de Edge, sin bundlear engine), con adblock nativo ([adblock-rust](https://github.com/brave/adblock-rust), el engine de Brave) y cero servicios de fondo.

**Objetivo medible:** 20-30% menos RAM que Brave con las mismas tabs, compatibilidad total.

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

### RAM

Con 8 tabs abiertas (7 suspendidas):

| Browser | RAM |
|---|---|
| Kaze | 1298 MB |
| Brave | 1714 MB |
| Chrome | 1929 MB |

Kaze usa un 24% menos de RAM que Brave en este escenario. Sin suspender pestañas, Kaze sube a 2103 MB (24% peor que Brave): por pestaña activa WebView2 es Chromium stock y no baja de Brave — el ahorro viene de suspender lo que no se está mirando.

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
| Ctrl+R / F5 | Recargar |
| Alt+← / Alt+→ | Atrás / adelante |

### Variables de entorno

| Variable | Default | Qué hace |
|---|---|---|
| `KAZE_SUSPEND_SECS` | 300 | Segundos de inactividad antes de suspender una pestaña |
| `KAZE_ADAPTIVE` | 1 | Ajusta la suspensión según la presión de RAM del sistema |
| `KAZE_ADAPTIVE_QUALITY` | 0 | Escala de rasterización adaptativa (off por defecto) |
| `KAZE_RENDERER_LIMIT` | 4 | Límite de procesos renderer (`--renderer-process-limit`) |
| `KAZE_LOAD_ALL` | — | Modo benchmark: carga todas las pestañas sin lazy |

### Pendiente

- Descargas con UI
- Zoom por sitio
- Tema claro
- Buscador configurable
- Páginas de error propias

## Compilar

```
cargo run --release
```

Requisitos: Rust estable ≥ 1.95 (edition 2024), Windows 11 con runtime WebView2 Evergreen (ya viene con el sistema). Para medir RAM, ver `bench/measure-ram.ps1`.

## Documentación

El vault de diseño (visión, PRD, TRD, arquitectura, decisiones) vive en un repo/carpeta aparte: `BrowseRust/` (Obsidian). La fuente de verdad de decisiones es su `01-Vision/Decision-Log.md`.

## Licencia

[PolyForm Small Business 1.0.0](LICENSE.md) — gratis para individuos y organizaciones de menos de 100 personas y menos de 1 M USD de ingresos anuales; por encima de eso, contactar al autor para una licencia comercial.
