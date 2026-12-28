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

// Paleta de marca Ascua (brand book) — dirección "Voltage".
pub(crate) const BRAND_PRIMARY: egui::Color32 = egui::Color32::from_rgb(0x7c, 0x3a, 0xed);
pub(crate) const BRAND_ACCENT: egui::Color32 = egui::Color32::from_rgb(0xab, 0x55, 0xf7);
pub(crate) const BRAND_HOT: egui::Color32 = egui::Color32::from_rgb(0xec, 0x40, 0x99);
pub(crate) const BRAND_BG: egui::Color32 = egui::Color32::from_rgb(0x1e, 0x1b, 0x2e);
pub(crate) const BRAND_INK: egui::Color32 = egui::Color32::from_rgb(0xec, 0xe9, 0xf6);

/// Tema propio "Voltage": indigo profundo, acento morado eléctrico de marca.
pub(crate) fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();

    let bg = BRAND_BG;
    let field = egui::Color32::from_rgb(0x10, 0x0e, 0x18); // fondo de barra URL / inputs
    let raised = egui::Color32::from_rgb(0x2a, 0x25, 0x40); // superficie elevada / hover
    let accent = BRAND_PRIMARY;

    v.override_text_color = Some(BRAND_INK);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.window_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2b, 0x25, 0x40));
    v.extreme_bg_color = field;
    // Pestaña activa / selección: relleno morado sólido de marca.
    v.selection.bg_fill = accent;
    v.selection.stroke = egui::Stroke::new(1.0, BRAND_ACCENT);
    v.hyperlink_color = BRAND_ACCENT;
    v.widgets.noninteractive.bg_fill = bg;
    v.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = raised;
    v.widgets.hovered.weak_bg_fill = BRAND_ACCENT.linear_multiply(0.20);
    v.widgets.active.weak_bg_fill = BRAND_ACCENT.linear_multiply(0.32);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, BRAND_ACCENT.linear_multiply(0.5));
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = 7.into();
    }

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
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
