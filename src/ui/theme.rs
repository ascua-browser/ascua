use eframe::egui;

// Glifos de Segoe Fluent Icons / Segoe MDL2 Assets (fuente del sistema Windows).
pub(crate) const ICON_BACK: char = '\u{E72B}';
pub(crate) const ICON_FORWARD: char = '\u{E72A}';
pub(crate) const ICON_REFRESH: char = '\u{E72C}';
pub(crate) const ICON_HISTORY: char = '\u{E81C}';
pub(crate) const ICON_SHIELD: char = '\u{EA18}';
pub(crate) const ICON_STAR: char = '\u{E734}';
pub(crate) const ICON_STAR_FILLED: char = '\u{E735}';
pub(crate) const ICON_MENU: char = '\u{E700}';
pub(crate) const ICON_LOCK: char = '\u{E72E}';
pub(crate) const ICON_GLOBE: char = '\u{E774}';
pub(crate) const ICON_INFO: char = '\u{E946}';
/// Flecha hacia abajo sobre una bandeja.
pub(crate) const ICON_DOWNLOAD: char = '\u{E896}';
pub(crate) const ICON_ADD: char = '\u{E710}';
pub(crate) const ICON_CLOSE: char = '\u{E711}';
pub(crate) const ICON_SETTINGS: char = '\u{E713}';
pub(crate) const ICON_SEARCH: char = '\u{E721}';
pub(crate) const ICON_EDIT: char = '\u{E70F}';
pub(crate) const ICON_ENTER: char = '\u{E751}';
pub(crate) const ICON_COMMANDS: char = '\u{E756}';
pub(crate) const ICON_OPEN_OUT: char = '\u{E8A7}';
pub(crate) const ICON_FOLDER: char = '\u{E8B7}';
pub(crate) const ICON_MOVE: char = '\u{E8DE}';
pub(crate) const ICON_CHECK: char = '\u{E73E}';
pub(crate) const ICON_WARNING: char = '\u{E7BA}';
pub(crate) const ICON_SPEED: char = '\u{E916}';
pub(crate) const ICON_COLUMN: char = '\u{E89F}';
/// Luna: suspender.
pub(crate) const ICON_SLEEP: char = '\u{E708}';
pub(crate) const ICON_PAUSE: char = '\u{E769}';
pub(crate) const ICON_TRASH: char = '\u{E74D}';
pub(crate) const ICON_PLAY: char = '\u{E768}';
pub(crate) const ICON_REMOVE: char = '\u{E738}';
pub(crate) const ICON_PIN: char = '\u{E718}';
pub(crate) const ICON_UNDO: char = '\u{E7A7}';

/// Carga Space Grotesk (fuente de marca, embebida) como fuente principal, y una
/// cadena de respaldo del sistema para cubrir lo que la marca no trae: símbolos,
/// acentos raros, CJK (títulos en japonés/chino/coreano) y emoji. Sin esto, esos
/// caracteres salen como cajas ▢ en el chrome. Devuelve si los iconos cargaron.
pub(crate) fn load_fonts(ctx: &egui::Context) -> bool {
    use std::sync::Arc;
    let mut fonts = egui::FontDefinitions::default();

    // La fuente es variable: cada peso es la misma con otra coordenada `wght`.
    // `from_static` no copia los bytes, los tres comparten los del ejecutable.
    for (nombre, peso) in PESOS {
        let tweak = egui::FontTweak {
            coords: egui::epaint::text::VariationCoords::new([(b"wght", peso)]),
            ..Default::default()
        };
        fonts.font_data.insert(
            nombre.to_owned(),
            Arc::new(
                egui::FontData::from_static(include_bytes!("../../assets/SpaceGrotesk.ttf"))
                    .tweak(tweak),
            ),
        );
    }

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
    let mut chain = Vec::new();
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
    // Una familia por peso, cada una con los mismos respaldos; la proporcional
    // es la de 400.
    for (nombre, _) in PESOS {
        let mut cadena = vec![nombre.to_owned()];
        cadena.extend(chain.iter().cloned());
        let familia = if nombre == PESOS[0].0 {
            egui::FontFamily::Proportional
        } else {
            egui::FontFamily::Name(nombre.into())
        };
        fonts.families.insert(familia, cadena);
    }

    ctx.set_fonts(fonts);
    icons_loaded
}

