//! Menús de pestaña y de grupo y nombre de grupo (dentro de la columna, en
//! lugar de la lista) y las bandas que van encima de la página, empujándola:
//! permisos y sugerencias. Así la ventana nativa del WebView nunca las tapa.

use eframe::egui;
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::tabs;
use crate::ui::dibujo;
use crate::ui::panel::{ALTO_CABECERA, boton, fila_accion};
use crate::ui::theme::{
    BRASA, ICON_CLOSE, INK, LINEA_PANEL, PESTANA_ENCIMA, TEXT_PRIVATE, TEXT_SOFT, URL_BORDE,
    URL_FONDO, field_outline, peso_negrita,
};

const ALTO_SUGERENCIA: f32 = 30.0;
/// Página que las sugerencias dejan siempre a la vista.
const PAGINA_MINIMA: f32 = 120.0;
const MARGEN_SUGERENCIAS: f32 = 6.0;

/// Cuántas sugerencias caben en `alto` sin comerse la página.
pub(crate) fn sugerencias_que_caben(alto: f32) -> usize {
    let libre = alto - PAGINA_MINIMA - 2.0 * MARGEN_SUGERENCIAS;
    (libre / ALTO_SUGERENCIA).floor().max(1.0) as usize
}

impl AscuaApp {
    /// Lo contextual que esté abierto, llenando `zona` de la columna.
    pub(crate) fn draw_contextual(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        pending: &mut Vec<Action>,
    ) {
        let interior = zona.shrink2(vec2(2.0, 4.0));
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(interior)
                .id_salt("contextual")
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        hijo.set_clip_rect(zona.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut hijo, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 1.0);
                if self.editing_group.is_some() {
                    self.draw_group_name(ui, pending);
                } else if self.tab_menu.is_some() {
                    self.draw_tab_menu(ui, pending);
                } else {
                    self.draw_group_menu(ui, pending);
                }
            });
    }

    /// Título de un menú contextual y su ✕.
    fn cabecera_contextual(&mut self, ui: &mut egui::Ui, titulo: &str) -> bool {
        let ancho = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_CABECERA), Sense::hover());
        let y = rect.center().y;
        let galera = dibujo::linea(
            ui.painter(),
            titulo,
            peso_negrita(),
            13.0,
            INK,
            ancho - 38.0,
        );
        dibujo::a_la_izquierda(ui.painter(), rect.left() + 10.0, y, galera, INK);
        let caja = Rect::from_center_size(pos2(rect.right() - 13.0, y), vec2(22.0, 22.0));
        self.boton_icono(ui, caja, "cerrar-menu", ICON_CLOSE, 8.0, Texto::CerrarMenu)
    }

    /// Editor del nombre de un grupo.
    fn draw_group_name(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(gid) = self.editing_group else {
            return;
        };
        if self.cabecera_contextual(ui, t(Texto::NombreDelGrupo)) {
            self.editing_group = None;
            return;
        }
        let campo = ui.add(
            egui::TextEdit::singleline(&mut self.group_name_buf)
                .desired_width(ui.available_width())
                .margin(egui::Margin::symmetric(8, 5)),
        );
        field_outline(ui, &campo);
        if ui.memory(|m| m.focused().is_none()) {
            campo.request_focus();
        }
        let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if boton(ui, true, t(Texto::Aceptar), false).clicked() || enter {
                pending.push(Action::RenameGroup(gid, self.group_name_buf.clone()));
                self.editing_group = None;
            }
            if boton(ui, true, t(Texto::Cancelar), false).clicked() {
                self.editing_group = None;
            }
        });
    }

    fn draw_tab_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(idx) = self.tab_menu else { return };
        let Some(tab) = self.tabs.tabs.get(idx) else {
            self.tab_menu = None;
            return;
        };
        let is_active = idx == self.tabs.active;
        let loaded = tab.live.is_some();
        let suspended = tab.suspended;
        let cur_group = tab.group;
        let titulo = tab.titulo_visible(i18n::idioma()).to_owned();
        let groups = self.tabs.groups_snapshot();
        let mut close = self.cabecera_contextual(ui, &titulo);

        if !is_active && loaded && !suspended && fila_accion(ui, t(Texto::Suspender), INK) {
            pending.push(Action::SuspendTab(idx));
            close = true;
        }
        if !is_active && loaded && suspended && fila_accion(ui, t(Texto::Reanudar), INK) {
            pending.push(Action::ResumeTab(idx));
            close = true;
        }
        if fila_accion(ui, t(Texto::NuevoGrupo), INK) {
            pending.push(Action::NewGroup(idx));
            close = true;
        }
        for g in &groups {
            let color = Color32::from_rgb(g.color[0], g.color[1], g.color[2]);
            if Some(g.id) != cur_group
                && fila_accion(ui, &format!("→ {}", g.name), color.lerp_to_gamma(INK, 0.55))
            {
                pending.push(Action::AddToGroup(idx, g.id));
                close = true;
            }
        }
        if cur_group.is_some() && fila_accion(ui, t(Texto::QuitarDelGrupo), INK) {
            pending.push(Action::UngroupTab(idx));
            close = true;
        }
        linea(ui);
        if fila_accion(ui, t(Texto::CerrarPestana), TEXT_PRIVATE) {
            pending.push(Action::CloseTab(idx));
            close = true;
        }
        if close {
            self.tab_menu = None;
        }
    }

    /// Menú de grupo (renombrar, color, deshacer).
    fn draw_group_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(gid) = self.group_menu else { return };
        let Some(group) = self.tabs.group(gid) else {
            self.group_menu = None;
            return;
        };
        let titulo = i18n::titulo_grupo(i18n::idioma(), &group.name);
        let actual = group.color;
        let mut close = self.cabecera_contextual(ui, &titulo);
        if fila_accion(ui, t(Texto::Renombrar), INK) {
            pending.push(Action::BeginRenameGroup(gid));
            close = true;
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (n, c) in tabs::GROUP_COLORS.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                let resp = ui.interact(rect, ui.id().with(("color", n)), Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::Color))
                });
                let muestra = Color32::from_rgb(c[0], c[1], c[2]);
                ui.painter().circle_filled(rect.center(), 8.0, muestra);
                if *c == actual || resp.hovered() || resp.has_focus() {
                    ui.painter()
                        .circle_stroke(rect.center(), 11.0, Stroke::new(1.5, INK));
                }
                if resp.clicked() {
                    pending.push(Action::RecolorGroup(gid, *c));
                    close = true;
                }
            }
        });
        linea(ui);
        if fila_accion(ui, t(Texto::DeshacerGrupo), INK) {
            pending.push(Action::DeleteGroup(gid));
            close = true;
        }
        if close {
            self.group_menu = None;
        }
    }

    /// Prompt de permiso (ubicación, cámara, micro, notificaciones): banda bajo
    /// la franja, nunca tapada por el WebView.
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
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(URL_FONDO)
                    .stroke(Stroke::new(1.0, BRASA.gamma_multiply(0.6)))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // Texto, casilla y botones a la misma altura.
                        ui.spacing_mut().interact_size.y = 28.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.visuals_mut().widgets.inactive.bg_stroke =
                                Stroke::new(1.0, TEXT_SOFT);
                            ui.label(
                                egui::RichText::new(i18n::pregunta_permiso(
                                    i18n::idioma(),
                                    &req.origen,
                                    req.permiso,
                                ))
                                .size(13.0),
                            );
                            ui.add_space(8.0);
                            ui.checkbox(
                                &mut self.perm_remember,
                                egui::RichText::new(t(Texto::Recordar))
                                    .size(12.5)
                                    .color(TEXT_SOFT),
                            );
                            if boton(ui, true, t(Texto::Permitir), false).clicked()
                                && let Some(motor) = &self.motor
                            {
                                motor.resolver_permiso(req.id, true, self.perm_remember);
                            }
                            if boton(ui, true, t(Texto::Bloquear), false).clicked()
                                && let Some(motor) = &self.motor
                            {
                                motor.resolver_permiso(req.id, false, self.perm_remember);
                            }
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
        let disponible = ui.available_rect_before_wrap();
        let caben = sugerencias_que_caben(disponible.height()).min(self.suggestions.len());
        let alto = caben as f32 * ALTO_SUGERENCIA + 2.0 * MARGEN_SUGERENCIAS;
        let (banda, _) = ui.allocate_exact_size(vec2(disponible.width(), alto), Sense::hover());
        // Alineadas con la píldora, que está arriba; estrecha, a todo lo ancho.
        let (izquierda, derecha) = match self.barra_rect {
            Some(barra) if barra.width() >= 360.0 => (barra.left(), barra.right()),
            _ => (banda.left() + 8.0, banda.right() - 8.0),
        };
        let caja = Rect::from_min_max(
            pos2(izquierda, banda.top() + 2.0),
            pos2(derecha, banda.bottom() - 2.0),
        );
        ui.painter().rect(
            caja,
            10.0,
            URL_FONDO,
            Stroke::new(1.0, URL_BORDE),
            StrokeKind::Inside,
        );
        // Con menos sitio que sugerencias, la ventana sigue a la elegida.
        let primera = self
            .suggestion_selected
            .map_or(0, |s| (s + 1).saturating_sub(caben));
        for (n, (i, (url, title))) in self
            .suggestions
            .iter()
            .enumerate()
            .skip(primera)
            .take(caben)
            .enumerate()
        {
            let fila = Rect::from_min_size(
                pos2(
                    caja.left() + 4.0,
                    banda.top() + MARGEN_SUGERENCIAS + n as f32 * ALTO_SUGERENCIA,
                ),
                vec2(caja.width() - 8.0, ALTO_SUGERENCIA),
            );
            let resp = ui.interact(fila, ui.id().with(("sugerencia", i)), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, url.clone())
            });
            if self.suggestion_selected == Some(i) || resp.hovered() {
                ui.painter().rect_filled(fila, 7.0, PESTANA_ENCIMA);
            }
            let mut job = egui::text::LayoutJob::default();
            let formato =
                |tamano, color| egui::TextFormat::simple(egui::FontId::proportional(tamano), color);
            let titulo = title.replace(['\n', '\r'], " ");
            if !titulo.trim().is_empty() {
                job.append(&titulo, 0.0, formato(13.0, INK));
                job.append(url, 10.0, formato(12.0, TEXT_SOFT));
            } else {
                job.append(url, 0.0, formato(13.0, INK));
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(fila.width() - 20.0);
            let galera = ui.painter().layout_job(job);
            dibujo::a_la_izquierda(
                ui.painter(),
                fila.left() + 10.0,
                fila.center().y,
                galera,
                INK,
            );
            if resp.hovered() {
                hovered_any = true;
            }
            if resp.clicked() {
                pending.push(Action::NavigateTo(url.clone()));
                clicked_any = true;
            }
        }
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

fn linea(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 11.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, LINEA_PANEL),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_sugerencias_dejan_pagina_a_la_vista() {
        assert_eq!(sugerencias_que_caben(700.0), 18);
        assert_eq!(sugerencias_que_caben(300.0), 5);
        for alto in [200.0, 300.0, 400.0] {
            let usado = sugerencias_que_caben(alto) as f32 * ALTO_SUGERENCIA + 12.0;
            assert!(alto - usado >= PAGINA_MINIMA, "{alto}");
        }
        // Una se enseña siempre.
        assert_eq!(sugerencias_que_caben(50.0), 1);
    }
}
