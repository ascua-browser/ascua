//! Franja superior: marca y plegado sobre la columna, navegación, barra de
//! direcciones en píldora y botones de ventana. Lo que queda libre arrastra la
//! ventana (ver `ventana.rs`).

use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui;
use egui::emath::GuiRounding as _;
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::adblock;
use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Idioma, Texto, t};
use crate::memoria;
use crate::ui::dibujo;
use crate::ui::disposicion::{
    ANCHO_COLUMNA, ANCHO_PANEL, ANCHO_PLEGADA, ModoColumna, SEPARACION_ASISTENTE, UMBRAL_PLEGADA,
};
use crate::ui::theme::{
    AMBAR, BRAND_HOT, BRASA, ESCUDO_FONDO, ICON_ASSISTANT, ICON_BACK, ICON_FORWARD, ICON_GLOBE,
    ICON_INFO, ICON_LOCK, ICON_REFRESH, ICON_SETTINGS, ICON_SHIELD, ICON_STAR, ICON_STAR_FILLED,
    INK, PESTANA_ENCIMA, PIE_ACTIVO, TEXT_SOFT, TEXTO_MARCA, TEXTO_PIE, URL_BORDE, URL_FONDO,
    logo_rgba, peso_negrita,
};
use crate::util::{display_url, quality_factor};
use crate::ventana::{self, Area, Arrastre};

const MAX_SUGGESTIONS: usize = 8;
const ALTO_PILDORA: f32 = 32.0;
const ANCHO_MAXIMO_PILDORA: f32 = 600.0;
/// Alto de los botones de ventana, pegados al borde superior.
const ALTO_BOTONES_VENTANA: f32 = 36.0;
/// Ancho de la píldora que se protege cuando la columna se ensancha.
const PILDORA_COMODA: f32 = 260.0;
/// Lo que ocupan atrás, adelante y recargar, y los márgenes de la píldora.
const ANCHO_NAVEGACION: f32 = 100.0;
const MARGENES_PILDORA: f32 = 24.0;

/// Dónde empieza la navegación: tras la columna, salvo que eso dejara la barra
/// de direcciones sin sitio (un panel en una ventana estrecha); entonces se
/// monta sobre ella. `derecha` es donde empiezan los botones de ventana.
fn inicio_navegacion(ancho_columna: f32, derecha: f32) -> f32 {
    (ancho_columna + 4.0)
        .min(derecha - ANCHO_NAVEGACION - MARGENES_PILDORA - PILDORA_COMODA)
        .max(ANCHO_PLEGADA + 4.0)
}

/// Identificador fijo del campo de direcciones, para saber si tiene el foco
/// antes de dibujarlo.
fn id_barra() -> egui::Id {
    egui::Id::new("barra-de-direcciones")
}

/// Cómo se enseña una dirección sin el foco puesto: lo que va atenuado delante,
/// el host y lo que va atenuado detrás. `https://` se omite (lo dice el
/// candado).
pub(crate) fn partes_de_url(url: &str) -> (&str, &str, &str) {
    let (delante, resto) = if let Some(resto) = url.strip_prefix("https://") {
        ("", resto)
    } else if let Some(resto) = url.strip_prefix("http://") {
        ("http://", resto)
    } else {
        return ("", url, "");
    };
    let corte = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    let (host, detras) = resto.split_at(corte);
    (delante, host, if detras == "/" { "" } else { detras })
}

fn texto_de_url(url: &str, ancho: f32) -> egui::text::LayoutJob {
    let (delante, host, detras) = partes_de_url(url);
    let fuente = egui::FontId::proportional(13.0);
    let mut job = egui::text::LayoutJob::default();
    for (parte, color) in [(delante, TEXT_SOFT), (host, INK), (detras, TEXT_SOFT)] {
        job.append(parte, 0.0, egui::TextFormat::simple(fuente.clone(), color));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(ancho.max(0.0));
    job
}

/// Lo que dice la barra, atenuado, mientras se ve una página de Ascua en lugar
/// de la de la pestaña.
fn texto_de_pagina_interna(idioma: Idioma, nombre: Texto) -> String {
    format!(
        "{} · {}",
        i18n::en_idioma(idioma, nombre),
        i18n::en_idioma(idioma, Texto::PaginaDeAscua)
    )
}

/// Botón de la franja: fondo al pasar el ratón.
pub(crate) fn boton(
    ui: &egui::Ui,
    rect: Rect,
    nombre: &str,
    activo: bool,
) -> (egui::Response, Color32) {
    let resp = ui.interact(rect, ui.id().with(("franja", nombre)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, nombre));
    let mut color = INK;
    if activo {
        ui.painter().rect_filled(rect, 8.0, PIE_ACTIVO);
        color = AMBAR;
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, PESTANA_ENCIMA);
    }
    (resp, color)
}

