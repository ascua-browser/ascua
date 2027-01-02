//! Columna de pestañas: lista con grupos, «Nueva pestaña», resumen, descarga en
//! curso y los botones del pie. Plegada solo enseña iconos; en una ventana
//! estrecha ocupa el área de la página.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui;
use egui::emath::GuiRounding as _;
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::downloads::Estado;
use crate::i18n::{self, Texto, t};
use crate::motor;
use crate::tabs::{Sonido, TabGroup};
use crate::ui::arrastre::{Pieza, Zonas, desplazamiento};
use crate::ui::buscador::{ALTO_BUSCADOR, coincidencias};
use crate::ui::dibujo;
use crate::ui::panel::desplazable_con_rueda;
use crate::ui::theme::{
    AMBAR, ANILLO_PISTA, BOTON_X, BRAND_CARBON, BRAND_HOT, BRASA, BRASA_CLARA, BRASA_OSCURA,
    FIJADA, FIJADA_ACTIVA, FONDO, ICON_DOWNLOAD, ICON_HISTORY, ICON_MENU, INK, LINEA,
    LINEA_FIJADAS, PESTANA_ACTIVA_DER, PESTANA_ACTIVA_IZQ, PESTANA_ENCIMA, PIE, PIE_ACTIVO,
    TEXT_DORMANT, TEXT_PRIVATE, TEXT_SOFT, TEXTO_PESTANA, TEXTO_PIE, TINTE_GRUPO, TINTE_PRIVADA,
    mezcla, peso_medio, peso_negrita,
};
use crate::util::short_host;

const ALTO_FILA: f32 = 34.0;
const RADIO_FILA: u8 = 9;
const HUECO_FILAS: f32 = 2.0;
/// Margen a los lados de la columna desplegada y plegada.
const MARGEN: f32 = 8.0;
const MARGEN_PLEGADA: f32 = 7.0;
const LADO_ICONO: f32 = 16.0;
const COLUMNAS_FIJADAS: usize = 4;
const ALTO_FIJADA_PLEGADA: f32 = 30.0;
/// Colores de la inicial de los sitios sin favicon.
const COLORES_SITIO: [[u8; 3]; 8] = [
    [0xd9, 0xd0, 0xc4],
    [0x7d, 0xcf, 0xff],
    [0x5a, 0xd1, 0xb8],
    [0xbb, 0x9a, 0xf7],
    [0xff, 0x8a, 0x65],
    [0x9e, 0xce, 0x6a],
    [0xe0, 0xaf, 0x68],
    [0xf5, 0x9b, 0xb5],
];

/// Lo que se pinta en la lista, en orden: pestañas sueltas y secciones de grupo
/// (con los índices de sus pestañas).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Elemento {
    Suelta(usize),
    Grupo(u32, Vec<usize>),
}

/// Reparte las pestañas (dado el grupo de cada una) en la lista: un grupo sale
/// donde está su primera pestaña y reúne todas las suyas.
pub(crate) fn agrupar(grupos: &[Option<u32>]) -> Vec<Elemento> {
    let mut lista: Vec<Elemento> = Vec::new();
    for (i, grupo) in grupos.iter().enumerate() {
        let Some(id) = *grupo else {
            lista.push(Elemento::Suelta(i));
            continue;
        };
        let seccion = lista.iter_mut().find_map(|e| match e {
            Elemento::Grupo(g, tabs) if *g == id => Some(tabs),
            _ => None,
        });
        match seccion {
            Some(tabs) => tabs.push(i),
            None => lista.push(Elemento::Grupo(id, vec![i])),
        }
    }
    lista
}

/// Si un grupo plegado tiene que avisar: alguna de sus pestañas se oye.
fn grupo_suena(mut sonidos: impl Iterator<Item = Sonido>) -> bool {
    sonidos.any(|s| s == Sonido::Sonando)
}

/// Inicial y color con los que se pinta un sitio sin favicon.
pub(crate) fn inicial_de_sitio(host: &str, titulo: &str) -> (char, [u8; 3]) {
    let base = if host.is_empty() { titulo } else { host };
    let letra = base
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or('·', |c| c.to_uppercase().next().unwrap_or(c));
    // FNV: el mismo sitio tiene siempre el mismo color.
    let semilla = base.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    (letra, COLORES_SITIO[semilla as usize % COLORES_SITIO.len()])
}

/// Icono de un sitio en 16×16: su imagen (favicon o logo) o, sin ella, la
/// inicial sobre su color.
pub(crate) fn pintar_sitio(
    pintor: &egui::Painter,
    centro: egui::Pos2,
    imagen: Option<&egui::TextureHandle>,
    host: &str,
    titulo: &str,
    dormida: bool,
) {
    let caja = Rect::from_center_size(centro, vec2(LADO_ICONO, LADO_ICONO));
    if let Some(tex) = imagen {
        // Las dormidas, apagadas.
        let tinte = if dormida {
            Color32::from_white_alpha(107)
        } else {
            Color32::WHITE
        };
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let caja = caja.round_to_pixels(pintor.ctx().pixels_per_point());
        pintor.image(tex.id(), caja, uv, tinte);
        return;
    }
    let (letra, [r, g, b]) = inicial_de_sitio(host, titulo);
    let mut fondo = Color32::from_rgb(r, g, b);
    let mut tinta = BRAND_CARBON;
    if dormida {
        let gris = ((u16::from(r) + u16::from(g) + u16::from(b)) / 3) as u8;
        fondo = mezcla(FONDO, Color32::from_gray(gris), 0.42);
        tinta = FONDO;
    }
    pintor.rect_filled(caja, 4.0, fondo);
    pintor.text(
        centro,
        egui::Align2::CENTER_CENTER,
        letra,
        egui::FontId::new(10.0, peso_negrita()),
        tinta,
    );
}

/// Altavoz pequeño sobre el icono de una pestaña, en una columna sin sitio para
/// su fila.
fn marca_de_sonido(pintor: &egui::Painter, centro: egui::Pos2, sonido: Sonido) {
    let (tachado, tono) = match sonido {
        Sonido::Ninguno => return,
        Sonido::Sonando => (false, AMBAR),
        Sonido::Silenciada => (true, TEXT_SOFT),
    };
    pintor.circle_filled(centro, 7.0, FONDO);
    dibujo::altavoz(pintor, centro, tachado, tono, 0.75);
}

/// Lo que hará el altavoz al pulsarlo.
fn ayuda_de_sonido(sonido: Sonido) -> Texto {
    if sonido == Sonido::Silenciada {
        Texto::QuitarSilencio
    } else {
        Texto::SilenciarPestana
    }
}

/// La «z» de una dormida cuando solo se ve su icono.
fn marca_dormida(pintor: &egui::Painter, rect: Rect) {
    pintor.text(
        pos2(rect.right() - 8.0, rect.top() + 8.0),
        egui::Align2::CENTER_CENTER,
        "z",
        egui::FontId::proportional(9.0),
        TEXT_SOFT,
    );
}

