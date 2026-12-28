use eframe::egui;

// Glifos de Segoe Fluent Icons / Segoe MDL2 Assets (fuente del sistema Windows).
pub(crate) const ICON_BACK: char = '\u{E72B}';
pub(crate) const ICON_FORWARD: char = '\u{E72A}';
pub(crate) const ICON_REFRESH: char = '\u{E72C}';
pub(crate) const ICON_ADD: char = '\u{E710}';
pub(crate) const ICON_HISTORY: char = '\u{E81C}';
pub(crate) const ICON_SHIELD: char = '\u{EA18}';
pub(crate) const ICON_STAR: char = '\u{E734}';
pub(crate) const ICON_STAR_FILLED: char = '\u{E735}';
pub(crate) const ICON_FOLDER: char = '\u{E8B7}';
pub(crate) const ICON_MENU: char = '\u{E700}';
pub(crate) const ICON_LOCK: char = '\u{E72E}';
pub(crate) const ICON_GLOBE: char = '\u{E774}';
pub(crate) const ICON_INFO: char = '\u{E946}';
pub(crate) const ICON_PRIVATE: char = '\u{E727}';
/// Flecha hacia abajo sobre una bandeja.
pub(crate) const ICON_DOWNLOAD: char = '\u{E896}';

/// Carga Space Grotesk (fuente de marca, embebida) como fuente principal, y una
/// cadena de respaldo del sistema para cubrir lo que la marca no trae: símbolos,
/// acentos raros, CJK (títulos en japonés/chino/coreano) y emoji. Sin esto, esos
/// caracteres salen como cajas ▢ en el chrome. Devuelve si los iconos cargaron.
pub(crate) fn load_fonts(ctx: &egui::Context) -> bool {
    use std::sync::Arc;
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "space-grotesk".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/SpaceGrotesk.ttf"
        ))),
    );

    // Carga la primera ruta que exista; devuelve true si cargó.
    fn load(fonts: &mut egui::FontDefinitions, name: &str, paths: &[&str]) -> bool {
        for p in paths {
            if let Ok(bytes) = std::fs::read(p) {
                fonts
                    .font_data
                    .insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    }

    let segoe = load(&mut fonts, "segoe-ui", &["C:\\Windows\\Fonts\\segoeui.ttf"]);
    // Segoe UI Symbol: monocromo, cubre flechas, dingbats, símbolos misceláneos
    // y muchos emoji como contorno — lo que Space Grotesk y Segoe UI no traen.
    let symbol = load(
        &mut fonts,
        "segoe-symbol",
        &["C:\\Windows\\Fonts\\seguisym.ttf"],
    );
    let cjk = load(
        &mut fonts,
        "cjk",
        &[
            "C:\\Windows\\Fonts\\YuGothM.ttc",
            "C:\\Windows\\Fonts\\YuGothR.ttc",
            "C:\\Windows\\Fonts\\meiryo.ttc",
            "C:\\Windows\\Fonts\\msgothic.ttc",
            "C:\\Windows\\Fonts\\malgun.ttf",
            "C:\\Windows\\Fonts\\msyh.ttc",
        ],
    );
    let emoji = load(&mut fonts, "emoji", &["C:\\Windows\\Fonts\\seguiemj.ttf"]);

    let mut icons_loaded = false;
    if load(
        &mut fonts,
        "fluent-icons",
        &[
            "C:\\Windows\\Fonts\\SegoeIcons.ttf",
            "C:\\Windows\\Fonts\\segmdl2.ttf",
        ],
    ) {
        fonts.families.insert(
            egui::FontFamily::Name("icons".into()),
            vec!["fluent-icons".to_owned()],
        );
        icons_loaded = true;
    }

    // Cadena proporcional: marca primero (latino), luego respaldos por cobertura,
    // y al final los defaults de egui.
    let existing: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut chain = vec!["space-grotesk".to_owned()];
    if segoe {
        chain.push("segoe-ui".to_owned());
    }
    if symbol {
        chain.push("segoe-symbol".to_owned());
    }
    if cjk {
        chain.push("cjk".to_owned());
    }
    if emoji {
        chain.push("emoji".to_owned());
    }
    chain.extend(existing);
    fonts.families.insert(egui::FontFamily::Proportional, chain);

    ctx.set_fonts(fonts);
    icons_loaded
}

// Paleta de marca Ascua — "Brasa": carbón, naranja brasa y ámbar.
pub(crate) const BRAND_PRIMARY: egui::Color32 = egui::Color32::from_rgb(0xff, 0x5a, 0x1f);
pub(crate) const BRAND_ACCENT: egui::Color32 = egui::Color32::from_rgb(0xff, 0xb0, 0x20);
/// Solo para avisos, peligro e incógnito.
pub(crate) const BRAND_HOT: egui::Color32 = egui::Color32::from_rgb(0xe5, 0x43, 0x2d);
pub(crate) const BRAND_BG: egui::Color32 = egui::Color32::from_rgb(0x1a, 0x16, 0x13);
pub(crate) const BRAND_INK: egui::Color32 = egui::Color32::from_rgb(0xf3, 0xed, 0xe6);
/// Carbón: texto sobre `BRAND_PRIMARY` y sobre fondos claros.
pub(crate) const BRAND_CARBON: egui::Color32 = egui::Color32::from_rgb(0x16, 0x13, 0x0f);

// Superficies (de más oscura a más elevada).
/// Campo de URL y entradas de texto.
pub(crate) const SURFACE_FIELD: egui::Color32 = egui::Color32::from_rgb(0x0f, 0x0d, 0x0b);
/// Fondo de los paneles a pantalla completa.
pub(crate) const SURFACE_OVERLAY: egui::Color32 = egui::Color32::from_rgb(0x13, 0x10, 0x0e);
/// Menús de pestaña y de grupo.
pub(crate) const SURFACE_MENU: egui::Color32 = egui::Color32::from_rgb(0x20, 0x1b, 0x17);
/// Permisos y superficies elevadas.
pub(crate) const SURFACE_RAISED: egui::Color32 = egui::Color32::from_rgb(0x23, 0x1e, 0x1a);
/// Fondo de la pestaña activa.
pub(crate) const SURFACE_TAB_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0x2c, 0x25, 0x20);
pub(crate) const BORDER: egui::Color32 = egui::Color32::from_rgb(0x3a, 0x32, 0x2b);