const PESOS: [(&str, f32); 3] = [("sg-400", 400.0), ("sg-500", 500.0), ("sg-700", 700.0)];

/// Space Grotesk 500 (título de la pestaña activa).
pub(crate) fn peso_medio() -> egui::FontFamily {
    egui::FontFamily::Name(PESOS[1].0.into())
}

/// Space Grotesk 700 (marca, cabeceras de grupo, contadores).
pub(crate) fn peso_negrita() -> egui::FontFamily {
    egui::FontFamily::Name(PESOS[2].0.into())
}

// Disposición «Lateral»: franja superior, columna de pestañas y pie.
/// Fondo de la franja y de la columna; también el de la máscara de la esquina.
pub(crate) const FONDO: egui::Color32 = egui::Color32::from_rgb(0x0f, 0x0c, 0x0a);
/// Línea de 1 px que rodea la página por la columna y la franja.
pub(crate) const BORDE_PAGINA: egui::Color32 = egui::Color32::from_rgb(0x2e, 0x26, 0x20);
pub(crate) const INK: egui::Color32 = BRAND_INK;
pub(crate) const AMBAR: egui::Color32 = BRAND_ACCENT;
pub(crate) const BRASA: egui::Color32 = BRAND_PRIMARY;
pub(crate) const BRASA_OSCURA: egui::Color32 = egui::Color32::from_rgb(0xd4, 0x2a, 0x12);
pub(crate) const BRASA_CLARA: egui::Color32 = egui::Color32::from_rgb(0xff, 0xe2, 0xa0);
pub(crate) const LINEA: egui::Color32 = BORDER;
/// Título de las pestañas en reposo.
pub(crate) const TEXTO_PESTANA: egui::Color32 = egui::Color32::from_rgb(0xbe, 0xb3, 0xa8);
/// Iconos del pie.
pub(crate) const TEXTO_PIE: egui::Color32 = egui::Color32::from_rgb(0xcf, 0xc5, 0xba);
pub(crate) const TEXTO_MARCA: egui::Color32 = egui::Color32::from_rgb(0xb3, 0xa8, 0x9d);
pub(crate) const PESTANA_ACTIVA_IZQ: egui::Color32 = egui::Color32::from_rgb(0x43, 0x28, 0x1a);
pub(crate) const PESTANA_ACTIVA_DER: egui::Color32 = egui::Color32::from_rgb(0x2a, 0x1f, 0x18);
pub(crate) const PESTANA_ENCIMA: egui::Color32 = egui::Color32::from_rgb(0x23, 0x1d, 0x19);
/// Fondo de una pestaña fijada, arriba del degradado de la activa y la línea
/// que separa las fijadas de la lista.
pub(crate) const FIJADA: egui::Color32 = egui::Color32::from_rgb(0x1b, 0x16, 0x13);
pub(crate) const FIJADA_ACTIVA: egui::Color32 = egui::Color32::from_rgb(0x3d, 0x25, 0x17);
pub(crate) const BUSCADOR_FONDO: egui::Color32 = egui::Color32::from_rgb(0x19, 0x14, 0x11);
pub(crate) const BUSCADOR_BORDE: egui::Color32 = egui::Color32::from_rgb(0x2b, 0x23, 0x1d);
pub(crate) const LINEA_FIJADAS: egui::Color32 = egui::Color32::from_rgb(0x26, 0x1f, 0x1a);
pub(crate) const BOTON_X: egui::Color32 = egui::Color32::from_rgb(0x3a, 0x30, 0x2a);
pub(crate) const PIE: egui::Color32 = egui::Color32::from_rgb(0x1a, 0x15, 0x12);
pub(crate) const PIE_ACTIVO: egui::Color32 = egui::Color32::from_rgb(0x3d, 0x2a, 0x1d);
pub(crate) const ANILLO_PISTA: egui::Color32 = egui::Color32::from_rgb(0x4a, 0x3d, 0x32);
pub(crate) const BARRA_LISTA: egui::Color32 = egui::Color32::from_rgb(0x4d, 0x40, 0x37);
pub(crate) const URL_FONDO: egui::Color32 = egui::Color32::from_rgb(0x1c, 0x17, 0x14);
pub(crate) const URL_BORDE: egui::Color32 = egui::Color32::from_rgb(0x30, 0x27, 0x1f);
pub(crate) const ESCUDO_FONDO: egui::Color32 = egui::Color32::from_rgb(0x2a, 0x1e, 0x13);
// Paneles, ajustes y paleta.
pub(crate) const BOTON_FONDO: egui::Color32 = egui::Color32::from_rgb(0x2a, 0x23, 0x1e);
pub(crate) const BOTON_PANEL_ENCIMA: egui::Color32 = egui::Color32::from_rgb(0x3a, 0x30, 0x2a);
pub(crate) const BOTON_PANEL_BORDE: egui::Color32 = egui::Color32::from_rgb(0x4a, 0x3f, 0x36);
pub(crate) const LINEA_PANEL: egui::Color32 = egui::Color32::from_rgb(0x2d, 0x25, 0x1f);
pub(crate) const MENU_DESTACADO: egui::Color32 = egui::Color32::from_rgb(0x32, 0x24, 0x19);
/// Fondo del icono de una descarga.
pub(crate) const HUECO_ICONO: egui::Color32 = egui::Color32::from_rgb(0x16, 0x12, 0x0f);
pub(crate) const VERDE: egui::Color32 = egui::Color32::from_rgb(0x9e, 0xce, 0x6a);
pub(crate) const AJUSTES_FONDO: egui::Color32 = egui::Color32::from_rgb(0x18, 0x14, 0x11);
pub(crate) const AJUSTES_NAV: egui::Color32 = egui::Color32::from_rgb(0x14, 0x11, 0x10);
pub(crate) const AJUSTES_LINEA: egui::Color32 = egui::Color32::from_rgb(0x2e, 0x26, 0x21);
pub(crate) const AJUSTES_ACTIVA: egui::Color32 = egui::Color32::from_rgb(0x2e, 0x22, 0x1a);
pub(crate) const AJUSTES_TARJETA: egui::Color32 = egui::Color32::from_rgb(0x1f, 0x1a, 0x16);
pub(crate) const PALETA_FONDO: egui::Color32 = egui::Color32::from_rgb(0x21, 0x1b, 0x17);
pub(crate) const PALETA_BORDE: egui::Color32 = egui::Color32::from_rgb(0x47, 0x38, 0x2c);
pub(crate) const VELO_CENTRO: egui::Color32 = egui::Color32::from_rgb(0x2a, 0x1a, 0x11);
pub(crate) const VELO_BORDE: egui::Color32 = egui::Color32::from_rgb(0x13, 0x10, 0x0e);

/// Opacidad del rojo del fondo de una pestaña privada.
pub(crate) const TINTE_PRIVADA: f32 = 0.09;
/// Opacidad del color del grupo en el fondo de su sección.
pub(crate) const TINTE_GRUPO: f32 = 0.09;

/// Mezcla en espacio sRGB, como `color-mix` de las maquetas.
pub(crate) fn mezcla(fondo: egui::Color32, color: egui::Color32, parte: f32) -> egui::Color32 {
    let c = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * parte).round() as u8;
    egui::Color32::from_rgb(
        c(fondo.r(), color.r()),
        c(fondo.g(), color.g()),
        c(fondo.b(), color.b()),
    )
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
/// Pestañas dormidas y resumen del pie.
pub(crate) const TEXT_DORMANT: egui::Color32 = egui::Color32::from_rgb(0x85, 0x7a, 0x6f);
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
    // `field_outline`.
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

/// Borde de un campo de texto sobre el fondo de la columna, donde su relleno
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

/// Logo de la franja superior (assets/icon.png, fondo transparente).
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
