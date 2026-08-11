#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Kaze — Fase 1: multi-tab con restauración de sesión (SQLite),
//! barra URL estilo browser (click = seleccionar todo, Ctrl+L) y atajos base.

mod engine;
mod storage;
mod tabs;

use std::time::Duration;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use engine::Engine;
use storage::Storage;
use tabs::TabManager;

const HOME_URL: &str = "https://duckduckgo.com";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_title("Kaze"),
        ..Default::default()
    };
    eframe::run_native(
        "kaze",
        options,
        Box::new(|_cc| Ok(Box::new(KazeApp::default()))),
    )
}

#[derive(Default)]
struct KazeApp {
    initialized: bool,
    engine: Option<Engine>,
    storage: Option<Storage>,
    tabs: TabManager,
    url_input: String,
    bar_has_focus: bool,
    focus_bar_next_frame: bool,
    last_bounds: Option<RECT>,
    last_session_snapshot: String,
    init_error: Option<String>,
    hwnd: Option<HWND>,
}

impl eframe::App for KazeApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // El contenido de la página cambia sin producir eventos egui: refrescar solo.
        ui.ctx().request_repaint_after(Duration::from_millis(250));

        if !self.initialized {
            self.init(frame);
        }

        let mut pending: Vec<Action> = Vec::new();
        self.collect_shortcuts(ui, &mut pending);
        self.draw_tabstrip(ui, &mut pending);
        self.draw_toolbar(ui, &mut pending);
        if let Some(err) = &self.init_error {
            ui.colored_label(egui::Color32::RED, err);
        }

        // Área restante = child HWND del WebView2, en píxeles físicos.
        let content = ui.available_rect_before_wrap();
        let ppp = ui.ctx().pixels_per_point();
        let bounds = RECT {
            left: (content.left() * ppp).round() as i32,
            top: (content.top() * ppp).round() as i32,
            right: (content.right() * ppp).round() as i32,
            bottom: (content.bottom() * ppp).round() as i32,
        };

        self.apply_actions(pending, bounds);

        if self.last_bounds.map(|b| !rect_eq(b, bounds)).unwrap_or(true) {
            self.tabs.set_bounds_active(bounds);
            self.last_bounds = Some(bounds);
        }

        // Sincronizar url/título desde el engine; la barra refleja la tab activa
        // salvo mientras el usuario la edita.
        self.tabs.sync_active();
        if !self.bar_has_focus {
            if let Some(tab) = self.tabs.active_tab() {
                self.url_input = tab.url.clone();
            }
        }

        self.persist_session_if_changed();
    }
}

enum Action {
    NewTab,
    CloseTab(usize),
    ActivateTab(usize),
    Navigate,
    Back,
    Forward,
    Reload,
}

impl KazeApp {
    fn init(&mut self, frame: &eframe::Frame) {
        self.initialized = true;
        self.hwnd = hwnd_from(frame);
        let Some(hwnd) = self.hwnd else {
            self.init_error = Some("No se pudo obtener el HWND de la ventana".to_owned());
            return;
        };
        match Engine::new(hwnd) {
            Ok(engine) => self.engine = Some(engine),
            Err(e) => {
                self.init_error = Some(format!("WebView2 init falló: {e}"));
                return;
            }
        }
        match Storage::new() {
            Ok(s) => self.storage = Some(s),
            Err(e) => self.init_error = Some(format!("SQLite falló (sesión no persistirá): {e}")),
        }

        let (mut restored, active) = self
            .storage
            .as_ref()
            .and_then(|s| s.load_session().ok())
            .unwrap_or_default();
        if restored.is_empty() {
            restored = vec![(HOME_URL.to_owned(), String::new())];
        }
        for (url, title) in &restored {
            self.tabs.tabs.push(tabs::Tab::restored(url, title));
        }
        // Bounds provisionales del primer frame; el pase de bounds del final del
        // frame los corrige con el layout real.
        let bounds = RECT {
            left: 0,
            top: 80,
            right: 1200,
            bottom: 800,
        };
        if let Some(engine) = &self.engine {
            self.tabs.activate(active.min(restored.len() - 1), engine, bounds);
        }
        if let Some(tab) = self.tabs.active_tab() {
            self.url_input = tab.url.clone();
        }
    }

