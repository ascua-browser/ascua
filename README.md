# 風 Kaze

Browser personal ligero para Windows 11: shell en Rust sobre el runtime **WebView2** del sistema (el Chromium de Edge, sin bundlear engine), con adblock nativo ([adblock-rust](https://github.com/brave/adblock-rust), el engine de Brave) y cero servicios de fondo.

**Objetivo medible:** 20-30% menos RAM que Brave con las mismas tabs, compatibilidad total.

## Estado

Fase 1 — prototipo de layout: ventana winit/eframe + franja egui + WebView2 como child HWND. Navega, redimensiona, respeta DPI. Nada más todavía.

## Compilar

```
cargo run
```

Requisitos: Rust estable, Windows 11 (el runtime WebView2 Evergreen ya viene con el sistema).

## Documentación

El vault de diseño (visión, PRD, TRD, arquitectura, decisiones) vive en un repo/carpeta aparte: `BrowseRust/` (Obsidian). La fuente de verdad de decisiones es su `01-Vision/Decision-Log.md`.

## Licencia

[PolyForm Small Business 1.0.0](LICENSE.md) — gratis para individuos y organizaciones de menos de 100 personas y menos de 1 M USD de ingresos anuales; por encima de eso, contactar al autor para una licencia comercial.