// Estados de controles.
const HOVER_FILL: egui::Color32 = egui::Color32::from_rgb(0x55, 0x39, 0x1c);
const ACTIVE_FILL: egui::Color32 = egui::Color32::from_rgb(0x6b, 0x46, 0x20);
const HOVER_BORDER: egui::Color32 = egui::Color32::from_rgb(0x8a, 0x5c, 0x1c);

// Texto secundario.
/// Texto atenuado: ayudas, contadores, iconos neutros.
pub(crate) const TEXT_SOFT: egui::Color32 = egui::Color32::from_rgb(0x9a, 0x8f, 0x84);
/// Pestañas dormidas.
pub(crate) const TEXT_DORMANT: egui::Color32 = egui::Color32::from_rgb(0x8a, 0x7f, 0x74);
/// Título de pestañas privadas (rojo aclarado para que se lea como texto).
pub(crate) const TEXT_PRIVATE: egui::Color32 = egui::Color32::from_rgb(0xff, 0x6b, 0x55);

/// Tema propio "Brasa": carbón cálido con acento naranja de marca.
pub(crate) fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();

    // Sin `override_text_color`: pisaría el texto oscuro de lo seleccionado.
    // El color normal del texto va en `fg_stroke` de cada estado.
    v.weak_text_color = Some(TEXT_SOFT);
    v.panel_fill = BRAND_BG;
    v.window_fill = BRAND_BG;
    v.window_stroke = egui::Stroke::new(1.0, BORDER);
    v.extreme_bg_color = SURFACE_FIELD;
    // Selección: relleno naranja sólido de marca con texto carbón. egui usa este
    // mismo trazo como anillo de foco de los TextEdit; el visible lo pinta
    // `focus_ring`.
    v.selection.bg_fill = BRAND_PRIMARY;
    v.selection.stroke = egui::Stroke::new(1.0, BRAND_CARBON);
    v.hyperlink_color = BRAND_ACCENT;
    v.widgets.noninteractive.bg_fill = BRAND_BG;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    v.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = SURFACE_RAISED;
    v.widgets.open.weak_bg_fill = SURFACE_RAISED;
    v.widgets.open.bg_fill = SURFACE_RAISED;
    v.widgets.hovered.weak_bg_fill = HOVER_FILL;
    v.widgets.hovered.bg_fill = HOVER_FILL;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, HOVER_BORDER);
    v.widgets.active.weak_bg_fill = ACTIVE_FILL;
    v.widgets.active.bg_fill = ACTIVE_FILL;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, BRAND_ACCENT);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.fg_stroke.color = BRAND_INK;
        w.corner_radius = 7.into();
    }

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Anillo de foco naranja para un campo de texto (llamar tras añadirlo).
pub(crate) fn focus_ring(ui: &egui::Ui, resp: &egui::Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect,
            7.0,
            egui::Stroke::new(1.0, BRAND_PRIMARY),
            egui::StrokeKind::Inside,
        );
    }
}

