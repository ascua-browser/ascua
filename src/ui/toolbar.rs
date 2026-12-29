use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::adblock;
use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::memoria;
use crate::ui::theme::{
    BORDER, BRAND_ACCENT, BRAND_HOT, BRAND_PRIMARY, ICON_BACK, ICON_DOWNLOAD, ICON_FOLDER,
    ICON_FORWARD, ICON_GLOBE, ICON_HISTORY, ICON_INFO, ICON_LOCK, ICON_MENU, ICON_PRIVATE,
    ICON_REFRESH, ICON_SHIELD, ICON_STAR, ICON_STAR_FILLED, SURFACE_RAISED, TEXT_SOFT, focus_ring,
    toolbar_logo_rgba,
};
use crate::util::quality_factor;

const MAX_SUGGESTIONS: usize = 8;
/// Alto común de los controles de la barra, para que queden centrados.
const ROW_HEIGHT: f32 = 28.0;
/// Ancho mínimo libre en la fila de pestañas para escribir dentro del hueco.
const MIN_HINT_WIDTH: f32 = 140.0;

impl AscuaApp {
    /// Prompt de permiso (ubicación, cámara, micro, notificaciones): barra en el
    /// flujo bajo la toolbar, nunca tapada por el WebView.
    pub(crate) fn draw_permission_prompt(&mut self, ui: &mut egui::Ui) {
        let pending = self
            .motor
            .as_ref()
            .map(|m| m.permisos_pendientes())
            .unwrap_or_default();
        let Some(req) = pending.first() else {
            return;
        };
        egui::Frame::new()
            .fill(SURFACE_RAISED)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("🔐").size(15.0));
                    ui.label(
                        egui::RichText::new(i18n::pregunta_permiso(
                            i18n::idioma(),
                            &req.origen,
                            req.permiso,
                        ))
                        .size(14.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t(Texto::Bloquear)).clicked()
                            && let Some(motor) = &self.motor
                        {
                            motor.resolver_permiso(req.id, false, self.perm_remember);
                        }
                        if ui.button(t(Texto::Permitir)).clicked()
                            && let Some(motor) = &self.motor
                        {
                            motor.resolver_permiso(req.id, true, self.perm_remember);
                        }
                        ui.checkbox(&mut self.perm_remember, t(Texto::Recordar));
                    });
                });
            });
        ui.ctx().request_repaint();
    }

    /// Ayuda del control bajo el ratón y avisos transitorios, alineados a la
    /// derecha en el hueco libre de la fila de pestañas. Reemplaza los tooltips
    /// flotantes, que el WebView nativo taparía. Sin hueco, la ayuda se omite y
    /// el aviso se pinta en un recuadro sobre las pestañas.
    pub(crate) fn draw_hint(&mut self, ui: &mut egui::Ui) {
        // El aviso transitorio (popup bloqueado, crash recuperado…) pisa el
        // hover_hint normal durante unos segundos y luego se borra solo.
        if let Some((_, at)) = &self.notice
            && at.elapsed() >= Duration::from_secs(6)
        {
            self.notice = None;
        }
        let Some(rect) = self.hint_rect else {
            return;
        };
        let fits = rect.width() >= MIN_HINT_WIDTH;
        let (text, color) = match &self.notice {
            Some((msg, _)) => (msg.clone(), BRAND_ACCENT),
            None if fits => (self.hover_hint.clone(), TEXT_SOFT),
            None => return,
        };
        if text.is_empty() {
            return;
        }
        let padding = egui::vec2(8.0, 4.0);
        let max_width = if fits {
            rect.width()
        } else {
            ui.max_rect().width() * 0.4 - 2.0 * padding.x
        };
        let font = egui::FontId::proportional(11.5);
        let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        // En el recuadro, el texto deja sitio al margen derecho de este.
        let right = if fits {
            rect.right()
        } else {
            rect.right() - padding.x
        };
        let pos = egui::pos2(
            right - galley.size().x,
            rect.center().y - galley.size().y / 2.0,
        );
        if !fits {
            ui.painter().rect(
                egui::Rect::from_min_size(pos, galley.size()).expand2(padding),
                7.0,
                SURFACE_RAISED,
                egui::Stroke::new(1.0, BORDER),
                egui::StrokeKind::Inside,
            );
        }
        ui.painter().galley(pos, galley, color);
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

    pub(crate) fn draw_toolbar(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        // Logo de la marca (assets/icon.png), cacheado como textura.
        if self.bolt_texture.is_none() {
            let (rgba, w, h) = toolbar_logo_rgba(48);
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            self.bolt_texture = Some(ui.ctx().load_texture(
                "ascua-logo",
                img,
                egui::TextureOptions::LINEAR,
            ));
        }
        let bolt_tex = self.bolt_texture.clone();
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = ROW_HEIGHT;
            ui.set_min_height(ROW_HEIGHT);
            ui.add_space(6.0);
            if let Some(tex) = &bolt_tex {
                let src = egui::load::SizedTexture::from_handle(tex);
                let resp = ui.add(
                    egui::Image::new(src)
                        .fit_to_exact_size(egui::vec2(22.0, 22.0))
                        .sense(egui::Sense::click()),
                );
                if resp.hovered() {
                    self.hover_hint = self.ayuda_del_logo().replace('\n', "  ·  ");
                }
                if resp.clicked() {
                    pending.push(Action::NewTab);
                }
            }
            ui.add_space(2.0);
            let r = ui.button(self.icon(ICON_BACK, "<"));
            if r.hovered() {
                self.hover_hint = t(Texto::AyudaAtras).to_owned();
            }
            if r.clicked() {
                pending.push(Action::Back);
            }
            let r = ui.button(self.icon(ICON_FORWARD, ">"));
            if r.hovered() {
                self.hover_hint = t(Texto::AyudaAdelante).to_owned();
            }
            if r.clicked() {
                pending.push(Action::Forward);
            }
            let r = ui.button(self.icon(ICON_REFRESH, "R"));
            if r.hovered() {
                self.hover_hint = t(Texto::AyudaRecargar).to_owned();
            }
            if r.clicked() {
                pending.push(Action::Reload);
            }
            // Estrella: marcador de la página actual (llena si ya está guardada).
            let cur_url = self.tabs.active_tab().map(|t| t.url.clone());
            let bookmarked = cur_url
                .as_deref()
                .filter(|u| u.starts_with("http"))
                .and_then(|u| self.storage.as_ref().map(|s| s.bookmark_id(u).is_some()))
                .unwrap_or(false);
            let star = if bookmarked {
                self.icon(ICON_STAR_FILLED, "*").color(BRAND_ACCENT)
            } else {
                self.icon(ICON_STAR, "*")
            };
            let r = ui.button(star);
            if r.hovered() {
                self.hover_hint = if bookmarked {
                    t(Texto::AyudaQuitarMarcador).to_owned()
                } else {
                    t(Texto::AyudaGuardarMarcador).to_owned()
                };
            }
            if r.clicked() {
                pending.push(Action::ToggleBookmark);
            }
            let r = ui.button(self.icon(ICON_FOLDER, "B"));
            if r.hovered() {
                self.hover_hint = t(Texto::AyudaMarcadores).to_owned();
            }
            if r.clicked() {
                self.toggle_bookmarks();
            }
            let r = ui.button(self.icon(ICON_HISTORY, "H"));
            if r.hovered() {
                self.hover_hint = t(Texto::AyudaHistorial).to_owned();
            }
            if r.clicked() {
                self.toggle_history();
            }
            self.draw_downloads_button(ui);
            let r = ui.button(self.icon(ICON_MENU, "≡"));
            if r.hovered() {
                self.hover_hint = t(Texto::Menu).to_owned();
            }
            if r.clicked() {
                self.show_menu = !self.show_menu;
                self.paleta.abierta = false;
                self.show_settings = false;
                self.show_history = false;
                self.show_bookmarks = false;
                self.show_downloads = false;
            }

            // Icono de seguridad del sitio (candado HTTPS / privado / globo).
            let (sec_icon, sec_col) = {
                let t = self.tabs.active_tab();
                let is_priv = t.map(|t| t.private).unwrap_or(false);
                let url = t.map(|t| t.url.clone()).unwrap_or_default();
                let soft = TEXT_SOFT;
                if is_priv {
                    (ICON_PRIVATE, BRAND_HOT)
                } else if url.starts_with("https://") {
                    (ICON_LOCK, soft)
                } else if url.starts_with("http://") {
                    (ICON_INFO, BRAND_HOT)
                } else {
                    (ICON_GLOBE, soft)
                }
            };
            let sec = ui.add(
                egui::Label::new(self.icon(sec_icon, "*").color(sec_col))
                    .sense(egui::Sense::click()),
            );
            if sec.hovered() {
                self.hover_hint = t(Texto::InformacionDelSitio).to_owned();
            }
            if sec.clicked() {
                self.show_site_info = !self.show_site_info;
                self.paleta.abierta = false;
                self.show_menu = false;
                self.show_history = false;
                self.show_bookmarks = false;
                self.show_settings = false;
                self.show_downloads = false;
            }

            // De derecha a izquierda: primero el escudo y el campo de URL ocupa
            // todo lo que quede.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                self.draw_adblock_badge(ui, pending);

                let output = egui::TextEdit::singleline(&mut self.url_input)
                    .desired_width(ui.available_width())
                    .min_size(egui::vec2(0.0, ROW_HEIGHT))
                    .vertical_align(egui::Align::Center)
                    .hint_text(t(Texto::BuscaOEscribeUrl))
                    .show(ui);
                let resp = &output.response;
                focus_ring(ui, resp);

                if self.focus_bar_next_frame {
                    self.focus_bar_next_frame = false;
                    resp.request_focus();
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
            });
        });
    }

    /// Botón de descargas: solo si ha habido alguna en esta sesión, con una
    /// barra fina del avance conjunto mientras quede algo en marcha.
    fn draw_downloads_button(&mut self, ui: &mut egui::Ui) {
        if !self.descargas.hay_de_sesion() {
            return;
        }
        let r = ui.button(self.icon(ICON_DOWNLOAD, "D"));
        if let Some(avance) = self.descargas.progreso_conjunto() {
            let pista = egui::Rect::from_min_max(
                egui::pos2(r.rect.left() + 6.0, r.rect.bottom() - 4.0),
                egui::pos2(r.rect.right() - 6.0, r.rect.bottom() - 1.0),
            );
            ui.painter().rect_filled(pista, 1.5, BORDER);
            // Sin totales conocidos, la pista entera a media intensidad.
            let (ancho, color) = match avance {
                Some(f) => (pista.width() * f, BRAND_PRIMARY),
                None => (pista.width(), BRAND_PRIMARY.gamma_multiply(0.5)),
            };
            let hecho = egui::Rect::from_min_size(pista.min, egui::vec2(ancho, pista.height()));
            ui.painter().rect_filled(hecho, 1.5, color);
        }
        if r.hovered() {
            self.hover_hint = t(Texto::AyudaDescargas).to_owned();
        }
        if r.clicked() {
            self.toggle_downloads();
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

    /// Badge 🛡: bloqueados en la tab activa; click = whitelist del sitio + recarga.
    fn draw_adblock_badge(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let (count, host) = {
            let tab = self.tabs.active_tab();
            (
                tab.map(|t| t.blocked.load(Ordering::Relaxed)).unwrap_or(0),
                tab.and_then(|t| adblock::host_of(&t.url))
                    .map(|h| h.to_owned()),
            )
        };
        let (Some(ab), Some(host)) = (&self.adblock, host) else {
            return;
        };
        let off = ab.is_whitelisted(&host);
        let ready = ab.is_ready();
        let icon = if off || !ready {
            self.icon(ICON_SHIELD, "S").weak()
        } else {
            self.icon(ICON_SHIELD, "S").color(BRAND_ACCENT)
        };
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
        // La fila va de derecha a izquierda: primero el contador, luego el escudo.
        let count_text = if off {
            t(Texto::BloqueoApagado).to_owned()
        } else {
            count.to_string()
        };
        let count_resp = ui.label(egui::RichText::new(count_text).weak().size(11.0));
        if count_resp.hovered() {
            self.hover_hint = hover.clone();
        }
        let shield_resp = ui.button(icon);
        if shield_resp.hovered() {
            self.hover_hint = hover;
        }
        if shield_resp.clicked() {
            self.toggle_site_adblock(pending);
        }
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

    pub(crate) fn draw_suggestions(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if !self.suggestions_open || self.suggestions.is_empty() {
            return;
        }
        let mut clicked_any = false;
        let mut hovered_any = false;
        ui.indent("suggestions", |ui| {
            for (i, (url, title)) in self.suggestions.iter().enumerate() {
                let selected = self.suggestion_selected == Some(i);
                let label = if title.trim().is_empty() {
                    url.clone()
                } else {
                    format!("{title}  —  {url}")
                };
                let resp = ui.selectable_label(selected, label);
                if resp.hovered() {
                    hovered_any = true;
                }
                if resp.clicked() {
                    pending.push(Action::NavigateTo(url.clone()));
                    clicked_any = true;
                }
            }
        });
        if clicked_any || (!self.bar_has_focus && !hovered_any) {
            self.close_suggestions();
        }
    }

    pub(crate) fn close_suggestions(&mut self) {
        self.suggestions_open = false;
        self.suggestions.clear();
        self.suggestion_selected = None;
    }
}
