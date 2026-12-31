use eframe::egui;

use crate::app::{Action, AscuaApp};

impl AscuaApp {
    /// Atajos cuando el foco está en la UI egui (barra, paneles).
    pub(crate) fn collect_shortcuts(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let n_tabs = self.tabs.tabs.len();
        let ctrl_shift = egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT);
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
        // Antes que Ctrl+L: egui deja pasar Mayús al comparar modificadores.
        if ui.input_mut(|i| i.consume_key(ctrl_shift, egui::Key::L)) {
            self.alternar_columna();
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
        if prev_tab && n_tabs > 0 {
            pending.push(Action::ActivateTab(
                (self.tabs.active + n_tabs - 1) % n_tabs,
            ));
        }
        if next_tab && n_tabs > 0 {
            pending.push(Action::ActivateTab((self.tabs.active + 1) % n_tabs));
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
            let idx = if n == 8 { n_tabs.saturating_sub(1) } else { n };
            if idx < n_tabs {
                pending.push(Action::ActivateTab(idx));
            }
        }

        // Menús de pestaña y de grupo y la lista estrecha: los paneles cierran
        // con Esc en `draw_overlay`.
        if (self.tab_menu.is_some() || self.group_menu.is_some() || self.lista_abierta)
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_overlays();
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
}