/// Borde de un campo de texto sobre el fondo de los paneles, donde su relleno
/// casi no se distingue; naranja con el foco (llamar tras añadirlo).
pub(crate) fn field_outline(ui: &egui::Ui, resp: &egui::Response) {
    let color = if resp.has_focus() {
        BRAND_PRIMARY
    } else {
        BORDER
    };
    ui.painter().rect_stroke(
        resp.rect,
        7.0,
        egui::Stroke::new(1.0, color),
        egui::StrokeKind::Inside,
    );
}

// ---------- Logos de marca (PNG embebidos) ----------

/// Decodifica un PNG embebido a RGBA cuadrado de `size`px. None si no decodifica.
fn png_rgba(bytes: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((rgba.into_raw(), w, h))
}

/// Respaldo si un PNG no decodifica: cuadrado de color de marca.
fn solid_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let c = BRAND_PRIMARY;
    let px = [c.r(), c.g(), c.b(), 0xff];
    (px.repeat((size * size) as usize), size, size)
}

/// Icono de ventana (assets/icon-tile.png: icono sobre cuadrado oscuro).
pub(crate) fn window_icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    png_rgba(include_bytes!("../../assets/icon-tile.png"), size).unwrap_or_else(|| solid_rgba(size))
}

/// Logo de la barra de herramientas (assets/icon.png, fondo transparente).
pub(crate) fn toolbar_logo_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    png_rgba(include_bytes!("../../assets/icon.png"), size).unwrap_or_else(|| solid_rgba(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tamaños que lleva el icono del ejecutable y del instalador.
    const TAMANOS_ICO: [u32; 6] = [16, 24, 32, 48, 64, 256];
    const RUTA_ICO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ascua.ico");

    /// Un `.ico` con una entrada PNG por tamaño, del mismo dibujo que el icono
    /// de ventana.
    fn ico() -> Vec<u8> {
        let imagenes: Vec<Vec<u8>> = TAMANOS_ICO
            .iter()
            .map(|&lado| {
                let (rgba, w, h) = window_icon_rgba(lado);
                let mut png = std::io::Cursor::new(Vec::new());
                image::RgbaImage::from_raw(w, h, rgba)
                    .unwrap()
                    .write_to(&mut png, image::ImageFormat::Png)
                    .unwrap();
                png.into_inner()
            })
            .collect();
        // Cabecera: reservado, tipo icono y número de imágenes.
        let mut ico = vec![0, 0, 1, 0, TAMANOS_ICO.len() as u8, 0];
        let mut posicion = 6 + 16 * TAMANOS_ICO.len();
        for (&lado, png) in TAMANOS_ICO.iter().zip(&imagenes) {
            // En el directorio, 256 se escribe como 0.
            let byte = (lado % 256) as u8;
            ico.extend([byte, byte, 0, 0, 1, 0, 32, 0]);
            ico.extend((png.len() as u32).to_le_bytes());
            ico.extend((posicion as u32).to_le_bytes());
            posicion += png.len();
        }
        ico.extend(imagenes.concat());
        ico
    }

    /// Regenerar tras cambiar `assets/icon-tile.png`:
    /// `cargo test generar_ico -- --ignored`
    #[test]
    #[ignore = "escribe assets/ascua.ico"]
    fn generar_ico() {
        std::fs::write(RUTA_ICO, ico()).unwrap();
    }

    #[test]
    fn el_ico_versionado_trae_todos_los_tamanos() {
        let bytes = std::fs::read(RUTA_ICO).unwrap();
        assert_eq!(bytes[..6], [0, 0, 1, 0, 6, 0]);
        let tamanos: Vec<u32> = (0..6)
            .map(|i| match bytes[6 + 16 * i] {
                0 => 256,
                lado => u32::from(lado),
            })
            .collect();
        assert_eq!(tamanos, TAMANOS_ICO);
    }
}
