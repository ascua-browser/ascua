use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::adblock;
use crate::app::{Action, AscuaApp};
use crate::engine;
use crate::ui::theme::{
    BRAND_ACCENT, BRAND_HOT, BRAND_INK, ICON_BACK, ICON_FOLDER, ICON_FORWARD, ICON_GLOBE,
    ICON_HISTORY, ICON_INFO, ICON_LOCK, ICON_MENU, ICON_PRIVATE, ICON_REFRESH, ICON_SHIELD,
    ICON_STAR, ICON_STAR_FILLED, toolbar_logo_rgba,
};
use crate::util::quality_factor;

const MAX_SUGGESTIONS: usize = 8;

impl AscuaApp {
    /// Prompt de permiso (ubicación, cámara, micro, notificaciones): barra en el
    /// flujo bajo la toolbar, nunca tapada por el WebView.
    pub(crate) fn draw_permission_prompt(&mut self, ui: &mut egui::Ui) {
        let pending = engine::pending_permissions();
        let Some(req) = pending.first() else {
            return;
        };
        egui::Frame::new()
            .fill(egui::Color32::from_rgb(0x2a, 0x25, 0x40))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("🔐").size(15.0));
                    ui.label(
                        egui::RichText::new(format!("{} quiere {}", req.origin, req.kind_label))
                            .size(14.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Bloquear").clicked() {
                            engine::resolve_permission(req.id, false, self.perm_remember);
                        }
                        if ui
                            .button(egui::RichText::new("Permitir").color(BRAND_INK))
                            .clicked()
                        {
                            engine::resolve_permission(req.id, true, self.perm_remember);
                        }
                        ui.checkbox(&mut self.perm_remember, "Recordar");
                    });
                });
            });
        ui.ctx().request_repaint();
    }

    /// Barra de ayuda fija en el chrome (nunca sobre el WebView): muestra el hint
    /// del control bajo el ratón. Reemplaza los tooltips flotantes, que el WebView
    /// nativo taparía.
    pub(crate) fn draw_hint_bar(&mut self, ui: &mut egui::Ui) {
        // El aviso transitorio (popup bloqueado, crash recuperado…) pisa el
        // hover_hint normal durante unos segundos y luego se borra solo.
        if let Some((_, at)) = &self.notice
            && at.elapsed() >= Duration::from_secs(6)
        {
            self.notice = None;
        }
        let (text, color) = match &self.notice {
            Some((msg, _)) => (msg.clone(), egui::Color32::from_rgb(0xe0, 0xaf, 0x68)),
            None => (
                self.hover_hint.clone(),
                egui::Color32::from_rgb(0x8b, 0x84, 0xa3),
            ),
        };
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 16.0;
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(egui::RichText::new(&text).size(11.5).color(color)).truncate(),
                );
            });
        });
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
        // Inactivas = suspendidas O nunca cargadas (lazy); ninguna gasta RAM.
        let active_idx = self.tabs.active;
        let n_suspended = self
            .tabs
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != active_idx && (t.suspended || t.live.is_none()))
            .count();
        let bolt_hover = format!(
            "Ascua — nueva pestaña\nRAM del sistema: {}%  ·  suspender tras {}s{}\n{} pestañas inactivas",
            self.mem_load,
            self.current_threshold.as_secs(),
            if self.adaptive { " (adaptativo)" } else { "" },
            n_suspended,
        );

        ui.horizontal(|ui| {
            ui.add_space(6.0);
            if let Some(tex) = &bolt_tex {
                let src = egui::load::SizedTexture::from_handle(tex);
                let resp = ui.add(
                    egui::Image::new(src)
                        .fit_to_exact_size(egui::vec2(22.0, 22.0))
                        .sense(egui::Sense::click()),
                );
                if resp.hovered() {
                    self.hover_hint = bolt_hover.replace('\n', "  ·  ");
                }
                if resp.clicked() {
                    pending.push(Action::NewTab);
                }
            }
            ui.add_space(2.0);
            let r = ui.button(self.icon(ICON_BACK, "<"));
            if r.hovered() {
                self.hover_hint = "Atrás (Alt+←)".to_owned();
            }
            if r.clicked() {
                pending.push(Action::Back);
            }
            let r = ui.button(self.icon(ICON_FORWARD, ">"));
            if r.hovered() {
                self.hover_hint = "Adelante (Alt+→)".to_owned();
            }
            if r.clicked() {
                pending.push(Action::Forward);
            }
            let r = ui.button(self.icon(ICON_REFRESH, "R"));
            if r.hovered() {
                self.hover_hint = "Recargar (F5)".to_owned();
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
                    "Quitar de marcadores (Ctrl+D)".to_owned()
                } else {
                    "Guardar en marcadores (Ctrl+D)".to_owned()
                };
            }
            if r.clicked() {
                pending.push(Action::ToggleBookmark);
            }
            let r = ui.button(self.icon(ICON_FOLDER, "B"));
            if r.hovered() {
                self.hover_hint = "Marcadores (Ctrl+Shift+B)".to_owned();
            }
            if r.clicked() {
                self.toggle_bookmarks();
            }
            let r = ui.button(self.icon(ICON_HISTORY, "H"));
            if r.hovered() {
                self.hover_hint = "Historial (Ctrl+H)".to_owned();
            }
            if r.clicked() {
                self.toggle_history();
            }
            let r = ui.button(self.icon(ICON_MENU, "≡"));
            if r.hovered() {
                self.hover_hint = "Menú".to_owned();
            }
            if r.clicked() {
                self.show_menu = !self.show_menu;
                self.show_history = false;
                self.show_bookmarks = false;
            }

            // Icono de seguridad del sitio (candado HTTPS / privado / globo).
            let (sec_icon, sec_col, sec_hint) = {
                let t = self.tabs.active_tab();
                let is_priv = t.map(|t| t.private).unwrap_or(false);
                let url = t.map(|t| t.url.clone()).unwrap_or_default();
                let soft = egui::Color32::from_rgb(0x8b, 0x84, 0xa3);
                if is_priv {
                    (ICON_PRIVATE, BRAND_ACCENT, "Navegación privada")
                } else if url.starts_with("https://") {
                    (ICON_LOCK, soft, "Conexión segura (HTTPS)")
                } else if url.starts_with("http://") {
                    (ICON_INFO, BRAND_HOT, "Conexión no segura (HTTP)")
                } else {
                    (ICON_GLOBE, soft, "")
                }
            };
            let sec = ui.add(
                egui::Label::new(self.icon(sec_icon, "*").color(sec_col))
                    .sense(egui::Sense::click()),
            );
            if sec.hovered() {
                self.hover_hint = "Información del sitio".to_owned();
            }
            if sec.clicked() {
                self.show_site_info = !self.show_site_info;
                self.show_menu = false;
                self.show_history = false;
                self.show_bookmarks = false;
            }
            let _ = sec_hint;

            let reserved = 44.0 + 82.0 + 110.0 + 20.0; // Ir + badge + RAM + candado
            let output = egui::TextEdit::singleline(&mut self.url_input)
                .desired_width(ui.available_width() - reserved)
                .hint_text("Busca o escribe una URL")
                .show(ui);
            let resp = &output.response;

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
            if ui.button("Ir").clicked() || enter {
                if let Some(i) = self.suggestion_selected {
                    if let Some((url, _)) = self.suggestions.get(i) {
                        pending.push(Action::NavigateTo(url.clone()));
                    }
                } else {
                    pending.push(Action::Navigate);
                }
            }

            self.draw_adblock_badge(ui, pending);

            // Indicador de RAM siempre visible: 💤 inactivas · % del sistema.
            // (No usa tooltip: los tooltips los taparía el WebView nativo.)
            let ram_col = if self.mem_load >= 85 {
                BRAND_HOT
            } else if self.mem_load >= 70 {
                BRAND_ACCENT
            } else {
                BRAND_INK
            };
            let chip = egui::RichText::new(format!("💤 {n_suspended}  ·  {}%", self.mem_load))
                .color(ram_col)
                .size(12.5)
                .strong();
            let quality_line = if self.adaptive_quality {
                format!("  ·  Calidad {:.0}%", quality_factor(self.mem_load) * 100.0)
            } else {
                String::new()
            };
            let chip_resp = ui.add(egui::Label::new(chip).sense(egui::Sense::hover()));
            if chip_resp.hovered() {
                self.hover_hint = format!(
                    "{n_suspended} pestañas inactivas (no gastan RAM)  ·  RAM del sistema {}%  ·  suspende tras {}s{}{}",
                    self.mem_load,
                    self.current_threshold.as_secs(),
                    if self.adaptive { " (adaptativo)" } else { "" },
                    quality_line,
                );
            }
        });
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
            self.icon(ICON_SHIELD, "S").color(BRAND_HOT)
        };
        let hover = if !ready {
            "Adblock: cargando listas de filtros…".to_owned()
        } else if off {
            format!("Adblock desactivado en {host} — click para activarlo")
        } else {
            format!("{count} requests bloqueados en esta pestaña — click para desactivar en {host}")
        };
        let shield_resp = ui.button(icon);
        if shield_resp.hovered() {
            self.hover_hint = hover.clone();
        }
        let clicked = shield_resp.clicked();
        let count_text = if off {
            "off".to_owned()
        } else {
            count.to_string()
        };
        let count_resp = ui.label(egui::RichText::new(count_text).weak().size(11.0));
        if count_resp.hovered() {
            self.hover_hint = hover;
        }
        if clicked {
            let now_off = !off;
            // Mismo host en memoria y en la base de datos.
            let host = adblock::normalize_host(&host);
            ab.set_whitelisted(&host, now_off);
            if let Some(storage) = &self.storage {
                let _ = storage.set_site_adblock_off(&host, now_off);
            }
            pending.push(Action::Reload);
        }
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
