//! Columna de pestañas: lista con grupos, «Nueva pestaña», resumen, descarga en
//! curso y los botones del pie. Plegada solo enseña iconos; en una ventana
//! estrecha ocupa el área de la página.

use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui;
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::downloads::Estado;
use crate::i18n::{self, Texto, t};
use crate::motor;
use crate::tabs::TabGroup;
use crate::ui::dibujo;
use crate::ui::theme::{
    AMBAR, ANILLO_PISTA, BARRA_LISTA, BOTON_X, BRAND_CARBON, BRAND_HOT, BRASA, BRASA_CLARA,
    BRASA_OSCURA, FONDO, ICON_BOOKMARKS, ICON_DOWNLOAD, ICON_HISTORY, ICON_MENU, ICON_PRIVATE, INK,
    LINEA, PESTANA_ACTIVA_DER, PESTANA_ACTIVA_IZQ, PESTANA_ENCIMA, PIE, PIE_ACTIVO, TEXT_DORMANT,
    TEXT_PRIVATE, TEXT_SOFT, TEXTO_PESTANA, TEXTO_PIE, TINTE_GRUPO, TINTE_PRIVADA, mezcla,
    peso_medio, peso_negrita,
};
use crate::util::short_host;

const ALTO_FILA: f32 = 34.0;
const RADIO_FILA: u8 = 9;
const HUECO_FILAS: f32 = 2.0;
/// Margen a los lados de la columna desplegada y plegada.
const MARGEN: f32 = 8.0;
const MARGEN_PLEGADA: f32 = 7.0;
const ALTO_DEGRADADO: f32 = 46.0;
const LADO_ICONO: f32 = 16.0;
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

/// Datos de una pestaña, copiados para no tener `self.tabs` prestado al pintar.
struct Fila {
    titulo: String,
    host: String,
    grupo: Option<u32>,
    favicon: Option<egui::TextureHandle>,
    interna: bool,
    activa: bool,
    dormida: bool,
    privada: bool,
    cargando: bool,
}