/// Línea de carga en el borde inferior, con un vaivén lento desde `desde`.
fn linea_de_carga(ui: &egui::Ui, rect: Rect, desde: f32, ancho: f32) {
    let recorrido = (rect.right() - 9.0 - desde - ancho).clamp(0.0, 40.0);
    let fase = (ui.input(|i| i.time) / 1.8).fract() as f32;
    let avance = 0.5 - 0.5 * (fase * std::f32::consts::TAU).cos();
    let linea = Rect::from_min_size(
        pos2(desde + recorrido * avance, rect.bottom() - 3.0),
        vec2(ancho, 2.0),
    );
    dibujo::linea_incandescente(ui.painter(), linea, BRASA, BRASA_CLARA);
    if ui.is_rect_visible(rect) {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

/// El hueco de «suelta aquí para fijar», cuando todavía no hay fijadas.
fn draw_pin_slot(ui: &egui::Ui, hueco: Rect, plegada: bool) {
    let pintor = ui.painter();
    pintor.rect_filled(hueco, f32::from(RADIO_FILA), FONDO);
    let esquinas = [
        hueco.left_top(),
        hueco.right_top(),
        hueco.right_bottom(),
        hueco.left_bottom(),
        hueco.left_top(),
    ];
    pintor.extend(egui::Shape::dashed_line(
        &esquinas,
        Stroke::new(1.0, TEXT_SOFT),
        4.0,
        3.0,
    ));
    if plegada {
        dibujo::mas(pintor, hueco.center(), 10.0, TEXT_SOFT);
        return;
    }
    let texto = dibujo::linea(
        pintor,
        t(Texto::SueltaParaFijar),
        egui::FontFamily::Proportional,
        12.0,
        TEXT_SOFT,
        hueco.width() - 16.0,
    );
    let x = hueco.center().x - texto.size().x / 2.0;
    dibujo::a_la_izquierda(pintor, x, hueco.center().y, texto, TEXT_SOFT);
}

/// Datos de una pestaña, copiados para no tener `self.tabs` prestado al pintar.
struct Fila {
    id: u64,
    titulo: String,
    host: String,
    grupo: Option<u32>,
    fijada: bool,
    favicon: Option<egui::TextureHandle>,
    interna: bool,
    activa: bool,
    dormida: bool,
    privada: bool,
    cargando: bool,
    sonido: Sonido,
}

struct Lista {
    filas: Vec<Fila>,
    grupos: Vec<TabGroup>,
    plegada: bool,
    /// Lista de la ventana estrecha: elegir la activa también la cierra.
    en_pagina: bool,
    llevar_a_la_activa: bool,
    /// Hay un menú contextual encima: las filas se pintan, pero no responden
    /// al ratón (un clic fuera de la tarjeta solo cierra el menú).
    inerte: bool,
    /// Se enseñan solo las coincidencias del buscador: elegir una lo vacía.
    filtrando: bool,
}

impl Lista {
    fn sentido(&self) -> Sense {
        if self.inerte {
            Sense::hover()
        } else {
            Sense::click()
        }
    }
}

/// El favicon reducido, otra vez en PNG: lo que se guarda pesa poco.
fn a_png(imagen: &image::RgbaImage) -> Option<Arc<[u8]>> {
    let mut png = std::io::Cursor::new(Vec::new());
    imagen.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner().into())
}

impl AscuaApp {
    /// Decodifica los favicons PNG que dejó WebView2 a texturas egui (una vez por cambio).
    pub(crate) fn decode_favicons(&mut self, ctx: &egui::Context) {
        for tab in self.tabs.tabs.iter_mut() {
            let png = tab.favicon_png.lock().unwrap().take();
            let Some(png) = png else { continue };
            if let Ok(img) = image::load_from_memory(&png) {
                let rgba = img
                    .resize_exact(32, 32, image::imageops::FilterType::Triangle)
                    .to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([32, 32], rgba.as_raw());
                self.favicon_seq += 1;
                tab.favicon_guardado = a_png(&rgba);
                tab.favicon = Some(ctx.load_texture(
                    format!("fav-{}", self.favicon_seq),
                    ci,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    /// Dibuja la columna llenando `ui`. `plegada`: solo iconos. `en_pagina`: es
    /// la lista de la ventana estrecha.
    pub(crate) fn draw_column(
        &mut self,
        ui: &mut egui::Ui,
        plegada: bool,
        en_pagina: bool,
        pending: &mut Vec<Action>,
    ) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, FONDO);
        let margen = if plegada { MARGEN_PLEGADA } else { MARGEN };
        let interior = Rect::from_min_max(
            pos2(area.left() + margen, area.top() + 4.0),
            pos2(area.right() - margen, area.bottom() - MARGEN),
        );
        let panel = self.panel_lateral();
        let pie = self.draw_footer(ui, interior, plegada, panel.is_some());
        let zona_lista = Rect::from_min_max(
            interior.min,
            pos2(interior.right(), pie.max(interior.top())),
        );
        if plegada || panel.is_some() {
            // Sin campo a la vista no hay foco que valga, ni plegada se filtra.
            self.filtro.con_foco = false;
        }
        if plegada {
            self.filtro.texto.clear();
        }
        self.zonas = Zonas {
            columna: area,
            rejilla_vertical: plegada,
            ..Default::default()
        };
        if panel.is_some() || self.hay_contextual() || self.filtro.filtrando() {
            // Sin la lista entera a la vista no se arrastra.
            self.arrastre = None;
        }
        if let Some(panel) = panel {
            self.draw_side_panel(ui, zona_lista, panel, pending);
        } else {
            // La fila que abrió el menú deja dicho dónde está.
            self.ancla_menu = None;
            self.draw_list(ui, zona_lista, plegada, en_pagina, pending);
            if self.hay_contextual() {
                self.draw_contextual(ui, zona_lista, pending);
            }
        }
    }

    fn draw_list(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        plegada: bool,
        en_pagina: bool,
        pending: &mut Vec<Action>,
    ) {
        let inerte = self.hay_contextual();
        // El campo antes que la lista: lo escrito vale ya en este cuadro.
        let arriba = zona;
        let zona = if plegada {
            zona
        } else {
            self.draw_search(ui, zona, inerte, pending)
        };
        let activa = self.tabs.active;
        let idioma = i18n::idioma();
        let lista = Lista {
            filas: self
                .tabs
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let interna = t.url == motor::NEWTAB_URL || t.url == motor::PRIVATE_NEWTAB_URL;
                    Fila {
                        id: t.id,
                        titulo: t.titulo_visible(idioma).to_owned(),
                        host: if interna {
                            String::new()
                        } else {
                            short_host(&t.url)
                        },
                        grupo: t.group,
                        fijada: t.pinned,
                        favicon: t.favicon.clone(),
                        interna,
                        activa: i == activa,
                        // Suspendida o nunca cargada (lazy): no gasta memoria.
                        dormida: i != activa && (t.suspended || t.live.is_none()),
                        privada: t.private,
                        cargando: t.live.is_some() && t.cargando.load(Ordering::Relaxed),
                        sonido: t.sonido(),
                    }
                })
                .collect(),
            grupos: self.tabs.groups_snapshot(),
            plegada,
            en_pagina,
            llevar_a_la_activa: std::mem::take(&mut self.scroll_to_active),
            inerte,
            filtrando: self.filtro.filtrando(),
        };
        if lista.filtrando {
            self.draw_matches(ui, zona, &lista, pending);
            return;
        }
        // Las fijadas son las primeras y van aparte, arriba de la lista.
        let fijadas = lista.filas.iter().take_while(|f| f.fijada).count();
        self.zonas.pestanas = lista.filas.len();
        self.zonas.fijadas = fijadas;
        let mut zona = self.draw_pinned(ui, zona, &lista, fijadas, pending);
        // Sin fijadas no hay rejilla donde soltar: mientras se arrastra, un
        // hueco ocupa el sitio del buscador (plegada, uno propio).
        if fijadas == 0 && self.arrastra_una_fijable() {
            let alto = if plegada {
                ALTO_FIJADA_PLEGADA
            } else {
                ALTO_BUSCADOR
            };
            let sobre = if plegada { zona } else { arriba };
            let hueco = Rect::from_min_size(sobre.min, vec2(sobre.width(), alto));
            draw_pin_slot(ui, hueco, plegada);
            self.zonas.rejilla = Some(hueco);
            if plegada {
                zona = zona.with_min_y((hueco.bottom() + 8.0).min(zona.bottom()));
            }
        }
        let grupos: Vec<_> = lista.filas.iter().skip(fijadas).map(|f| f.grupo).collect();
        let mut elementos = agrupar(&grupos);
        for elemento in &mut elementos {
            match elemento {
                Elemento::Suelta(i) => *i += fijadas,
                Elemento::Grupo(_, tabs) => tabs.iter_mut().for_each(|i| *i += fijadas),
            }
        }

        // La rueda tampoco: es de la tarjeta.
        let salt = ("pestanas", plegada, en_pagina);
        self.zonas.lista = zona;
        let arrastrado = self.arrastre.filter(|a| a.activo && a.fijo.is_none());
        desplazable_con_rueda(ui, zona, salt, FONDO, !lista.inerte, |ui| {
            if arrastrado.is_some()
                && let Some(raton) = ui.input(|i| i.pointer.latest_pos())
            {
                let paso = desplazamiento(raton, zona);
                if paso != 0.0 {
                    ui.scroll_with_delta(vec2(0.0, paso));
                }
            }
            ui.spacing_mut().item_spacing = vec2(0.0, HUECO_FILAS);
            for elemento in &elementos {
                match elemento {
                    Elemento::Suelta(i) => {
                        let ancho = ui.available_width();
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
                        let pieza = Pieza::Fila {
                            indice: *i,
                            grupo: None,
                        };
                        self.zonas.piezas.push((rect, pieza));
                        self.draw_row(ui, rect, &lista, *i, 0.0, pending);
                    }
                    Elemento::Grupo(id, tabs) => {
                        self.draw_group(ui, &lista, *id, tabs, pending);
                    }
                }
            }
            self.draw_new_tab_row(ui, &lista, pending);
        });
        self.seguir_arrastre(ui, pending);
    }

    /// Las pestañas que responden al buscador, en una sola lista: también las
    /// fijadas y las de grupos plegados.
    fn draw_matches(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        lista: &Lista,
        pending: &mut Vec<Action>,
    ) {
        let halladas = coincidencias(&self.tabs.tabs, &self.filtro.texto, i18n::idioma());
        self.filtro.seleccion = self.filtro.seleccion.min(halladas.len().saturating_sub(1));
        let elegida = halladas.get(self.filtro.seleccion).copied();
        let llevar = std::mem::take(&mut self.filtro.llevar_a_la_seleccion);
        let antes = pending.len();

        let salt = ("coincidencias", lista.en_pagina);
        desplazable_con_rueda(ui, zona, salt, FONDO, !lista.inerte, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, HUECO_FILAS);
            let ancho = ui.available_width();
            if halladas.is_empty() {
                let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
                let texto = dibujo::linea(
                    ui.painter(),
                    t(Texto::SinCoincidencias),
                    egui::FontFamily::Proportional,
                    12.5,
                    TEXT_SOFT,
                    ancho - 18.0,
                );
                let x = rect.left() + 9.0;
                dibujo::a_la_izquierda(ui.painter(), x, rect.center().y, texto, TEXT_SOFT);
            }
            for &i in &halladas {
                let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
                // El tinte dice de qué grupo es.
                let grupo = lista.filas[i].grupo;
                if let Some(g) = grupo.and_then(|id| lista.grupos.iter().find(|g| g.id == id)) {
                    let color = Color32::from_rgb(g.color[0], g.color[1], g.color[2]);
                    let tinte = mezcla(FONDO, color, TINTE_GRUPO);
                    ui.painter().rect_filled(rect, f32::from(RADIO_FILA), tinte);
                }
                self.draw_row(ui, rect, lista, i, 0.0, pending);
                if elegida == Some(i) {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(RADIO_FILA),
                        Stroke::new(1.0, AMBAR),
                        StrokeKind::Inside,
                    );
                    if llevar {
                        ui.scroll_to_rect(rect, None);
                    }
                }
            }
        });
        // Elegir una con el ratón también acaba la búsqueda.
        if pending[antes..]
            .iter()
            .any(|a| matches!(a, Action::ActivateTab(_)))
        {
            self.filtro.terminar();
        }
    }

    /// Cuadrícula de fijadas (una columna si está plegada) con su separador.
    /// Devuelve lo que queda de `zona` para la lista.
    fn draw_pinned(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        lista: &Lista,
        cuantas: usize,
        pending: &mut Vec<Action>,
    ) -> Rect {
        if cuantas == 0 {
            return zona;
        }
        let (columnas, alto, hueco) = if lista.plegada {
            (1, ALTO_FIJADA_PLEGADA, 3.0)
        } else {
            (COLUMNAS_FIJADAS, ALTO_FILA, 4.0)
        };
        let filas = cuantas.div_ceil(columnas);
        let natural = filas as f32 * (alto + hueco) - hueco;
        // Con muchas, se desplazan ellas: la lista conserva media columna.
        let visible = natural.min((zona.height() / 2.0).max(alto));
        let caja = Rect::from_min_size(zona.min, vec2(zona.width(), visible));
        let salt = ("fijadas", lista.plegada, lista.en_pagina);
        self.zonas.rejilla = Some(caja);
        desplazable_con_rueda(ui, caja, salt, FONDO, !lista.inerte, |ui| {
            let ancho = ui.available_width();
            let (area, _) = ui.allocate_exact_size(vec2(ancho, natural), Sense::hover());
            let lado = (ancho - (columnas - 1) as f32 * hueco) / columnas as f32;
            for i in 0..cuantas {
                let (columna, fila) = ((i % columnas) as f32, (i / columnas) as f32);
                let esquina = area.min + vec2(columna * (lado + hueco), fila * (alto + hueco));
                let rect = Rect::from_min_size(esquina, vec2(lado, alto));
                self.zonas.piezas.push((rect, Pieza::Fijada(i)));
                self.draw_pin(ui, rect, lista, i, pending);
            }
        });
        let linea = caja.bottom() + 8.0;
        ui.painter()
            .hline(zona.x_range(), linea, Stroke::new(1.0, LINEA_FIJADAS));
        zona.with_min_y((linea + 7.0).min(zona.bottom()))
    }

    /// Una fijada: solo su icono; el título sale en la barra al pasar.
    fn draw_pin(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        lista: &Lista,
        i: usize,
        pending: &mut Vec<Action>,
    ) {
        let fila = &lista.filas[i];
        let resp = ui.interact(rect, ui.id().with(("fijada", i)), lista.sentido());
        if !lista.inerte {
            self.vigilar_pulsacion(ui, &resp, fila.id);
        }
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                fila.activa,
                fila.titulo.clone(),
            )
        });
        // Con la columna desplegada, la marca de sonido de una fijada es un botón.
        let marca = rect.right_top() + vec2(-10.0, 10.0);
        let altavoz = (!lista.plegada && fila.sonido != Sonido::Ninguno).then(|| {
            let caja = Rect::from_center_size(marca, vec2(16.0, 16.0));
            ui.interact(caja, ui.id().with(("fijada-sonido", i)), lista.sentido())
        });
        if self.tab_menu == Some(i) {
            self.ancla_menu = Some(rect);
        }
        if fila.activa && lista.llevar_a_la_activa {
            ui.scroll_to_rect(rect, None);
        }
        let pintor = ui.painter().clone();
        let radio = CornerRadius::same(RADIO_FILA);
        if fila.activa {
            dibujo::degradado(
                &pintor,
                rect,
                radio,
                FIJADA_ACTIVA,
                PESTANA_ACTIVA_DER,
                true,
            );
            let filo = Rect::from_min_max(
                pos2(rect.left() + 5.0, rect.bottom() - 2.0),
                pos2(rect.right() - 5.0, rect.bottom()),
            );
            pintor.rect_filled(filo, 1.0, BRASA);
        } else {
            let encima = !lista.inerte && resp.hovered();
            let fondo = if encima { PESTANA_ENCIMA } else { FIJADA };
            pintor.rect_filled(rect, radio, fondo);
        }
        self.draw_site_icon(ui, rect.center(), fila);
        if lista.plegada && fila.dormida {
            marca_dormida(&pintor, rect);
        }
        if fila.cargando {
            linea_de_carga(ui, rect, rect.center().x - 10.0, 20.0);
        }
        let esquina = if lista.plegada {
            rect.right_bottom() - vec2(9.0, 9.0)
        } else {
            marca
        };
        marca_de_sonido(&pintor, esquina, fila.sonido);
        if !lista.inerte && (resp.hovered() || resp.contains_pointer()) {
            self.hover_hint = fila.titulo.clone();
        }
        let mut silenciar = false;
        if let Some(boton) = altavoz {
            let ayuda = ayuda_de_sonido(fila.sonido);
            boton.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(ayuda))
            });
            if !lista.inerte && boton.hovered() {
                self.hover_hint = t(ayuda).to_owned();
            }
            silenciar = boton.clicked();
        }
        if silenciar {
            pending.push(Action::ToggleMute(i));
        } else if resp.clicked() && (!fila.activa || lista.en_pagina) {
            pending.push(Action::ActivateTab(i));
        } else if resp.secondary_clicked() {
            pending.push(Action::OpenTabMenu(i));
        }
    }

    fn draw_group(
        &mut self,
        ui: &mut egui::Ui,
        lista: &Lista,
        id: u32,
        tabs: &[usize],
        pending: &mut Vec<Action>,
    ) {
        let Some(grupo) = lista.grupos.iter().find(|g| g.id == id) else {
            return;
        };
        let color = Color32::from_rgb(grupo.color[0], grupo.color[1], grupo.color[2]);
        let claro = mezcla(Color32::WHITE, color, 0.55);
        let ancho = ui.available_width();
        ui.add_space(3.0);
        let fondo = ui.painter().add(egui::Shape::Noop);
        let arriba = ui.cursor().top();
        if lista.plegada {
            ui.add_space(2.0);
        }

        // Plegado no se ven sus filas: el aviso va en la cabecera.
        let suena = grupo.collapsed && grupo_suena(tabs.iter().map(|&i| lista.filas[i].sonido));
        let alto = match (lista.plegada, grupo.collapsed) {
            (true, false) => 20.0,
            // La marca va debajo de la cuenta.
            (true, true) if suena => 42.0,
            _ => 28.0,
        };
        let (cabecera, _) = ui.allocate_exact_size(vec2(ancho, alto), Sense::hover());
        let resp = ui.interact(cabecera, ui.id().with(("grupo", id)), lista.sentido());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, grupo.name.clone())
        });
        if let (Some(&primera), Some(&ultima)) = (tabs.first(), tabs.last()) {
            let pieza = Pieza::Cabecera {
                grupo: id,
                primera,
                tras_ultima: ultima + 1,
                plegado: grupo.collapsed,
            };
            self.zonas.piezas.push((cabecera, pieza));
        }
        if resp.clicked() {
            pending.push(Action::ToggleGroup(id));
        }
        if resp.secondary_clicked() {
            pending.push(Action::OpenGroupMenu(id));
        }
        if self.group_menu == Some(id) || self.editing_group == Some(id) {
            self.ancla_menu = Some(cabecera);
        }
        let pintor = ui.painter().clone();
        let y = if lista.plegada && suena {
            cabecera.top() + 14.0
        } else {
            cabecera.center().y
        };
        let cuenta = tabs.len().to_string();
        let pastilla = |centro_x: f32| {
            let texto = dibujo::linea(&pintor, &cuenta, peso_medio(), 10.5, claro, 40.0);
            let caja = Rect::from_center_size(
                pos2(centro_x, y),
                vec2((texto.size().x + 10.0).max(20.0), 16.0),
            );
            pintor.rect_filled(caja, 8.0, mezcla(FONDO, color, 0.28));
            pintor.galley(caja.center() - texto.size() / 2.0, texto, claro);
        };
        if lista.plegada {
            if grupo.collapsed {
                pastilla(cabecera.center().x);
                if suena {
                    let centro = pos2(cabecera.center().x, cabecera.top() + 31.0);
                    dibujo::altavoz(&pintor, centro, false, AMBAR, 0.85);
                }
            } else {
                dibujo::punta(&pintor, pos2(cabecera.center().x, y), true, claro);
            }
            if resp.hovered() && !lista.inerte {
                self.hover_hint = grupo.name.clone();
            }
        } else {
            let x = cabecera.left() + 9.0;
            dibujo::punta(&pintor, pos2(x + 6.0, y), !grupo.collapsed, claro);
            let nombre = dibujo::linea(
                &pintor,
                &grupo.name,
                peso_negrita(),
                11.5,
                claro,
                cabecera.width() - if suena { 84.0 } else { 64.0 },
            );
            dibujo::a_la_izquierda(&pintor, x + 19.0, y, nombre, claro);
            if suena {
                let centro = pos2(cabecera.right() - 43.0, y);
                dibujo::altavoz(&pintor, centro, false, AMBAR, 0.9);
            }
            pastilla(cabecera.right() - 19.0);
        }

        if !grupo.collapsed {
            for &i in tabs {
                let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
                let (rect, sangria) = if lista.plegada {
                    (rect, 0.0)
                } else {
                    (rect.shrink2(vec2(3.0, 0.0)), 1.0)
                };
                let pieza = Pieza::Fila {
                    indice: i,
                    grupo: Some(id),
                };
                self.zonas.piezas.push((rect, pieza));
                self.draw_row(ui, rect, lista, i, sangria, pending);
            }
            ui.add_space(if lista.plegada { 0.0 } else { 1.0 });
        }

        let abajo = ui.cursor().top() - if grupo.collapsed { HUECO_FILAS } else { 0.0 };
        let izquierda = ui.max_rect().left();
        let caja = Rect::from_min_max(pos2(izquierda, arriba), pos2(izquierda + ancho, abajo));
        self.zonas.grupos.push((id, caja));
        let tinte = mezcla(FONDO, color, TINTE_GRUPO);
        if lista.plegada {
            // Tramo con el borde izquierdo del color del grupo.
            let borde = egui::Shape::rect_filled(caja, 8.0, color);
            let relleno = egui::Shape::rect_filled(
                caja.with_min_x(caja.left() + 3.0),
                CornerRadius {
                    nw: 6,
                    sw: 6,
                    ne: 8,
                    se: 8,
                },
                tinte,
            );
            ui.painter()
                .set(fondo, egui::Shape::Vec(vec![borde, relleno]));
        } else {
            ui.painter()
                .set(fondo, egui::Shape::rect_filled(caja, 11.0, tinte));
        }
        ui.add_space(3.0);
    }

    fn draw_row(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        lista: &Lista,
        i: usize,
        sangria: f32,
        pending: &mut Vec<Action>,
    ) {
        let fila = &lista.filas[i];
        let id = ui.id().with(("pestana", i));
        let resp = ui.interact(rect, id, lista.sentido());
        if !lista.inerte && !lista.filtrando {
            self.vigilar_pulsacion(ui, &resp, fila.id);
        }
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                fila.activa,
                fila.titulo.clone(),
            )
        });
        let encima = !lista.inerte && ui.rect_contains_pointer(rect);
        // El aspa se registra después que la fila: gana el clic sobre ella.
        let con_aspa = !lista.plegada && (fila.activa || encima);
        let caja_x =
            Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(18.0, 18.0));
        let aspa = con_aspa.then(|| ui.interact(caja_x, id.with("cerrar"), lista.sentido()));

        // El altavoz va a la izquierda del aspa o de las zetas, y como ella gana
        // el clic a la fila.
        let altavoz_x = if con_aspa {
            caja_x.left() - 11.0
        } else if fila.dormida {
            rect.right() - 9.0 - 30.0
        } else {
            rect.right() - 15.0
        };
        let altavoz = (!lista.plegada && fila.sonido != Sonido::Ninguno).then(|| {
            let caja = Rect::from_center_size(pos2(altavoz_x, rect.center().y), vec2(18.0, 18.0));
            (caja, ui.interact(caja, id.with("sonido"), lista.sentido()))
        });

        if self.tab_menu == Some(i) {
            self.ancla_menu = Some(rect);
        }
        if fila.activa && lista.llevar_a_la_activa {
            ui.scroll_to_rect(rect, None);
        }
        let pintor = ui.painter().clone();
        let radio = CornerRadius::same(RADIO_FILA);
        if fila.activa {
            let (izq, der) = if fila.privada {
                (
                    mezcla(FONDO, BRAND_HOT, 0.24),
                    mezcla(FONDO, BRAND_HOT, 0.14),
                )
            } else {
                (PESTANA_ACTIVA_IZQ, PESTANA_ACTIVA_DER)
            };
            dibujo::degradado(&pintor, rect, radio, izq, der, false);
            pintor.rect_stroke(
                rect,
                radio,
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(BRASA.r(), BRASA.g(), BRASA.b(), 41),
                ),
                StrokeKind::Inside,
            );
            let filo = Rect::from_min_max(
                pos2(rect.left(), rect.top() + 7.0),
                pos2(rect.left() + 3.0, rect.bottom() - 7.0),
            );
            let redondeo = CornerRadius {
                nw: 0,
                sw: 0,
                ne: 3,
                se: 3,
            };
            dibujo::degradado(&pintor, filo, redondeo, AMBAR, BRASA_OSCURA, true);
        } else if fila.privada {
            pintor.rect_filled(rect, radio, mezcla(FONDO, BRAND_HOT, TINTE_PRIVADA));
        } else if encima {
            pintor.rect_filled(rect, radio, PESTANA_ENCIMA);
        }

        let color = if fila.privada {
            TEXT_PRIVATE
        } else if fila.activa || encima {
            INK
        } else if fila.dormida {
            TEXT_DORMANT
        } else {
            TEXTO_PESTANA
        };
        let y = rect.center().y;
        let centro_icono = if lista.plegada {
            rect.center()
        } else {
            pos2(rect.left() + 9.0 + sangria + LADO_ICONO / 2.0, y)
        };
        self.draw_site_icon(ui, centro_icono, fila);

        if lista.plegada {
            if fila.dormida {
                marca_dormida(&pintor, rect);
            }
            let esquina = rect.right_bottom() - vec2(9.0, 9.0);
            marca_de_sonido(&pintor, esquina, fila.sonido);
            if resp.hovered() && !lista.inerte {
                self.hover_hint = fila.titulo.clone();
            }
        } else {
            let x = centro_icono.x + LADO_ICONO / 2.0 + 10.0;
            let fin = if altavoz.is_some() {
                altavoz_x - 9.0 - 8.0
            } else if con_aspa {
                caja_x.left() - 8.0
            } else if fila.dormida {
                rect.right() - 9.0 - 22.0
            } else {
                rect.right() - 9.0
            };
            let familia = if fila.activa {
                peso_medio()
            } else {
                egui::FontFamily::Proportional
            };
            let titulo = dibujo::linea(&pintor, &fila.titulo, familia, 13.0, color, fin - x);
            dibujo::a_la_izquierda(&pintor, x, y, titulo, color);
            if fila.dormida && !con_aspa {
                dibujo::zetas(&pintor, rect.right() - 9.0, y, TEXT_SOFT);
            }
        }

        if fila.cargando {
            let (desde, ancho) = if lista.plegada {
                (rect.left() + 11.0, 20.0)
            } else {
                (rect.left() + 35.0 + sangria, 104.0)
            };
            linea_de_carga(ui, rect, desde, ancho);
        }

        let mut silenciar = false;
        if let Some((caja, boton)) = altavoz {
            let ayuda = ayuda_de_sonido(fila.sonido);
            boton.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(ayuda))
            });
            let sobre = !lista.inerte && boton.hovered();
            if sobre {
                pintor.rect_filled(caja, 5.0, BOTON_X);
                self.hover_hint = t(ayuda).to_owned();
            }
            let (tachado, tono) = match fila.sonido {
                Sonido::Silenciada => (true, TEXT_DORMANT),
                _ => (false, AMBAR),
            };
            let tono = if sobre { INK } else { tono };
            dibujo::altavoz(&pintor, caja.center(), tachado, tono, 1.0);
            silenciar = boton.clicked();
        }

        let mut cerrar = false;
        if let Some(x) = aspa {
            x.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::CerrarPestana))
            });
            let sobre_aspa = !lista.inerte && x.hovered();
            if sobre_aspa {
                pintor.rect_filled(caja_x, 5.0, BOTON_X);
                self.hover_hint = t(Texto::CerrarPestana).to_owned();
            }
            let tono = if sobre_aspa { INK } else { TEXT_SOFT };
            dibujo::aspa(&pintor, caja_x.center(), 7.0, tono);
            cerrar = x.clicked();
        }
        if cerrar {
            pending.push(Action::CloseTab(i));
        } else if silenciar {
            pending.push(Action::ToggleMute(i));
        } else if resp.clicked() && (!fila.activa || lista.en_pagina || lista.filtrando) {
            pending.push(Action::ActivateTab(i));
        } else if resp.secondary_clicked() {
            pending.push(Action::OpenTabMenu(i));
        }
    }

    /// Antifaz si es privada; si no, el favicon o la inicial del sitio.
    fn draw_site_icon(&mut self, ui: &egui::Ui, centro: egui::Pos2, fila: &Fila) {
        if fila.privada {
            dibujo::antifaz(ui.painter(), centro, TEXT_PRIVATE);
            return;
        }
        let logo = if fila.favicon.is_none() && fila.interna {
            self.logo_texture(ui.ctx())
        } else {
            None
        };
        let imagen = fila.favicon.as_ref().or(logo.as_ref());
        pintar_sitio(
            ui.painter(),
            centro,
            imagen,
            &fila.host,
            &fila.titulo,
            fila.dormida,
        );
    }

    fn draw_new_tab_row(&mut self, ui: &mut egui::Ui, lista: &Lista, pending: &mut Vec<Action>) {
        let plegada = lista.plegada;
        let ancho = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
        self.zonas.piezas.push((rect, Pieza::Final));
        let resp = ui.interact(rect, ui.id().with("nueva"), lista.sentido());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::NuevaPestana))
        });
        let pintor = ui.painter();
        let mut color = TEXT_SOFT;
        if resp.hovered() && !lista.inerte {
            pintor.rect_filled(rect, f32::from(RADIO_FILA), PESTANA_ENCIMA);
            color = INK;
            self.hover_hint = t(Texto::AyudaNuevaPestana).to_owned();
        }
        if plegada {
            dibujo::mas(pintor, rect.center(), 10.0, color);
        } else {
            let y = rect.center().y;
            dibujo::mas(pintor, pos2(rect.left() + 15.0, y), 10.0, color);
            let atajo = pintor.layout_no_wrap(
                "Ctrl+T".to_owned(),
                egui::FontId::monospace(11.0),
                TEXT_SOFT,
            );
            let x_atajo = rect.right() - 9.0 - atajo.size().x;
            dibujo::a_la_izquierda(pintor, x_atajo, y, atajo, TEXT_SOFT);
            let x = rect.left() + 33.0;
            let texto = dibujo::linea(
                pintor,
                t(Texto::NuevaPestana),
                egui::FontFamily::Proportional,
                13.0,
                color,
                x_atajo - 8.0 - x,
            );
            dibujo::a_la_izquierda(pintor, x, y, texto, color);
        }
        if resp.clicked() {
            pending.push(Action::NewTab);
        }
    }

    /// Pie de la columna, de abajo arriba: botones, descarga en curso y resumen.
    /// Devuelve hasta dónde puede llegar la lista.
    fn draw_footer(
        &mut self,
        ui: &mut egui::Ui,
        interior: Rect,
        plegada: bool,
        solo_botones: bool,
    ) -> f32 {
        const CELDA: egui::Vec2 = vec2(36.0, 30.0);
        let alto = if plegada {
            // Cuatro botones en vertical, con 6 de margen y 4 entre ellos.
            4.0 * CELDA.y + 3.0 * 4.0 + 12.0
        } else {
            40.0
        };
        let caja = Rect::from_min_max(
            pos2(interior.left(), interior.bottom() - alto),
            interior.right_bottom(),
        );
        ui.painter().rect_filled(caja, 11.0, PIE);
        let paso = (caja.width() - 4.0 * CELDA.x) / 4.0;
        for (n, boton) in BotonPie::TODOS.into_iter().enumerate() {
            let n = n as f32;
            let centro = if plegada {
                pos2(caja.center().x, caja.top() + 6.0 + CELDA.y / 2.0 + n * 34.0)
            } else {
                // Repartidos como `space-around`.
                pos2(
                    caja.left() + paso / 2.0 + CELDA.x / 2.0 + n * (CELDA.x + paso),
                    caja.center().y,
                )
            };
            self.draw_footer_button(ui, Rect::from_center_size(centro, CELDA), boton);
        }
        if plegada || solo_botones {
            return caja.top() - 6.0;
        }

        let mut arriba = caja.top();
        if let Some(avance) = self.descargas.progreso_conjunto() {
            arriba = self.draw_download_line(ui, interior, arriba, avance);
        }
        // El resumen de las pestañas.
        let y = arriba - 7.0 - 8.0;
        if y - 8.0 > interior.top() {
            let texto = i18n::resumen_pestanas(
                i18n::idioma(),
                self.tabs.tabs.len() as u64,
                self.inactive_tab_count() as u64,
            );
            let galley = dibujo::linea(
                ui.painter(),
                &texto,
                egui::FontFamily::Proportional,
                11.0,
                TEXT_DORMANT,
                interior.width() - 18.0,
            );
            dibujo::a_la_izquierda(ui.painter(), interior.left() + 9.0, y, galley, TEXT_DORMANT);
        }
        y - 8.0 - 7.0
    }

    /// Nombre y porcentaje de lo que se está descargando, con su barra. Devuelve
    /// el borde superior de lo que ocupa.
    fn draw_download_line(
        &self,
        ui: &egui::Ui,
        interior: Rect,
        abajo: f32,
        avance: Option<f32>,
    ) -> f32 {
        let pintor = ui.painter();
        let izquierda = interior.left() + 9.0;
        let derecha = interior.right() - 9.0;
        let barra = Rect::from_min_max(pos2(izquierda, abajo - 11.0), pos2(derecha, abajo - 9.0));
        pintor.rect_filled(barra, 1.0, LINEA);
        // Sin totales conocidos, la barra entera a media intensidad.
        match avance {
            Some(f) => {
                let hecho = barra.with_max_x(barra.left() + barra.width() * f.clamp(0.0, 1.0));
                dibujo::degradado(
                    pintor,
                    hecho,
                    CornerRadius::same(1),
                    BRASA_OSCURA,
                    AMBAR,
                    false,
                );
            }
            None => {
                pintor.rect_filled(barra, 1.0, BRASA.gamma_multiply(0.5));
            }
        }
        let y = barra.top() - 5.0 - 8.0;
        let porcentaje = avance.map_or_else(
            || "…".to_owned(),
            |f| i18n::porcentaje(i18n::idioma(), (f * 100.0).floor() as u64),
        );
        let cifra = dibujo::linea(pintor, &porcentaje, peso_medio(), 11.0, AMBAR, 60.0);
        let ancho_cifra = cifra.size().x;
        dibujo::a_la_izquierda(pintor, derecha - ancho_cifra, y, cifra, AMBAR);
        let mut activas = self
            .descargas
            .lista
            .iter()
            .filter(|d| matches!(d.estado, Estado::EnCurso | Estado::Pausada));
        let nombre = match (activas.next(), activas.count()) {
            (Some(unica), 0) => unica.nombre(),
            (_, resto) => i18n::n_descargas(i18n::idioma(), resto as u64 + 1),
        };
        let nombre = dibujo::linea(
            pintor,
            &nombre,
            egui::FontFamily::Proportional,
            11.0,
            TEXT_SOFT,
            derecha - ancho_cifra - 8.0 - izquierda,
        );
        dibujo::a_la_izquierda(pintor, izquierda, y, nombre, TEXT_SOFT);
        y - 8.0 - 8.0
    }

    fn draw_footer_button(&mut self, ui: &mut egui::Ui, rect: Rect, boton: BotonPie) {
        // Los marcadores no tienen un glifo que se les parezca: se dibujan.
        let (glifo, respaldo, ayuda, abierto) = match boton {
            BotonPie::Marcadores => (' ', "", Texto::AyudaMarcadores, self.show_bookmarks),
            BotonPie::Historial => (ICON_HISTORY, "H", Texto::AyudaHistorial, self.show_history),
            BotonPie::Descargas => (
                ICON_DOWNLOAD,
                "D",
                Texto::AyudaDescargas,
                self.show_downloads,
            ),
            BotonPie::Menu => (ICON_MENU, "≡", Texto::Menu, self.show_menu),
        };
        let resp = ui.interact(rect, ui.id().with(("pie", respaldo)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(ayuda)));
        let mut color = TEXTO_PIE;
        let mut fondo = PIE;
        if abierto {
            fondo = PIE_ACTIVO;
            color = AMBAR;
        } else if resp.hovered() {
            fondo = PESTANA_ENCIMA;
            color = INK;
        }
        let pintor = ui.painter();
        pintor.rect_filled(rect, 8.0, fondo);
        if boton == BotonPie::Descargas
            && let Some(avance) = self.descargas.progreso_conjunto()
        {
            dibujo::anillo(
                pintor,
                rect.center(),
                11.0,
                avance.unwrap_or(1.0),
                ANILLO_PISTA,
                if avance.is_some() {
                    BRASA
                } else {
                    BRASA.gamma_multiply(0.5)
                },
            );
        }
        if boton == BotonPie::Marcadores {
            dibujo::marcapaginas(pintor, rect.center(), color);
        } else if self.icons_loaded {
            pintor.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                glifo,
                egui::FontId::new(13.0, egui::FontFamily::Name("icons".into())),
                color,
            );
        } else {
            pintor.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                respaldo,
                egui::FontId::proportional(13.0),
                color,
            );
        }
        if resp.hovered() {
            self.hover_hint = t(ayuda).to_owned();
        }
        if resp.clicked() {
            match boton {
                BotonPie::Marcadores => self.toggle_bookmarks(),
                BotonPie::Historial => self.toggle_history(),
                BotonPie::Descargas => self.toggle_downloads(),
                BotonPie::Menu => self.toggle_menu(),
            }
        }
    }

    /// Inactivas = suspendidas O nunca cargadas (lazy); ninguna gasta RAM.
    pub(crate) fn inactive_tab_count(&self) -> usize {
        let active = self.tabs.active;
        self.tabs
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != active && (t.suspended || t.live.is_none()))
            .count()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BotonPie {
    Marcadores,
    Historial,
    Descargas,
    Menu,
}

