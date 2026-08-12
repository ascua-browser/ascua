#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Kaze — Fase 1: multi-tab + sesión persistente + historial con autocompletado,
//! barra URL estilo browser, atajos, y tema visual propio.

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
const MAX_SUGGESTIONS: usize = 8;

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
        Box::new(|cc| {
            apply_style(&cc.egui_ctx);
            Ok(Box::new(KazeApp::default()))
        }),
    )
}

/// Tema propio: oscuro, acento azul, esquinas redondeadas.
fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();

    let bg = egui::Color32::from_rgb(0x15, 0x17, 0x1f);
    let bg2 = egui::Color32::from_rgb(0x20, 0x24, 0x32);
    let accent = egui::Color32::from_rgb(0x7a, 0xa2, 0xf7);

    v.panel_fill = bg;
    v.window_fill = bg;
    v.extreme_bg_color = egui::Color32::from_rgb(0x0e, 0x10, 0x16); // fondo de TextEdit
    v.selection.bg_fill = accent.linear_multiply(0.35);
    v.selection.stroke = egui::Stroke::new(1.0, accent);
    v.hyperlink_color = accent;
    v.widgets.inactive.weak_bg_fill = bg2;
    v.widgets.hovered.weak_bg_fill = accent.linear_multiply(0.18);
    v.widgets.active.weak_bg_fill = accent.linear_multiply(0.30);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = 6.into();
    }

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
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
    suggestions: Vec<(String, String)>,
    suggestions_open: bool,
    suggestion_selected: Option<usize>,
    last_bounds: Option<RECT>,
    last_session_snapshot: String,
    last_window_title: String,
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
        self.draw_suggestions(ui, &mut pending);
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

        self.sync_engine_state(ui.ctx());
        self.persist_session_if_changed();
    }
}

enum Action {
    NewTab,
    CloseTab(usize),
    ActivateTab(usize),
    Navigate,
    NavigateTo(String),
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
            self.tabs
                .activate(active.min(restored.len() - 1), engine, bounds);
        }
        if let Some(tab) = self.tabs.active_tab() {
            self.url_input = tab.url.clone();
        }
    }

    fn collect_shortcuts(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let n_tabs = self.tabs.tabs.len();
        let (new_tab, close_tab, next_tab, focus_bar, reload, back, forward, goto_n) =
            ui.input_mut(|i| {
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
                    i.consume_key(egui::Modifiers::CTRL, egui::Key::Tab),
                    i.consume_key(egui::Modifiers::CTRL, egui::Key::L),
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
        if next_tab && n_tabs > 0 {
            pending.push(Action::ActivateTab((self.tabs.active + 1) % n_tabs));
        }
        if focus_bar {
            self.focus_bar_next_frame = true;
        }
        if reload {
            pending.push(Action::Reload);
        }
        if back {
            pending.push(Action::Back);
        }
        if forward {
            pending.push(Action::Forward);
        }
        if let Some(n) = goto_n {
            // Ctrl+9 = última tab (convención de browsers)
            let idx = if n == 8 { n_tabs.saturating_sub(1) } else { n };
            if idx < n_tabs {
                pending.push(Action::ActivateTab(idx));
            }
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

    fn draw_tabstrip(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            for (i, tab) in self.tabs.tabs.iter().enumerate() {
                let selected = i == self.tabs.active;
                let text = if selected {
                    egui::RichText::new(tab.label()).strong()
                } else {
                    egui::RichText::new(tab.label())
                };
                if ui.selectable_label(selected, text).clicked() && !selected {
                    pending.push(Action::ActivateTab(i));
                }
                if ui
                    .small_button(egui::RichText::new("✕").size(10.0))
                    .on_hover_text("Cerrar tab (Ctrl+W)")
                    .clicked()
                {
                    pending.push(Action::CloseTab(i));
                }
            }
            if ui
                .button(egui::RichText::new("+").strong())
                .on_hover_text("Nueva tab (Ctrl+T)")
                .clicked()
            {
                pending.push(Action::NewTab);
            }
        });
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            if ui.button("←").on_hover_text("Atrás (Alt+←)").clicked() {
                pending.push(Action::Back);
            }
            if ui.button("→").on_hover_text("Adelante (Alt+→)").clicked() {
                pending.push(Action::Forward);
            }
            if ui.button("⟳").on_hover_text("Recargar (F5)").clicked() {
                pending.push(Action::Reload);
            }

            let go_width = 44.0;
            let output = egui::TextEdit::singleline(&mut self.url_input)
                .desired_width(ui.available_width() - go_width)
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

            // Al teclear: refrescar sugerencias desde el historial.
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
        });
    }

    fn draw_suggestions(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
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
        // Cerrar si la barra perdió el foco y el puntero no está sobre la lista.
        if clicked_any || (!self.bar_has_focus && !hovered_any) {
            if clicked_any {
                self.close_suggestions();
            } else if !hovered_any {
                self.close_suggestions();
            }
        }
    }

    fn close_suggestions(&mut self) {
        self.suggestions_open = false;
        self.suggestions.clear();
        self.suggestion_selected = None;
    }

    fn apply_actions(&mut self, pending: Vec<Action>, bounds: RECT) {
        if self.engine.is_none() {
            return;
        }
        for action in pending {
            match action {
                Action::NewTab => {
                    if let Some(engine) = &self.engine {
                        self.tabs.new_tab(engine, bounds, HOME_URL);
                    }
                    self.focus_bar_next_frame = true;
                }
                Action::CloseTab(i) => {
                    if let Some(engine) = &self.engine {
                        self.tabs.close(i, engine, bounds, HOME_URL);
                    }
                }
                Action::ActivateTab(i) => {
                    if let Some(engine) = &self.engine {
                        self.tabs.activate(i, engine, bounds);
                    }
                }
                Action::Navigate => {
                    self.navigate_from_input();
                    self.close_suggestions();
                }
                Action::NavigateTo(url) => {
                    if let Some(wv) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        engine::navigate(&wv.core, &url);
                    }
                    self.url_input = url;
                    self.close_suggestions();
                }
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

    /// Post-frame: sincroniza url/título desde el engine, registra historial,
    /// refleja la URL en la barra y el título en la ventana.
    fn sync_engine_state(&mut self, ctx: &egui::Context) {
        let outcome = self.tabs.sync_active();
        let (url, title) = match self.tabs.active_tab() {
            Some(t) => (t.url.clone(), t.title.clone()),
            None => return,
        };

        if let Some(storage) = &self.storage {
            if outcome.url_changed && url.starts_with("http") {
                let _ = storage.record_visit(&url, &title);
            } else if outcome.title_changed && url.starts_with("http") {
                let _ = storage.update_title(&url, &title);
            }
        }

        if !self.bar_has_focus {
            self.url_input = url;
        }

        let window_title = if title.trim().is_empty() {
            "Kaze".to_owned()
        } else {
            format!("{title} — Kaze")
        };
        if window_title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title.clone()));
            self.last_window_title = window_title;
        }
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
                if storage
                    .save_session(&snapshot_tabs, self.tabs.active)
                    .is_ok()
                {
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
