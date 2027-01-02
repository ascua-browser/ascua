use eframe::egui;

use crate::app::{Action, AscuaApp};

impl AscuaApp {
    /// Atajos cuando el foco está en la UI egui (barra, paneles).
    pub(crate) fn collect_shortcuts(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let ctrl_shift = egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT);
        // Antes que nada: Esc suelta lo que se arrastra sin mover nada.
        if self.arrastre.is_some_and(|a| a.activo)
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.arrastre = None;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Comma)) {
            self.toggle_settings();
        }
        // Paleta de comandos: Ctrl+K o Ctrl+Shift+P.
        if ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL, egui::Key::K)
                || i.consume_key(ctrl_shift, egui::Key::P)
        }) {
            self.toggle_palette();
        }
        if ui.input_mut(|i| i.consume_key(ctrl_shift, egui::Key::A)) {
            self.buscar_pestanas();
        }
        if self.asistente().activo() && ui.input_mut(|i| i.consume_key(ctrl_shift, egui::Key::E)) {
            self.alternar_asistente(pending);
        }
        // Antes que Ctrl+L: egui deja pasar Mayús al comparar modificadores.
        if ui.input_mut(|i| i.consume_key(ctrl_shift, egui::Key::L)) {
            self.alternar_columna();
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::M)) {
            pending.push(Action::ToggleMute(self.tabs.active));
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::J)) {
            self.toggle_downloads();
        }
        let (bookmark, bookmarks, private) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::CTRL, egui::Key::D),
                i.consume_key(ctrl_shift, egui::Key::B),
                i.consume_key(ctrl_shift, egui::Key::N),
            )
        });
        if bookmark {
            pending.push(Action::ToggleBookmark);
        }
        if bookmarks {
            self.toggle_bookmarks();
        }
        if private {
            pending.push(Action::NewPrivateTab);
        }
        let (
            new_tab,
            close_tab,
            prev_tab,
            next_tab,
            focus_bar,
            history,
            reload_r,
            reload,
            back,
            forward,
            goto_n,
        ) = ui.input_mut(|i| {
            let goto_n: Option<usize> = [
                egui::Key::Num1,
                egui::Key::Num2,
                egui::Key::Num3,
                egui::Key::Num4,
                egui::Key::Num5,
                egui::Key::Num6,
                egui::Key::Num7,
                egui::Key::Num8,
                egui::Key::Num9,
            ]
            .iter()
            .position(|k| i.consume_key(egui::Modifiers::CTRL, *k));
            (
                i.consume_key(egui::Modifiers::CTRL, egui::Key::T),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::W),
                i.consume_key(ctrl_shift, egui::Key::Tab),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::Tab),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::L),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::H),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::R),
                i.consume_key(egui::Modifiers::NONE, egui::Key::F5),
                i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft),
                i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowRight),
                goto_n,
            )
        });
        if new_tab {
            pending.push(Action::NewTab);
        }
        if close_tab {
            pending.push(Action::CloseTab(self.tabs.active));
        }
        if prev_tab {
            pending.extend(self.tabs.vecina(false).map(Action::ActivateTab));
        }
        if next_tab {
            pending.extend(self.tabs.vecina(true).map(Action::ActivateTab));
        }
        if focus_bar {
            self.request_bar_focus();
        }
        if history {
            self.toggle_history();
        }
        if reload || reload_r {
            pending.push(Action::Reload);
        }
        if back {
            pending.push(Action::Back);
        }
        if forward {
            pending.push(Action::Forward);
        }
        if let Some(n) = goto_n {
            pending.extend(self.tabs.en_posicion(n).map(Action::ActivateTab));
        }

        // Menús de pestaña y de grupo, la lista estrecha y los paneles de la
        // columna: lo que sustituye a la página cierra con Esc en `draw_overlay`.
        // Con sugerencias abiertas, Esc es primero para ellas.
        let en_columna =
            self.hay_contextual() || self.lista_abierta || self.panel_lateral().is_some();
        // Con algo escrito en el buscador, Esc es primero para él.
        let en_buscador = self.filtro.con_foco && !self.filtro.texto.is_empty();
        if en_columna
            && !en_buscador
            && !self.suggestions_open
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.escape_en_columna();
        }

        // Navegación del dropdown de sugerencias
        if self.suggestions_open && !self.suggestions.is_empty() {
            let (down, up, escape) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                )
            });
            let len = self.suggestions.len();
            if down {
                self.suggestion_selected =
                    Some(self.suggestion_selected.map_or(0, |s| (s + 1) % len));
            }
            if up {
                self.suggestion_selected = Some(
                    self.suggestion_selected
                        .map_or(len - 1, |s| (s + len - 1) % len),
                );
            }
            if escape {
                self.close_suggestions();
            }
        }
    }

    /// Esc deshace primero lo que se esté editando y después cierra.
    fn escape_en_columna(&mut self) {
        if self.adding_folder || self.editing_folder.is_some() || self.moviendo_marcador.is_some() {
            self.adding_folder = false;
            self.editing_folder = None;
            self.moviendo_marcador = None;
        } else {
            self.close_overlays();
        }
    }
}