impl BotonPie {
    const TODOS: [Self; 4] = [
        Self::Marcadores,
        Self::Historial,
        Self::Descargas,
        Self::Menu,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::buscador::{ALTO_BUSCADOR, HUECO_BUSCADOR};

    #[test]
    fn sueltas_en_orden_y_cada_grupo_junto_donde_empieza() {
        let lista = agrupar(&[None, Some(1), None, Some(2), Some(1), None]);
        assert_eq!(
            lista,
            [
                Elemento::Suelta(0),
                Elemento::Grupo(1, vec![1, 4]),
                Elemento::Suelta(2),
                Elemento::Grupo(2, vec![3]),
                Elemento::Suelta(5),
            ]
        );
        assert_eq!(agrupar(&[]), []);
    }

    /// Columna de 248×900 sin ventana: 20 pestañas y, si se pide, el menú de la
    /// primera. Devuelve el ratón a la fila 17, lejos de la tarjeta.
    struct Banco {
        ctx: egui::Context,
        app: AscuaApp,
        reloj: f64,
    }

    /// Donde empieza lo que va bajo el buscador (la columna deja 4 px arriba).
    const ARRIBA: f32 = 4.0 + ALTO_BUSCADOR + HUECO_BUSCADOR;

    /// Centro de la fila `n`.
    fn centro_de_fila(n: usize) -> egui::Pos2 {
        let y = ARRIBA + n as f32 * (ALTO_FILA + HUECO_FILAS) + ALTO_FILA / 2.0;
        pos2(100.0, y)
    }

    impl Banco {
        fn nuevo(con_menu: bool) -> Self {
            let ctx = egui::Context::default();
            crate::ui::theme::load_fonts(&ctx);
            let mut app = AscuaApp::default();
            for n in 0..20 {
                let url = format!("https://sitio{n}.test/");
                app.tabs
                    .tabs
                    .push(crate::tabs::Tab::restored(&url, "Sitio"));
            }
            app.tab_menu = con_menu.then_some(0);
            let mut banco = Self {
                ctx,
                app,
                reloj: 0.0,
            };
            // Las fuentes entran en el primer cuadro y el ancla del menú en el
            // segundo.
            banco.cuadro(Vec::new());
            banco.cuadro(Vec::new());
            banco
        }

        /// Un cuadro con esos eventos: lo pedido y si alguna fila se resaltó.
        fn cuadro(&mut self, eventos: Vec<egui::Event>) -> (Vec<Action>, bool) {
            self.reloj += 0.1;
            let entrada = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(248.0, 900.0))),
                time: Some(self.reloj),
                events: eventos,
                ..Default::default()
            };
            let mut pendientes = Vec::new();
            let app = &mut self.app;
            let mut salida = self.ctx.run_ui(entrada, |ui| {
                app.collect_shortcuts(ui, &mut pendientes);
                let plegada = app.estado_disposicion().contextual;
                let plegada = app.columna_plegada() && !plegada;
                app.draw_column(ui, plegada, false, &mut pendientes);
            });
            // No hay quien suba las texturas: se descartan a propósito.
            salida.textures_delta.clear();
            let resaltada = salida
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == PESTANA_ENCIMA));
            (pendientes, resaltada)
        }

        fn clic(&mut self, en: egui::Pos2) -> Vec<Action> {
            let boton = |pressed| egui::Event::PointerButton {
                pos: en,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let mut pendientes = self
                .cuadro(vec![egui::Event::PointerMoved(en), boton(true)])
                .0;
            pendientes.extend(self.cuadro(vec![boton(false)]).0);
            pendientes
        }
    }

    #[test]
    fn sin_menu_la_fila_se_resalta_y_responde() {
        let mut banco = Banco::nuevo(false);
        let fila = centro_de_fila(17);
        banco.cuadro(vec![egui::Event::PointerMoved(fila)]);
        assert!(banco.cuadro(Vec::new()).1);
        assert!(matches!(banco.clic(fila)[..], [Action::ActivateTab(17)]));
    }

    #[test]
    fn con_menu_contextual_las_filas_no_responden_y_el_clic_solo_lo_cierra() {
        let mut banco = Banco::nuevo(true);
        let fila = centro_de_fila(17);
        banco.cuadro(vec![egui::Event::PointerMoved(fila)]);
        assert!(!banco.cuadro(Vec::new()).1);
        assert!(banco.app.tab_menu.is_some());
        // Donde estaría la ✕ de esa fila: tampoco.
        assert!(banco.clic(pos2(248.0 - MARGEN - 15.0, fila.y)).is_empty());
        assert!(banco.app.tab_menu.is_none());
    }

    #[test]
    fn las_fijadas_salen_en_cuadricula_y_la_lista_empieza_debajo() {
        let mut banco = Banco::nuevo(false);
        for i in 0..5 {
            banco.app.tabs.alternar_fijada(i);
        }
        banco.cuadro(Vec::new());
        // Cuatro por fila: la segunda de la primera fila y la primera de la segunda.
        let ancho = (248.0 - 2.0 * MARGEN - 3.0 * 4.0) / 4.0;
        let x = |columna: f32| MARGEN + columna * (ancho + 4.0) + ancho / 2.0;
        let y = |fila: f32| ARRIBA + fila * (ALTO_FILA + 4.0) + ALTO_FILA / 2.0;
        assert!(matches!(
            banco.clic(pos2(x(1.0), y(0.0)))[..],
            [Action::ActivateTab(1)]
        ));
        assert!(matches!(
            banco.clic(pos2(x(0.0), y(1.0)))[..],
            [Action::ActivateTab(4)]
        ));
        // Debajo del separador, la primera sin fijar.
        let lista = ARRIBA + 2.0 * ALTO_FILA + 4.0 + 15.0;
        assert!(matches!(
            banco.clic(pos2(100.0, lista + ALTO_FILA / 2.0))[..],
            [Action::ActivateTab(5)]
        ));
    }

    #[test]
    fn el_altavoz_silencia_sin_activar_la_pestana() {
        let mut banco = Banco::nuevo(false);
        banco.app.tabs.alternar_silencio(2);
        banco.cuadro(Vec::new());
        // En una fila dormida, a la izquierda de las zetas.
        let altavoz = pos2(248.0 - MARGEN - 39.0, centro_de_fila(2).y);
        assert!(matches!(banco.clic(altavoz)[..], [Action::ToggleMute(2)]));
        // En una fila sin sonido, ese punto es la fila.
        let sin = pos2(altavoz.x, centro_de_fila(3).y);
        assert!(matches!(banco.clic(sin)[..], [Action::ActivateTab(3)]));
        // En una fijada, la marca de la esquina.
        banco.app.tabs.alternar_fijada(2);
        banco.cuadro(Vec::new());
        let ancho = (248.0 - 2.0 * MARGEN - 3.0 * 4.0) / 4.0;
        let marca = pos2(MARGEN + ancho - 10.0, ARRIBA + 10.0);
        assert!(matches!(banco.clic(marca)[..], [Action::ToggleMute(0)]));
    }

    fn boton(en: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: en,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Pulsa en `desde`, lleva el ratón a `hasta` y suelta.
    fn arrastrar(banco: &mut Banco, desde: egui::Pos2, hasta: egui::Pos2) -> Vec<Action> {
        let mut pedido = banco
            .cuadro(vec![egui::Event::PointerMoved(desde), boton(desde, true)])
            .0;
        pedido.extend(banco.cuadro(vec![egui::Event::PointerMoved(hasta)]).0);
        pedido.extend(banco.cuadro(Vec::new()).0);
        pedido.extend(banco.cuadro(vec![boton(hasta, false)]).0);
        pedido
    }

    /// El único movimiento pedido: qué posición se llevaba y a dónde.
    fn movida(banco: &Banco, pedido: &[Action]) -> (usize, usize, Option<u32>, bool) {
        match *pedido {
            [Action::MoveTab(id, d)] => {
                let i = banco.app.tabs.index_of(id).unwrap();
                (i, d.indice, d.grupo, d.fijada)
            }
            _ => panic!("se esperaba un movimiento y hay {} acciones", pedido.len()),
        }
    }

    #[test]
    fn arrastrar_una_fila_la_mueve_y_no_la_activa() {
        let mut banco = Banco::nuevo(false);
        let hasta = centro_de_fila(5) + vec2(0.0, 8.0);
        let pedido = arrastrar(&mut banco, centro_de_fila(2), hasta);
        assert_eq!(movida(&banco, &pedido), (2, 6, None, false));
        assert!(banco.app.arrastre.is_none());
    }

    #[test]
    fn un_temblor_por_debajo_del_umbral_sigue_siendo_un_clic() {
        let mut banco = Banco::nuevo(false);
        let desde = centro_de_fila(2);
        let pedido = arrastrar(&mut banco, desde, desde + vec2(3.0, 3.0));
        assert!(matches!(pedido[..], [Action::ActivateTab(2)]));
    }

    #[test]
    fn soltar_fuera_de_la_columna_o_pulsar_escape_cancela() {
        let mut banco = Banco::nuevo(false);
        let desde = centro_de_fila(2);
        assert!(arrastrar(&mut banco, desde, pos2(600.0, desde.y)).is_empty());
        assert!(banco.app.arrastre.is_none());

        banco.cuadro(vec![egui::Event::PointerMoved(desde), boton(desde, true)]);
        let hasta = centro_de_fila(8);
        banco.cuadro(vec![egui::Event::PointerMoved(hasta)]);
        assert!(banco.app.arrastre.is_some_and(|a| a.activo));
        banco.cuadro(vec![tecla(egui::Key::Escape)]);
        assert!(banco.app.arrastre.is_none());
        assert!(banco.cuadro(vec![boton(hasta, false)]).0.is_empty());
    }

    #[test]
    fn arrastrar_al_hueco_de_arriba_fija_y_a_la_cabecera_de_grupo_agrupa() {
        let mut banco = Banco::nuevo(false);
        // Sin fijadas, el hueco sale donde el buscador.
        let pedido = arrastrar(&mut banco, centro_de_fila(4), pos2(100.0, 4.0 + 15.0));
        assert_eq!(movida(&banco, &pedido), (4, 0, None, true));

        let g = banco.app.tabs.create_group(0);
        banco.cuadro(Vec::new());
        // La cabecera del grupo es lo primero de la lista: por abajo, dentro.
        let cabecera = pos2(100.0, ARRIBA + 3.0 + 20.0);
        let desde = centro_de_fila(6) + vec2(0.0, 40.0);
        let pedido = arrastrar(&mut banco, desde, cabecera);
        let (_, indice, grupo, fijada) = movida(&banco, &pedido);
        assert_eq!((indice, grupo, fijada), (0, Some(g), false));
    }

    fn tecla(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Banco con el buscador enfocado y ese texto.
    fn buscando(texto: &str) -> Banco {
        let mut banco = Banco::nuevo(false);
        banco.app.tabs.tabs[3].title = "Árbol uno".to_owned();
        banco.app.tabs.tabs[12].title = "Arbol dos".to_owned();
        banco.app.filtro.enfocar = true;
        banco.cuadro(Vec::new());
        banco.cuadro(vec![egui::Event::Text(texto.to_owned())]);
        banco.cuadro(Vec::new());
        banco
    }

    #[test]
    fn lo_escrito_filtra_y_enter_activa_la_elegida() {
        let mut banco = buscando("arbol");
        assert_eq!(banco.app.filtro.texto, "arbol");
        banco.cuadro(vec![tecla(egui::Key::ArrowDown)]);
        let pedido = banco.cuadro(vec![tecla(egui::Key::Enter)]).0;
        assert!(matches!(
            pedido[..],
            [Action::ActivateTab(12), Action::FocusPage]
        ));
        assert!(banco.app.filtro.texto.is_empty());
        assert!(!banco.app.filtro.con_foco);
    }

    #[test]
    fn escape_vacia_el_buscador_y_devuelve_el_foco_a_la_pagina() {
        let mut banco = buscando("arbol");
        let pedido = banco.cuadro(vec![tecla(egui::Key::Escape)]).0;
        assert!(matches!(pedido[..], [Action::FocusPage]));
        assert!(banco.app.filtro.texto.is_empty());
    }

    #[test]
    fn con_texto_las_coincidencias_se_pulsan_en_una_sola_lista() {
        let mut banco = buscando("arbol");
        // Una está en un grupo plegado y la otra fijada: salen igual.
        let g = banco.app.tabs.create_group(12);
        banco.app.tabs.toggle_group(g);
        banco.app.tabs.alternar_fijada(3);
        banco.cuadro(Vec::new());
        let segunda = centro_de_fila(1);
        assert!(matches!(banco.clic(segunda)[..], [Action::ActivateTab(12)]));
        assert!(banco.app.filtro.texto.is_empty());
    }

    #[test]
    fn sin_coincidencias_no_hay_nada_que_activar() {
        let mut banco = buscando("zzz");
        assert!(banco.cuadro(vec![tecla(egui::Key::Enter)]).0.is_empty());
        assert!(banco.clic(centro_de_fila(0)).is_empty());
    }

    #[test]
    fn el_atajo_despliega_la_columna_plegada_solo_mientras_se_busca() {
        let mut banco = Banco::nuevo(false);
        banco.app.columna_forzada = Some(true);
        banco.cuadro(Vec::new());
        let atajo = egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT),
        };
        banco.cuadro(vec![atajo]);
        banco.cuadro(Vec::new());
        assert!(banco.app.filtro.desplegar && banco.app.filtro.con_foco);
        let pedido = banco.cuadro(vec![tecla(egui::Key::Escape)]).0;
        assert!(matches!(pedido[..], [Action::FocusPage]));
        assert!(!banco.app.filtro.desplegar);
        // Plegada no hay campo ni se filtra.
        banco.app.filtro.texto = "sitio".to_owned();
        banco.cuadro(Vec::new());
        assert!(banco.app.filtro.texto.is_empty());
    }

    #[test]
    fn un_grupo_avisa_solo_si_alguna_se_oye() {
        use Sonido::{Ninguno, Silenciada, Sonando};
        assert!(grupo_suena([Ninguno, Sonando].into_iter()));
        assert!(!grupo_suena([Ninguno, Silenciada].into_iter()));
        assert!(!grupo_suena(std::iter::empty()));
    }

    #[test]
    fn inicial_y_color_salen_del_host() {
        let (letra, color) = inicial_de_sitio("github.com", "Repositorio");
        assert_eq!(letra, 'G');
        assert_eq!(inicial_de_sitio("github.com", "Otra página"), ('G', color));
        // Sin host, el título; sin nada legible, un punto.
        assert_eq!(inicial_de_sitio("", "¿ñandú?").0, 'Ñ');
        assert_eq!(inicial_de_sitio("", "…").0, '·');
    }
}