    fn collect_shortcuts(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let (new_tab, close_tab, next_tab, focus_bar, reload) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::CTRL, egui::Key::T),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::W),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::Tab),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::L),
                i.consume_key(egui::Modifiers::NONE, egui::Key::F5),
            )
        });
        if new_tab {
            pending.push(Action::NewTab);
        }
        if close_tab {
            pending.push(Action::CloseTab(self.tabs.active));
        }
        if next_tab && !self.tabs.tabs.is_empty() {
            pending.push(Action::ActivateTab(
                (self.tabs.active + 1) % self.tabs.tabs.len(),
            ));
        }
        if focus_bar {
            self.focus_bar_next_frame = true;
        }
        if reload {
            pending.push(Action::Reload);
        }
    }

    fn draw_tabstrip(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            for (i, tab) in self.tabs.tabs.iter().enumerate() {
                let selected = i == self.tabs.active;
                if ui.selectable_label(selected, tab.label()).clicked() && !selected {
                    pending.push(Action::ActivateTab(i));
                }
                if ui.small_button("✕").clicked() {
                    pending.push(Action::CloseTab(i));
                }
                ui.separator();
            }
            if ui.button("+").clicked() {
                pending.push(Action::NewTab);
            }
        });
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            if ui.button("←").clicked() {
                pending.push(Action::Back);
            }
            if ui.button("→").clicked() {
                pending.push(Action::Forward);
            }
            if ui.button("⟳").clicked() {
                pending.push(Action::Reload);
            }

            let go_width = 40.0;
            let output = egui::TextEdit::singleline(&mut self.url_input)
                .desired_width(ui.available_width() - go_width)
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
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(end),
                )));
                state.store(ui.ctx(), resp.id);
            }
            self.bar_has_focus = resp.has_focus();

            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Ir").clicked() || enter {
                pending.push(Action::Navigate);
            }
        });
    }

    fn apply_actions(&mut self, pending: Vec<Action>, bounds: RECT) {
        let Some(engine) = &self.engine else { return };
        for action in pending {
            match action {
                Action::NewTab => {
                    self.tabs.new_tab(engine, bounds, HOME_URL);
                    self.focus_bar_next_frame = true;
                }
                Action::CloseTab(i) => self.tabs.close(i, engine, bounds, HOME_URL),
                Action::ActivateTab(i) => self.tabs.activate(i, engine, bounds),
                Action::Navigate => self.navigate_from_input(),
                Action::Back => {
                    if let Some(wv) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        unsafe {
                            let _ = wv.core.GoBack();
                        }
                    }
                }
                Action::Forward => {
                    if let Some(wv) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        unsafe {
                            let _ = wv.core.GoForward();
                        }
                    }
                }
                Action::Reload => {
                    if let Some(wv) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        unsafe {
                            let _ = wv.core.Reload();
                        }
                    }
                }
            }
        }
    }

    fn navigate_from_input(&self) {
        let Some(wv) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) else {
            return;
        };
        let mut url = self.url_input.trim().to_owned();
        if url.is_empty() {
            return;
        }
        if !url.contains("://") {
            if url.contains('.') && !url.contains(' ') {
                url = format!("https://{url}");
            } else {
                url = format!("https://duckduckgo.com/?q={}", url.replace(' ', "+"));
            }
        }
        engine::navigate(&wv.core, &url);
    }

    fn persist_session_if_changed(&mut self) {
        let snapshot_tabs = self.tabs.snapshot();
        let key = format!(
            "{}|{}",
            self.tabs.active,
            snapshot_tabs
                .iter()
                .map(|(u, _)| u.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
        if key != self.last_session_snapshot {
            if let Some(storage) = &mut self.storage {
                if storage.save_session(&snapshot_tabs, self.tabs.active).is_ok() {
                    self.last_session_snapshot = key;
                }
            }
        }
    }
}

fn rect_eq(a: RECT, b: RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

fn hwnd_from(frame: &eframe::Frame) -> Option<HWND> {
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut core::ffi::c_void)),
        _ => None,
    }
}