impl AscuaApp {
    /// Logo de la marca a 16 puntos, dibujado al número exacto de píxeles de
    /// la escala actual y cacheado como textura.
    pub(crate) fn logo_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let lado = (16.0 * ctx.pixels_per_point()).round() as usize;
        if self
            .logo_textura
            .as_ref()
            .is_none_or(|tex| tex.size() != [lado, lado])
        {
            let rgba = logo_rgba(lado as u32)?;
            let img = egui::ColorImage::from_rgba_unmultiplied([lado, lado], &rgba);
            self.logo_textura =
                Some(ctx.load_texture("ascua-logo", img, egui::TextureOptions::LINEAR));
        }
        self.logo_textura.clone()
    }

    /// Glifo de la fuente de iconos del sistema, o su letra de respaldo.
    fn glifo(
        &self,
        ui: &egui::Ui,
        centro: egui::Pos2,
        glifo: char,
        respaldo: &str,
        color: Color32,
        tamano: f32,
    ) {
        let (texto, familia) = if self.icons_loaded {
            (glifo.to_string(), egui::FontFamily::Name("icons".into()))
        } else {
            (respaldo.to_owned(), egui::FontFamily::Proportional)
        };
        ui.painter().text(
            centro,
            egui::Align2::CENTER_CENTER,
            texto,
            egui::FontId::new(tamano, familia),
            color,
        );
    }

    fn ayuda_del_logo(&mut self) -> String {
        let idioma = i18n::idioma();
        let usada = self
            .memoria_usada()
            .map(|bytes| memoria::formatear(idioma, bytes));
        let calidad = self
            .adaptive_quality
            .then(|| (quality_factor(self.mem_load) * 100.0).round() as u64);
        i18n::resumen_logo(
            idioma,
            usada.as_deref(),
            memoria::aviso_equipo(self.mem_load),
            self.current_threshold.as_secs(),
            self.adaptive,
            calidad,
            self.inactive_tab_count() as u64,
        )
    }

    pub(crate) fn draw_strip(
        &mut self,
        ui: &mut egui::Ui,
        modo: ModoColumna,
        panel: Option<Rect>,
        pending: &mut Vec<Action>,
    ) {
        let franja = ui.max_rect();
        let y = franja.center().y;
        // Lo que no arrastra la ventana.
        let mut huecos: Vec<Rect> = Vec::new();
        let estrecha = modo == ModoColumna::Oculta;
        let ancho_boton = if estrecha {
            36.0
        } else if franja.width() < UMBRAL_PLEGADA {
            42.0
        } else {
            46.0
        };
        let botones_ventana = if self.custom_titlebar {
            3.0 * ancho_boton
        } else {
            0.0
        };
        let mut derecha = franja.right() - botones_ventana;
        // El botón del asistente, junto a los de la ventana.
        let asistente = self.asistente().activo().then(|| {
            derecha -= ancho_boton;
            Rect::from_center_size(pos2(derecha + ancho_boton / 2.0, y), vec2(32.0, 32.0))
        });

        let mut x = match modo {
            ModoColumna::Desplegada | ModoColumna::Panel => {
                let columna = if modo == ModoColumna::Panel {
                    ANCHO_PANEL
                } else {
                    ANCHO_COLUMNA
                };
                self.draw_brand(ui, franja, columna, &mut huecos, pending);
                franja.left() + inicio_navegacion(columna, derecha - franja.left())
            }
            ModoColumna::Plegada => {
                self.draw_folded_brand(ui, franja, &mut huecos);
                franja.left() + ANCHO_PLEGADA + 4.0
            }
            ModoColumna::Oculta => {
                let caja = Rect::from_center_size(pos2(franja.left() + 22.0, y), vec2(32.0, 32.0));
                self.draw_tab_count(ui, caja);
                huecos.push(caja);
                caja.right() + 2.0
            }
        };

        // Atrás, adelante y recargar.
        let vista = self.tabs.active_tab().and_then(|t| t.live.as_ref());
        let atras = vista.is_none_or(|v| v.puede_retroceder());
        let adelante = vista.is_none_or(|v| v.puede_avanzar());
        let ancho_nav = if estrecha { 30.0 } else { 32.0 };
        let botones = [
            (ICON_BACK, "<", Texto::Atras, Texto::AyudaAtras, atras),
            (
                ICON_FORWARD,
                ">",
                Texto::Adelante,
                Texto::AyudaAdelante,
                adelante,
            ),
            (
                ICON_REFRESH,
                "R",
                Texto::Recargar,
                Texto::AyudaRecargar,
                true,
            ),
        ];
        for (n, (glifo, respaldo, nombre, ayuda, disponible)) in botones.into_iter().enumerate() {
            // Sin sitio, «adelante» solo sale cuando sirve de algo.
            if estrecha && n == 1 && !disponible {
                continue;
            }
            let caja = Rect::from_min_size(pos2(x, y - 16.0), vec2(ancho_nav, 32.0));
            let (resp, color) = boton(ui, caja, t(nombre), false);
            let color = if disponible {
                color
            } else {
                color.gamma_multiply(0.3)
            };
            self.glifo(ui, caja.center(), glifo, respaldo, color, 13.0);
            if resp.hovered() {
                self.hover_hint = t(ayuda).to_owned();
            }
            if resp.clicked() {
                pending.push(match n {
                    0 => Action::Back,
                    1 => Action::Forward,
                    _ => Action::Reload,
                });
            }
            huecos.push(caja);
            x = caja.right() + if estrecha { 0.0 } else { 2.0 };
        }

        if self.custom_titlebar {
            let area = Rect::from_min_max(
                pos2(franja.right() - botones_ventana, franja.top()),
                pos2(franja.right(), franja.top() + ALTO_BOTONES_VENTANA),
            );
            self.draw_window_buttons(ui, area);
            huecos.push(area);
        }

        if let Some(caja) = asistente {
            let abierto = self.asistente_a_la_vista();
            let (resp, color) = boton(ui, caja, t(Texto::AbrirAsistente), abierto);
            self.glifo(ui, caja.center(), ICON_ASSISTANT, "IA", color, 14.0);
            if resp.hovered() {
                self.hover_hint = format!("{} (Ctrl+Shift+E)", t(Texto::AbrirAsistente));
            }
            if resp.clicked() {
                self.alternar_asistente(pending);
            }
            huecos.push(caja);
        }

        // Encima del panel, su rótulo y sus controles; la barra de direcciones
        // se queda sobre la página.
        if let Some(panel) = panel {
            self.draw_cabecera_asistente(ui, panel.left(), derecha, y, &mut huecos, pending);
            derecha = derecha.min(panel.left() - SEPARACION_ASISTENTE);
        }

        let margen = if estrecha { 2.0 } else { 6.0 };
        let libre = (derecha - margen - x - margen).max(0.0);
        let ancho = libre.min(ANCHO_MAXIMO_PILDORA);
        let pildora = Rect::from_min_size(
            pos2(x + margen + (libre - ancho) / 2.0, y - ALTO_PILDORA / 2.0),
            vec2(ancho, ALTO_PILDORA),
        );
        self.draw_address_bar(ui, pildora, pending);
        huecos.push(pildora);
        self.barra_rect = Some(pildora);

        if self.custom_titlebar {
            let ppp = ui.ctx().pixels_per_point();
            let fisica = |r: Rect| Area {
                izquierda: (r.left() * ppp).round() as i32,
                arriba: (r.top() * ppp).round() as i32,
                derecha: (r.right() * ppp).round() as i32,
                abajo: (r.bottom() * ppp).round() as i32,
            };
            ventana::fijar_arrastre(Arrastre {
                zona: fisica(franja),
                huecos: huecos.into_iter().map(fisica).collect(),
            });
        }
    }

    /// Logo, «ASCUA» y el botón de plegar, sobre la columna desplegada.
    fn draw_brand(
        &mut self,
        ui: &mut egui::Ui,
        franja: Rect,
        ancho_columna: f32,
        huecos: &mut Vec<Rect>,
        pending: &mut Vec<Action>,
    ) {
        let y = franja.center().y;
        let logo = Rect::from_min_size(pos2(franja.left() + 17.0, y - 8.0), vec2(16.0, 16.0));
        if let Some(tex) = self.logo_texture(ui.ctx()) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            // En píxeles enteros, para que no se emborrone.
            let pintado = logo.round_to_pixels(ui.ctx().pixels_per_point());
            ui.painter().image(tex.id(), pintado, uv, Color32::WHITE);
        }
        let resp = ui.interact(logo, ui.id().with("logo"), Sense::click());
        if resp.hovered() {
            self.hover_hint = self.ayuda_del_logo().replace('\n', "  ·  ");
        }
        if resp.clicked() {
            pending.push(Action::NewTab);
        }
        huecos.push(logo);

        let mut marca = egui::text::LayoutJob::default();
        marca.append(
            "ASCUA",
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(11.0, peso_negrita()),
                extra_letter_spacing: 3.5,
                color: TEXTO_MARCA,
                ..Default::default()
            },
        );
        let marca = ui.painter().layout_job(marca);
        dibujo::a_la_izquierda(ui.painter(), logo.right() + 9.0, y, marca, TEXTO_MARCA);

        // Un panel ensancha la columna también cuando está plegada: el botón
        // dice lo que hará, y sin sitio para desplegar no sale.
        if franja.width() < UMBRAL_PLEGADA {
            return;
        }
        let texto = if self.columna_plegada() {
            Texto::DesplegarColumna
        } else {
            Texto::PlegarColumna
        };
        let caja = Rect::from_center_size(
            pos2(franja.left() + ancho_columna - 24.0, y),
            vec2(26.0, 26.0),
        );
        let (resp, _) = boton(ui, caja, t(texto), false);
        let color = if resp.hovered() { INK } else { TEXT_SOFT };
        dibujo::icono_columna(ui.painter(), caja.center(), color);
        if resp.hovered() {
            self.hover_hint = format!("{} (Ctrl+Shift+L)", t(texto));
        }
        if resp.clicked() {
            self.alternar_columna();
        }
        huecos.push(caja);
    }

    /// Con la columna plegada no caben los dos: el logo hace de botón de
    /// desplegar (si la ventana deja sitio para desplegar).
    fn draw_folded_brand(&mut self, ui: &mut egui::Ui, franja: Rect, huecos: &mut Vec<Rect>) {
        let caja = Rect::from_center_size(
            pos2(franja.left() + ANCHO_PLEGADA / 2.0, franja.center().y),
            vec2(32.0, 32.0),
        );
        let desplegable = franja.width() >= UMBRAL_PLEGADA;
        let mut encima = false;
        if desplegable {
            let (resp, _) = boton(ui, caja, t(Texto::DesplegarColumna), false);
            encima = resp.hovered();
            if encima {
                self.hover_hint = format!("{} (Ctrl+Shift+L)", t(Texto::DesplegarColumna));
            }
            if resp.clicked() {
                self.alternar_columna();
            }
            huecos.push(caja);
        }
        if encima {
            dibujo::icono_columna(ui.painter(), caja.center(), INK);
        } else if let Some(tex) = self.logo_texture(ui.ctx()) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let logo = Rect::from_center_size(caja.center(), vec2(16.0, 16.0))
                .round_to_pixels(ui.ctx().pixels_per_point());
            ui.painter().image(tex.id(), logo, uv, Color32::WHITE);
        }
    }

    /// Ventana estrecha: botón con el número de pestañas que abre la lista.
    fn draw_tab_count(&mut self, ui: &mut egui::Ui, caja: Rect) {
        let abierta = self.lista_abierta;
        let (resp, color) = boton(ui, caja, t(Texto::PestanasAbiertas), abierta);
        let trazo = if abierta { color } else { TEXTO_PIE };
        let marco = Rect::from_center_size(caja.center(), vec2(21.0, 19.0));
        ui.painter()
            .rect_stroke(marco, 5.0, Stroke::new(1.6, trazo), StrokeKind::Inside);
        ui.painter().text(
            marco.center(),
            egui::Align2::CENTER_CENTER,
            self.tabs.tabs.len(),
            egui::FontId::new(10.0, peso_negrita()),
            color,
        );
        if resp.hovered() {
            self.hover_hint = t(Texto::PestanasAbiertas).to_owned();
        }
        if resp.clicked() {
            self.toggle_tab_list();
        }
    }

    /// La píldora: estado del sitio, dirección, marcador y bloqueador.
    fn draw_address_bar(&mut self, ui: &mut egui::Ui, pildora: Rect, pending: &mut Vec<Action>) {
        let id = id_barra();
        if self.focus_bar_next_frame {
            self.focus_bar_next_frame = false;
            ui.memory_mut(|m| m.request_focus(id));
        }
        // Clic en cualquier hueco de la píldora: a escribir. Va debajo de todo
        // lo demás, que gana el clic.
        if ui
            .interact(pildora, ui.id().with("pildora"), Sense::click())
            .clicked()
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let enfocada = ui.memory(|m| m.has_focus(id));
        ui.painter().rect(
            pildora,
            10.0,
            URL_FONDO,
            Stroke::new(1.0, if enfocada { BRASA } else { URL_BORDE }),
            StrokeKind::Inside,
        );
        let y = pildora.center().y;

        // Con Ajustes abierto no se está viendo la pestaña: ni su seguridad, ni
        // su marcador, ni su bloqueador.
        if self.show_settings {
            let centro = pos2(pildora.left() + 18.0, y);
            self.glifo(ui, centro, ICON_SETTINGS, "*", TEXT_SOFT, 12.0);
            let derecha = pildora.right() - 10.0;
            self.draw_url_field(ui, pildora.left() + 33.0, derecha, y, pending);
            return;
        }

        // Icono de seguridad del sitio (candado HTTPS / privado / globo).
        let (url, privada) = self
            .tabs
            .active_tab()
            .map(|t| (t.url.clone(), t.private))
            .unwrap_or_default();
        // `None`: privada, que lleva el antifaz dibujado.
        let (icono, color) = if privada {
            (None, BRAND_HOT)
        } else if url.starts_with("https://") {
            (Some(ICON_LOCK), TEXT_SOFT)
        } else if url.starts_with("http://") {
            (Some(ICON_INFO), BRAND_HOT)
        } else {
            (Some(ICON_GLOBE), TEXT_SOFT)
        };
        let caja = Rect::from_center_size(pos2(pildora.left() + 18.0, y), vec2(24.0, 24.0));
        let (resp, _) = boton(ui, caja, t(Texto::InformacionDelSitio), self.show_site_info);
        match icono {
            Some(icono) => self.glifo(ui, caja.center(), icono, "*", color, 12.0),
            None => dibujo::antifaz(ui.painter(), caja.center(), color),
        }
        if resp.hovered() {
            self.hover_hint = t(Texto::InformacionDelSitio).to_owned();
        }
        if resp.clicked() {
            let abrir = !self.show_site_info;
            self.close_overlays();
            self.show_site_info = abrir;
        }

        // De derecha a izquierda: escudo, estrella y el texto en lo que quede.
        let mut derecha = self.draw_adblock_badge(ui, pildora, pending);

        let guardada = url.starts_with("http")
            && self
                .storage
                .as_ref()
                .is_some_and(|s| s.bookmark_id(&url).is_some());
        let caja = Rect::from_center_size(pos2(derecha - 12.0, y), vec2(24.0, 24.0));
        let ayuda = if guardada {
            Texto::AyudaQuitarMarcador
        } else {
            Texto::AyudaGuardarMarcador
        };
        let (resp, _) = boton(ui, caja, t(ayuda), false);
        if guardada {
            self.glifo(ui, caja.center(), ICON_STAR_FILLED, "*", AMBAR, 12.0);
        } else {
            self.glifo(ui, caja.center(), ICON_STAR, "*", TEXT_SOFT, 12.0);
        }
        if resp.hovered() {
            self.hover_hint = t(ayuda).to_owned();
        }
        if resp.clicked() {
            pending.push(Action::ToggleBookmark);
        }
        derecha = caja.left() - 6.0;

        self.draw_url_field(ui, pildora.left() + 33.0, derecha, y, pending);
    }

    fn draw_url_field(
        &mut self,
        ui: &mut egui::Ui,
        izquierda: f32,
        derecha: f32,
        y: f32,
        pending: &mut Vec<Action>,
    ) {
        let id = id_barra();
        let enfocada = ui.memory(|m| m.has_focus(id));
        let ancho = (derecha - izquierda).max(0.0);
        let campo = Rect::from_min_max(pos2(izquierda, y - 9.0), pos2(derecha, y + 9.0));

        // Sin el foco, encima del campo (invisible) va el aviso, la ayuda o el
        // título bajo el ratón, o la dirección con el host resaltado.
        if let Some((_, at)) = &self.notice
            && at.elapsed() >= Duration::from_secs(6)
        {
            self.notice = None;
        }
        let mensaje = match &self.notice {
            Some((texto, _)) => Some((texto.clone(), AMBAR)),
            None if !self.hover_hint.is_empty() => Some((self.hover_hint.clone(), TEXT_SOFT)),
            None => None,
        };
        let interna = self
            .show_settings
            .then(|| texto_de_pagina_interna(i18n::idioma(), Texto::Ajustes));
        let actual = self
            .tabs
            .active_tab()
            .map(|t| display_url(&t.url))
            .unwrap_or_default();
        // Un aviso o una ayuda van por delante del nombre de la página interna.
        let mensaje = mensaje.or_else(|| interna.map(|texto| (texto, TEXT_SOFT)));
        let encima = if enfocada {
            None
        } else if let Some((texto, color)) = mensaje {
            let mut job = egui::text::LayoutJob::simple_singleline(
                texto,
                egui::FontId::proportional(13.0),
                color,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(ancho);
            Some(job)
        } else if !actual.is_empty() && self.url_input == actual {
            Some(texto_de_url(&actual, ancho))
        } else {
            None
        };

        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(campo));
        let mut editor = egui::TextEdit::singleline(&mut self.url_input)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(ancho)
            .font(egui::FontId::proportional(13.0));
        editor = if encima.is_some() {
            editor.text_color(Color32::TRANSPARENT)
        } else {
            editor.hint_text(t(Texto::BuscaOEscribeUrl))
        };
        let output = editor.show(&mut hijo);
        let resp = &output.response;
        if let Some(job) = encima {
            let galley = ui.painter().layout_job(job);
            dibujo::a_la_izquierda(ui.painter(), izquierda, y, galley, INK);
        }

        if resp.gained_focus() {
            // WebView2 roba el foco de teclado Win32 al navegar; recuperarlo.
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    let _ = SetFocus(Some(hwnd));
                }
            }
            // Comportamiento Brave/Firefox: al entrar a la barra, todo seleccionado.
            let mut state = output.state.clone();
            let end = self.url_input.chars().count();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(end),
                )));
            state.store(ui.ctx(), resp.id);
        }
        self.bar_has_focus = resp.has_focus();

        if resp.changed() {
            let term = self.url_input.trim().to_owned();
            self.suggestions = if term.is_empty() {
                Vec::new()
            } else {
                self.storage
                    .as_ref()
                    .map(|s| s.autocomplete(&term, MAX_SUGGESTIONS))
                    .unwrap_or_default()
            };
            self.suggestions_open = !self.suggestions.is_empty();
            self.suggestion_selected = None;
        }

        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if enter {
            if let Some(i) = self.suggestion_selected {
                if let Some((url, _)) = self.suggestions.get(i) {
                    pending.push(Action::NavigateTo(url.clone()));
                }
            } else {
                pending.push(Action::Navigate);
            }
        }
    }

    /// Pastilla del bloqueador: peticiones bloqueadas en la pestaña activa;
    /// clic = lista blanca del sitio y recarga. Devuelve hasta dónde queda
    /// libre la píldora.
    fn draw_adblock_badge(
        &mut self,
        ui: &mut egui::Ui,
        pildora: Rect,
        pending: &mut Vec<Action>,
    ) -> f32 {
        let libre = pildora.right() - 4.0;
        let (count, host) = {
            let tab = self.tabs.active_tab();
            (
                tab.map(|t| t.blocked.load(Ordering::Relaxed)).unwrap_or(0),
                tab.and_then(|t| adblock::host_of(&t.url))
                    .map(|h| h.to_owned()),
            )
        };
        let (Some(ab), Some(host)) = (&self.adblock, host) else {
            return libre;
        };
        let off = ab.is_whitelisted(&host);
        let ready = ab.is_ready();
        let idioma = i18n::idioma();
        let hover = if ab.without_any_list() {
            t(Texto::SinListas).to_owned()
        } else if !ready {
            t(Texto::CargandoFiltros).to_owned()
        } else if off {
            i18n::bloqueo_desactivado(idioma, &host)
        } else {
            i18n::bloqueadas(idioma, count.into(), &host)
        };
        let color = if off || !ready { TEXT_SOFT } else { AMBAR };
        let texto = if off {
            t(Texto::BloqueoApagado).to_owned()
        } else {
            count.to_string()
        };
        let texto = dibujo::linea(ui.painter(), &texto, peso_negrita(), 11.5, color, 60.0);
        let ancho = 8.0 + 12.0 + 5.0 + texto.size().x + 8.0;
        let caja = Rect::from_min_size(
            pos2(libre - ancho, pildora.center().y - 12.0),
            vec2(ancho, 24.0),
        );
        let resp = ui.interact(caja, ui.id().with("escudo"), Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hover.clone())
        });
        let fondo = if resp.hovered() {
            PIE_ACTIVO
        } else {
            ESCUDO_FONDO
        };
        ui.painter().rect_filled(caja, 7.0, fondo);
        self.glifo(
            ui,
            pos2(caja.left() + 14.0, caja.center().y),
            ICON_SHIELD,
            "S",
            color,
            12.0,
        );
        dibujo::a_la_izquierda(
            ui.painter(),
            caja.left() + 25.0,
            caja.center().y,
            texto,
            color,
        );
        if resp.hovered() {
            self.hover_hint = hover;
        }
        if resp.clicked() {
            self.toggle_site_adblock(pending);
        }
        caja.left() - 3.0
    }

    /// Activa o desactiva el bloqueo en el sitio de la pestaña activa y recarga.
    pub(crate) fn toggle_site_adblock(&mut self, pending: &mut Vec<Action>) {
        let host = self
            .tabs
            .active_tab()
            .and_then(|t| adblock::host_of(&t.url));
        let (Some(ab), Some(host)) = (&self.adblock, host) else {
            return;
        };
        // Mismo host en memoria y en la base de datos.
        let host = adblock::normalize_host(host);
        let now_off = !ab.is_whitelisted(&host);
        ab.set_whitelisted(&host, now_off);
        // Desde una pestaña de incógnito el cambio vale hasta cerrar Ascua: no
        // se guarda el host.
        let privada = self.tabs.active_tab().is_some_and(|t| t.private);
        if let Some(storage) = &self.storage
            && !privada
        {
            let _ = storage.set_site_adblock_off(&host, now_off);
        }
        pending.push(Action::Reload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_panel_en_ventana_estrecha_no_aplasta_la_barra() {
        // Con sitio, la navegación empieza donde acaba la columna.
        assert_eq!(inicio_navegacion(ANCHO_PANEL, 1150.0), ANCHO_PANEL + 4.0);
        assert_eq!(inicio_navegacion(ANCHO_COLUMNA, 774.0), ANCHO_COLUMNA + 4.0);
        // A 640 px con un panel, la píldora conserva su ancho.
        let derecha = 640.0 - 3.0 * 42.0;
        let x = inicio_navegacion(ANCHO_PANEL, derecha);
        assert_eq!(
            derecha - x - ANCHO_NAVEGACION - MARGENES_PILDORA,
            PILDORA_COMODA
        );
        // La marca sigue cabiendo delante.
        assert!(x > 120.0);
    }

    #[test]
    fn una_pagina_interna_se_nombra_en_su_idioma() {
        assert_eq!(
            texto_de_pagina_interna(Idioma::Es, Texto::Ajustes),
            "Ajustes · Página de Ascua"
        );
        assert_eq!(
            texto_de_pagina_interna(Idioma::En, Texto::Ajustes),
            "Settings · Ascua page"
        );
    }

    #[test]
    fn la_direccion_resalta_el_host() {
        assert_eq!(
            partes_de_url("https://github.com/ascua-browser/ascua"),
            ("", "github.com", "/ascua-browser/ascua")
        );
        assert_eq!(partes_de_url("https://a.es/"), ("", "a.es", ""));
        assert_eq!(partes_de_url("https://a.es?q=1"), ("", "a.es", "?q=1"));
        // Sin cifrar, el esquema se ve.
        assert_eq!(
            partes_de_url("http://127.0.0.1:8080/p"),
            ("http://", "127.0.0.1:8080", "/p")
        );
        assert_eq!(partes_de_url("about:blank"), ("", "about:blank", ""));
    }
}