struct Lista {
    filas: Vec<Fila>,
    grupos: Vec<TabGroup>,
    plegada: bool,
    /// Lista de la ventana estrecha: elegir la activa también la cierra.
    en_pagina: bool,
    llevar_a_la_activa: bool,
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
        let pie = self.draw_footer(ui, interior, plegada);
        let zona_lista = Rect::from_min_max(
            interior.min,
            pos2(interior.right(), pie.max(interior.top())),
        );
        self.draw_list(ui, zona_lista, plegada, en_pagina, pending);
    }

    fn draw_list(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        plegada: bool,
        en_pagina: bool,
        pending: &mut Vec<Action>,
    ) {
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
                        titulo: t.titulo_visible(idioma).to_owned(),
                        host: if interna {
                            String::new()
                        } else {
                            short_host(&t.url)
                        },
                        grupo: t.group,
                        favicon: t.favicon.clone(),
                        interna,
                        activa: i == activa,
                        // Suspendida o nunca cargada (lazy): no gasta memoria.
                        dormida: i != activa && (t.suspended || t.live.is_none()),
                        privada: t.private,
                        cargando: t.live.is_some() && t.cargando.load(Ordering::Relaxed),
                    }
                })
                .collect(),
            grupos: self.tabs.groups_snapshot(),
            plegada,
            en_pagina,
            llevar_a_la_activa: std::mem::take(&mut self.scroll_to_active),
        };
        let elementos = agrupar(&lista.filas.iter().map(|f| f.grupo).collect::<Vec<_>>());

        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(zona));
        let salida = egui::ScrollArea::vertical()
            .id_salt(("pestanas", plegada, en_pagina))
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL)
            .show(&mut hijo, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, HUECO_FILAS);
                for elemento in &elementos {
                    match elemento {
                        Elemento::Suelta(i) => {
                            let ancho = ui.available_width();
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
                            self.draw_row(ui, rect, &lista, *i, 0.0, pending);
                        }
                        Elemento::Grupo(id, tabs) => {
                            self.draw_group(ui, &lista, *id, tabs, pending);
                        }
                    }
                }
                self.draw_new_tab_row(ui, plegada, pending);
            });

        let sobra = salida.content_size.y - salida.inner_rect.height();
        if sobra <= 0.5 {
            return;
        }
        let caja = salida.inner_rect;
        let desplazado = salida.state.offset.y;
        if sobra - desplazado > 0.5 {
            let velo = Rect::from_min_max(
                pos2(caja.left(), caja.bottom() - ALTO_DEGRADADO),
                caja.right_bottom(),
            );
            dibujo::degradado(
                ui.painter(),
                velo,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(FONDO.r(), FONDO.g(), FONDO.b(), 0),
                FONDO,
                true,
            );
        }
        let alto = (caja.height() * caja.height() / salida.content_size.y).max(24.0);
        let arriba = caja.top() + (caja.height() - alto) * (desplazado / sobra).clamp(0.0, 1.0);
        let barra = Rect::from_min_size(pos2(caja.right() + 3.0, arriba), vec2(3.0, alto));
        ui.painter().rect_filled(barra, 1.5, BARRA_LISTA);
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

        let alto = match (lista.plegada, grupo.collapsed) {
            (true, false) => 20.0,
            _ => 28.0,
        };
        let (cabecera, _) = ui.allocate_exact_size(vec2(ancho, alto), Sense::hover());
        let resp = ui.interact(cabecera, ui.id().with(("grupo", id)), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, grupo.name.clone())
        });
        if resp.clicked() {
            pending.push(Action::ToggleGroup(id));
        }
        if resp.secondary_clicked() {
            pending.push(Action::OpenGroupMenu(id));
        }
        let pintor = ui.painter().clone();
        let y = cabecera.center().y;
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
            } else {
                dibujo::punta(&pintor, pos2(cabecera.center().x, y), true, claro);
            }
            if resp.hovered() {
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
                cabecera.width() - 64.0,
            );
            dibujo::a_la_izquierda(&pintor, x + 19.0, y, nombre, claro);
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
                self.draw_row(ui, rect, lista, i, sangria, pending);
            }
            ui.add_space(if lista.plegada { 0.0 } else { 1.0 });
        }

        let abajo = ui.cursor().top() - if grupo.collapsed { HUECO_FILAS } else { 0.0 };
        let izquierda = ui.max_rect().left();
        let caja = Rect::from_min_max(pos2(izquierda, arriba), pos2(izquierda + ancho, abajo));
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
        let resp = ui.interact(rect, id, Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                fila.activa,
                fila.titulo.clone(),
            )
        });
        let encima = ui.rect_contains_pointer(rect);
        // El aspa se registra después que la fila: gana el clic sobre ella.
        let con_aspa = !lista.plegada && (fila.activa || encima);
        let caja_x =
            Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(18.0, 18.0));
        let aspa = con_aspa.then(|| ui.interact(caja_x, id.with("cerrar"), Sense::click()));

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
                pintor.text(
                    pos2(rect.right() - 8.0, rect.top() + 8.0),
                    egui::Align2::CENTER_CENTER,
                    "z",
                    egui::FontId::proportional(9.0),
                    TEXT_SOFT,
                );
            }
            if resp.hovered() {
                self.hover_hint = fila.titulo.clone();
            }
        } else {
            let x = centro_icono.x + LADO_ICONO / 2.0 + 10.0;
            let fin = if con_aspa {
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
            // Vaivén lento dentro del hueco del título.
            let recorrido = (rect.right() - 9.0 - desde - ancho).clamp(0.0, 40.0);
            let fase = (ui.input(|i| i.time) / 1.8).fract() as f32;
            let avance = 0.5 - 0.5 * (fase * std::f32::consts::TAU).cos();
            let linea = Rect::from_min_size(
                pos2(desde + recorrido * avance, rect.bottom() - 3.0),
                vec2(ancho, 2.0),
            );
            dibujo::linea_incandescente(&pintor, linea, BRASA, BRASA_CLARA);
            if ui.is_rect_visible(rect) {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
        }

        let mut cerrar = false;
        if let Some(x) = aspa {
            x.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::CerrarPestana))
            });
            if x.hovered() {
                pintor.rect_filled(caja_x, 5.0, BOTON_X);
                self.hover_hint = t(Texto::CerrarPestana).to_owned();
            }
            let tono = if x.hovered() { INK } else { TEXT_SOFT };
            dibujo::aspa(&pintor, caja_x.center(), 7.0, tono);
            cerrar = x.clicked();
        }
        if cerrar {
            pending.push(Action::CloseTab(i));
        } else if resp.clicked() && (!fila.activa || lista.en_pagina) {
            pending.push(Action::ActivateTab(i));
        } else if resp.secondary_clicked() {
            pending.push(Action::OpenTabMenu(i));
        }
    }

    /// Antifaz si es privada; si no, el favicon o la inicial del sitio.
    fn draw_site_icon(&mut self, ui: &egui::Ui, centro: egui::Pos2, fila: &Fila) {
        let pintor = ui.painter();
        let caja = Rect::from_center_size(centro, vec2(LADO_ICONO, LADO_ICONO));
        // Las dormidas, apagadas.
        let tinte = if fila.dormida {
            Color32::from_white_alpha(107)
        } else {
            Color32::WHITE
        };
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        if fila.privada {
            if self.icons_loaded {
                pintor.text(
                    centro,
                    egui::Align2::CENTER_CENTER,
                    ICON_PRIVATE,
                    egui::FontId::new(14.0, egui::FontFamily::Name("icons".into())),
                    TEXT_PRIVATE,
                );
            } else {
                pintor.circle_stroke(centro, 5.0, Stroke::new(1.5, TEXT_PRIVATE));
            }
        } else if let Some(tex) = &fila.favicon {
            pintor.image(tex.id(), caja, uv, tinte);
        } else if fila.interna
            && let Some(tex) = self.logo_texture(ui.ctx())
        {
            pintor.image(tex.id(), caja, uv, tinte);
        } else {
            let (letra, [r, g, b]) = inicial_de_sitio(&fila.host, &fila.titulo);
            let mut fondo = Color32::from_rgb(r, g, b);
            let mut tinta = BRAND_CARBON;
            if fila.dormida {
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
    }

    fn draw_new_tab_row(&mut self, ui: &mut egui::Ui, plegada: bool, pending: &mut Vec<Action>) {
        let ancho = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_FILA), Sense::hover());
        let resp = ui.interact(rect, ui.id().with("nueva"), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::NuevaPestana))
        });
        let pintor = ui.painter();
        let mut color = TEXT_SOFT;
        if resp.hovered() {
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
    fn draw_footer(&mut self, ui: &mut egui::Ui, interior: Rect, plegada: bool) -> f32 {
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
        if plegada {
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
        let (glifo, respaldo, ayuda, abierto) = match boton {
            BotonPie::Marcadores => (
                ICON_BOOKMARKS,
                "B",
                Texto::AyudaMarcadores,
                self.show_bookmarks,
            ),
            BotonPie::Historial => (ICON_HISTORY, "H", Texto::AyudaHistorial, self.show_history),
            BotonPie::Descargas => (
                ICON_DOWNLOAD,
                "D",
                Texto::AyudaDescargas,
                self.show_downloads,
            ),
            BotonPie::Menu => (ICON_MENU, "≡", Texto::Menu, self.show_menu),
        };
        let resp = ui.interact(rect, ui.id().with(("pie", glifo)), Sense::click());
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
        if self.icons_loaded {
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
