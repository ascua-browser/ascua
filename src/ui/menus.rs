//! Bandas que van en el flujo, encima de la página (la empujan hacia abajo):
//! menús de pestaña y de grupo, nombre de grupo, permisos y sugerencias. Así
//! la ventana nativa del WebView nunca las tapa.

use eframe::egui;

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::tabs;
use crate::ui::theme::{SURFACE_MENU, SURFACE_RAISED, focus_ring};

impl AscuaApp {
    /// Editor del nombre de un grupo.
    pub(crate) fn draw_group_name(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        // Editor de nombre de grupo (fuera del tabstrip para evitar conflictos de borrow).
        if let Some(gid) = self.editing_group {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(t(Texto::NombreDelGrupo));
                let resp = ui
                    .add(egui::TextEdit::singleline(&mut self.group_name_buf).desired_width(200.0));
                focus_ring(ui, &resp);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(t(Texto::Aceptar)).clicked() || enter {
                    pending.push(Action::RenameGroup(gid, self.group_name_buf.clone()));
                    self.editing_group = None;
                }
                if ui.button(t(Texto::Cancelar)).clicked() {
                    self.editing_group = None;
                }
            });
        }
    }

    /// Menú de pestaña, en el flujo (barra desplegable) — nunca lo tapa el WebView.
    pub(crate) fn draw_tab_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(idx) = self.tab_menu else { return };
        let Some(tab) = self.tabs.tabs.get(idx) else {
            self.tab_menu = None;
            return;
        };
        let is_active = idx == self.tabs.active;
        let loaded = tab.live.is_some();
        let suspended = tab.suspended;
        let cur_group = tab.group;
        let label = tab.label();
        let groups = self.tabs.groups_snapshot();
        let mut close = false;

        egui::Frame::group(ui.style())
            .fill(SURFACE_MENU)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let titulo = i18n::entrecomillar(i18n::idioma(), &label);
                    ui.label(egui::RichText::new(titulo).weak());
                    ui.separator();
                    if !is_active
                        && loaded
                        && !suspended
                        && ui.button(format!("💤 {}", t(Texto::Suspender))).clicked()
                    {
                        pending.push(Action::SuspendTab(idx));
                        close = true;
                    }
                    if !is_active && loaded && suspended && ui.button(t(Texto::Reanudar)).clicked()
                    {
                        pending.push(Action::ResumeTab(idx));
                        close = true;
                    }
                    if ui.button(t(Texto::NuevoGrupo)).clicked() {
                        pending.push(Action::NewGroup(idx));
                        close = true;
                    }
                    for g in &groups {
                        if Some(g.id) != cur_group && ui.button(format!("→ {}", g.name)).clicked()
                        {
                            pending.push(Action::AddToGroup(idx, g.id));
                            close = true;
                        }
                    }
                    if cur_group.is_some() && ui.button(t(Texto::QuitarDelGrupo)).clicked() {
                        pending.push(Action::UngroupTab(idx));
                        close = true;
                    }
                    if ui.button(t(Texto::CerrarPestana)).clicked() {
                        pending.push(Action::CloseTab(idx));
                        close = true;
                    }
                    ui.separator();
                    if ui.button("✕").on_hover_text(t(Texto::CerrarMenu)).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.tab_menu = None;
        }
    }

    /// Menú de grupo, en el flujo (renombrar/color/deshacer).
    pub(crate) fn draw_group_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(gid) = self.group_menu else { return };
        let Some(group) = self.tabs.group(gid) else {
            self.group_menu = None;
            return;
        };
        let name = group.name.clone();
        let mut close = false;
        egui::Frame::group(ui.style())
            .fill(SURFACE_MENU)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let titulo = i18n::titulo_grupo(i18n::idioma(), &name);
                    ui.label(egui::RichText::new(titulo).weak());
                    ui.separator();
                    if ui.button(t(Texto::Renombrar)).clicked() {
                        pending.push(Action::BeginRenameGroup(gid));
                        close = true;
                    }
                    ui.label(t(Texto::Color));
                    for c in tabs::GROUP_COLORS {
                        let swatch = egui::Color32::from_rgb(c[0], c[1], c[2]);
                        if ui
                            .add(egui::Button::new("     ").fill(swatch).corner_radius(4.0))
                            .clicked()
                        {
                            pending.push(Action::RecolorGroup(gid, *c));
                            close = true;
                        }
                    }
                    ui.separator();
                    if ui.button(t(Texto::DeshacerGrupo)).clicked() {
                        pending.push(Action::DeleteGroup(gid));
                        close = true;
                    }
                    if ui.button("✕").on_hover_text(t(Texto::CerrarMenu)).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.group_menu = None;
        }
    }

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

    pub(crate) fn draw_suggestions(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if !self.suggestions_open || self.suggestions.is_empty() {
            return;
        }
        let mut clicked_any = false;
        let mut hovered_any = false;
        // Alineadas con la barra de direcciones, que está arriba.
        let izquierda = ui.max_rect().left();
        let sangria = self
            .barra_rect
            .map_or(8.0, |r| (r.left() - izquierda).max(8.0));
        ui.horizontal(|ui| {
            ui.add_space(sangria);
            ui.vertical(|ui| {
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
