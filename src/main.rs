#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Kaze — Fase 1: multi-tab + sesión + historial (panel Ctrl+H y autocompletado),
//! atajos capturados también dentro del WebView, iconos Fluent del sistema.

mod adblock;
mod engine;
mod storage;
mod tabs;

use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use adblock::Adblock;
use engine::{Accel, Engine};
use storage::Storage;
use tabs::TabManager;

const HOME_URL: &str = engine::NEWTAB_URL;
const MAX_SUGGESTIONS: usize = 8;

/// Lo que se muestra en la barra para una URL de tab (vacío en la nueva pestaña).
fn display_url(url: &str) -> String {
    if url == engine::NEWTAB_URL || url == engine::PRIVATE_NEWTAB_URL {
        String::new()
    } else {
        url.to_owned()
    }
}

// Glifos de Segoe Fluent Icons / Segoe MDL2 Assets (fuente del sistema Windows).
const ICON_BACK: char = '\u{E72B}';
const ICON_FORWARD: char = '\u{E72A}';
const ICON_REFRESH: char = '\u{E72C}';
const ICON_ADD: char = '\u{E710}';
const ICON_HISTORY: char = '\u{E81C}';
const ICON_SHIELD: char = '\u{EA18}';
const ICON_STAR: char = '\u{E734}';
const ICON_STAR_FILLED: char = '\u{E735}';
const ICON_FOLDER: char = '\u{E8B7}';
const ICON_MENU: char = '\u{E700}';
const ICON_LOCK: char = '\u{E72E}';
const ICON_GLOBE: char = '\u{E774}';
const ICON_INFO: char = '\u{E946}';
const ICON_PRIVATE: char = '\u{E727}';

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_title("Kaze")
            .with_icon(std::sync::Arc::new(
                logo_rgba(128)
                    .map(|(rgba, width, height)| egui::IconData {
                        rgba,
                        width,
                        height,
                    })
                    .unwrap_or_else(|| egui::IconData {
                        rgba: kaze_bolt_rgba(128, true),
                        width: 128,
                        height: 128,
                    }),
            )),
        ..Default::default()
    };
    eframe::run_native(
        "kaze",
        options,
        Box::new(|cc| {
            let icons_loaded = load_fonts(&cc.egui_ctx);
            apply_style(&cc.egui_ctx);
            Ok(Box::new(KazeApp {
                icons_loaded,
                ..Default::default()
            }))
        }),
    )
}

/// Carga Space Grotesk (fuente de marca, embebida) como fuente principal, y una
/// cadena de respaldo del sistema para cubrir lo que la marca no trae: símbolos,
/// acentos raros, CJK (títulos en japonés/chino/coreano) y emoji. Sin esto, esos
/// caracteres salen como cajas ▢ en el chrome. Devuelve si los iconos cargaron.
fn load_fonts(ctx: &egui::Context) -> bool {
    use std::sync::Arc;
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "space-grotesk".to_owned(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/SpaceGrotesk.ttf"
        ))),
    );

    // Carga la primera ruta que exista; devuelve true si cargó.
    fn load(fonts: &mut egui::FontDefinitions, name: &str, paths: &[&str]) -> bool {
        for p in paths {
            if let Ok(bytes) = std::fs::read(p) {
                fonts
                    .font_data
                    .insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    }

    let segoe = load(&mut fonts, "segoe-ui", &["C:\\Windows\\Fonts\\segoeui.ttf"]);
    // Segoe UI Symbol: monocromo, cubre flechas, dingbats, símbolos misceláneos
    // y muchos emoji como contorno — lo que Space Grotesk y Segoe UI no traen.
    let symbol = load(&mut fonts, "segoe-symbol", &["C:\\Windows\\Fonts\\seguisym.ttf"]);
    let cjk = load(
        &mut fonts,
        "cjk",
        &[
            "C:\\Windows\\Fonts\\YuGothM.ttc",
            "C:\\Windows\\Fonts\\YuGothR.ttc",
            "C:\\Windows\\Fonts\\meiryo.ttc",
            "C:\\Windows\\Fonts\\msgothic.ttc",
            "C:\\Windows\\Fonts\\malgun.ttf",
            "C:\\Windows\\Fonts\\msyh.ttc",
        ],
    );
    let emoji = load(&mut fonts, "emoji", &["C:\\Windows\\Fonts\\seguiemj.ttf"]);

    let mut icons_loaded = false;
    if load(
        &mut fonts,
        "fluent-icons",
        &[
            "C:\\Windows\\Fonts\\SegoeIcons.ttf",
            "C:\\Windows\\Fonts\\segmdl2.ttf",
        ],
    ) {
        fonts.families.insert(
            egui::FontFamily::Name("icons".into()),
            vec!["fluent-icons".to_owned()],
        );
        icons_loaded = true;
    }

    // Cadena proporcional: marca primero (latino), luego respaldos por cobertura,
    // y al final los defaults de egui.
    let existing: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut chain = vec!["space-grotesk".to_owned()];
    if segoe {
        chain.push("segoe-ui".to_owned());
    }
    if symbol {
        chain.push("segoe-symbol".to_owned());
    }
    if cjk {
        chain.push("cjk".to_owned());
    }
    if emoji {
        chain.push("emoji".to_owned());
    }
    chain.extend(existing);
    fonts
        .families
        .insert(egui::FontFamily::Proportional, chain);

    ctx.set_fonts(fonts);
    icons_loaded
}

// Paleta de marca Kaze (brand book) — dirección "Voltage".
const KAZE_PURPLE: egui::Color32 = egui::Color32::from_rgb(0x7c, 0x3a, 0xed);
const KAZE_ELECTRIC: egui::Color32 = egui::Color32::from_rgb(0xab, 0x55, 0xf7);
const KAZE_MAGENTA: egui::Color32 = egui::Color32::from_rgb(0xec, 0x40, 0x99);
const KAZE_INDIGO: egui::Color32 = egui::Color32::from_rgb(0x1e, 0x1b, 0x2e);
const KAZE_INK: egui::Color32 = egui::Color32::from_rgb(0xec, 0xe9, 0xf6);

/// Tema propio "Voltage": indigo profundo, acento morado eléctrico de marca.
fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();

    let bg = KAZE_INDIGO;
    let field = egui::Color32::from_rgb(0x10, 0x0e, 0x18); // fondo de barra URL / inputs
    let raised = egui::Color32::from_rgb(0x2a, 0x25, 0x40); // superficie elevada / hover
    let accent = KAZE_PURPLE;

    v.override_text_color = Some(KAZE_INK);
    v.panel_fill = bg;
    v.window_fill = bg;
    v.window_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x2b, 0x25, 0x40));
    v.extreme_bg_color = field;
    // Pestaña activa / selección: relleno morado sólido de marca.
    v.selection.bg_fill = accent;
    v.selection.stroke = egui::Stroke::new(1.0, KAZE_ELECTRIC);
    v.hyperlink_color = KAZE_ELECTRIC;
    v.widgets.noninteractive.bg_fill = bg;
    v.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = raised;
    v.widgets.hovered.weak_bg_fill = KAZE_ELECTRIC.linear_multiply(0.20);
    v.widgets.active.weak_bg_fill = KAZE_ELECTRIC.linear_multiply(0.32);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, KAZE_ELECTRIC.linear_multiply(0.5));
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = 7.into();
    }

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

#[derive(Default)]
struct KazeApp {
    initialized: bool,
    icons_loaded: bool,
    engine: Option<Engine>,
    storage: Option<Storage>,
    adblock: Option<Arc<Adblock>>,
    accel_rx: Option<Receiver<Accel>>,
    tabs: TabManager,
    url_input: String,
    bar_has_focus: bool,
    focus_bar_next_frame: bool,
    suggestions: Vec<(String, String)>,
    suggestions_open: bool,
    suggestion_selected: Option<usize>,
    show_history: bool,
    history_query: String,
    show_bookmarks: bool,
    adding_folder: bool,
    folder_name_buf: String,
    editing_folder: Option<i64>,
    scroll_to_active: bool,
    editing_group: Option<u32>,
    group_name_buf: String,
    bolt_texture: Option<egui::TextureHandle>,
    favicon_seq: u64,
    tab_menu: Option<usize>,
    group_menu: Option<u32>,
    show_menu: bool,
    show_site_info: bool,
    perm_remember: bool,
    hover_hint: String,
    suspend_after: Duration,
    adaptive: bool,
    adaptive_quality: bool,
    last_mem_check: Option<Instant>,
    mem_load: u32,
    current_threshold: Duration,
    current_scale: f64,
    last_session_snapshot: String,
    last_window_title: String,
    init_error: Option<String>,
    hwnd: Option<HWND>,
    /// Aviso transitorio en la barra de hints (popup bloqueado, crash, etc.),
    /// con la hora en que se mostró para que se borre solo tras unos segundos.
    notice: Option<(String, Instant)>,
}

impl eframe::App for KazeApp {
    /// Color de fondo opaco (indigo de marca): evita que la ventana se
    /// transparente al escritorio donde no dibuja egui (área del WebView).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [
            KAZE_INDIGO.r() as f32 / 255.0,
            KAZE_INDIGO.g() as f32 / 255.0,
            KAZE_INDIGO.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // El contenido de la página cambia sin producir eventos egui: refrescar solo.
        ui.ctx().request_repaint_after(Duration::from_millis(250));

        // Diagnóstico (watchdog en engine.rs): fases del frame.
        //  1 init · 2 favicons · 3 memoria · 4 tick_suspend · 5 drenar eventos
        //  6 atajos · 7 tabstrip · 8 menús · 9 toolbar · 10 hints/permisos/sugerencias
        //  11 overlay · 12 apply_actions · 13 bounds/visibilidad · 14 sync · 15 persistir
        //  20-23 dentro de engine (crear controller, hooks, navegar, TrySuspend)
        let depth = engine::FRAME_DEPTH.fetch_add(1, Ordering::Relaxed) + 1;
        if depth > 1 {
            engine::log(&format!(
                "REENTRADA de frame: profundidad={depth} fase_previa={}",
                engine::FRAME_PHASE.load(Ordering::Relaxed)
            ));
        }
        self.ui_inner(ui, frame);
        engine::FRAME_DEPTH.fetch_sub(1, Ordering::Relaxed);
        if depth == 1 {
            engine::frame_done();
        }
    }
}

impl KazeApp {
    fn ui_inner(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        engine::phase(1);
        if !self.initialized {
            self.init(frame);
        }

        engine::phase(2);
        self.decode_favicons(ui.ctx());
        engine::phase(3);
        // Umbral de suspensión adaptativo: se recalcula ~1/s desde la presión de RAM.
        let due = self
            .last_mem_check
            .map_or(true, |t| t.elapsed() >= Duration::from_secs(1));
        if due {
            self.last_mem_check = Some(Instant::now());
            self.mem_load = memory_load();
            self.current_threshold = if self.adaptive {
                adaptive_threshold(self.suspend_after, self.mem_load)
            } else {
                self.suspend_after
            };
            // Escala de rasterización adaptativa (calidad↔RAM de GPU).
            if self.adaptive_quality {
                let ppp = ui.ctx().pixels_per_point() as f64;
                let target = ppp * quality_factor(self.mem_load);
                if (target - self.current_scale).abs() > 0.01 {
                    self.current_scale = target;
                    self.tabs.set_rasterization_scale(target);
                }
            }
        }
        engine::phase(4);
        if self.current_threshold.as_secs() > 0 {
            self.tabs.tick_suspend(self.current_threshold);
        }

        let mut pending: Vec<Action> = Vec::new();
        self.hover_hint.clear();
        engine::phase(5);
        self.drain_accels(&mut pending);
        self.drain_engine_events(&mut pending);
        engine::phase(6);
        self.collect_shortcuts(ui, &mut pending);
        engine::phase(7);
        self.draw_tabstrip(ui, &mut pending);
        engine::phase(8);
        self.draw_tab_menu(ui, &mut pending);
        self.draw_group_menu(ui, &mut pending);
        engine::phase(9);
        self.draw_toolbar(ui, &mut pending);
        engine::phase(10);
        self.draw_hint_bar(ui);
        self.draw_permission_prompt(ui);
        self.draw_suggestions(ui, &mut pending);
        if let Some(err) = &self.init_error {
            ui.colored_label(egui::Color32::RED, err);
        }

        // Overlays a pantalla completa (menú, historial, marcadores): se dibujan
        // en el flujo llenando el área de contenido, con el WebView oculto — así
        // nunca los tapa nada y el tabstrip/toolbar siguen operativos.
        let overlay_open =
            self.show_menu || self.show_history || self.show_bookmarks || self.show_site_info;
        if overlay_open {
            engine::phase(11);
            self.draw_overlay(ui, &mut pending);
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

        engine::phase(12);
        self.apply_actions(pending, bounds);

        engine::phase(13);
        self.tabs.set_bounds_active(bounds);
        self.tabs.set_active_visible(!overlay_open);

        engine::phase(14);
        self.sync_engine_state(ui.ctx());
        engine::phase(15);
        self.persist_session_if_changed();
    }
}

enum Action {
    NewTab,
    NewPrivateTab,
    OpenInFallback,
    CloseTab(usize),
    ActivateTab(usize),
    Navigate,
    NavigateTo(String),
    Back,
    Forward,
    Reload,
    NewGroup(usize),
    AddToGroup(usize, u32),
    UngroupTab(usize),
    ToggleGroup(u32),
    DeleteGroup(u32),
    RecolorGroup(u32, [u8; 3]),
    RenameGroup(u32, String),
    BeginRenameGroup(u32),
    ToggleBookmark,
    AddFolder(String),
    DeleteFolder(i64),
    RenameFolder(i64, String),
    MoveBookmark(i64, Option<i64>),
    DeleteBookmark(i64),
    SuspendTab(usize),
    ResumeTab(usize),
    OpenTabMenu(usize),
    OpenGroupMenu(u32),
    OpenPopup(engine::NewWindowRequest),
    ProcessFailed(engine::ProcessFailedEvent),
}

impl KazeApp {
    fn icon(&self, glyph: char, fallback: &str) -> egui::RichText {
        if self.icons_loaded {
            egui::RichText::new(glyph.to_string())
                .family(egui::FontFamily::Name("icons".into()))
                .size(12.0)
        } else {
            egui::RichText::new(fallback.to_owned())
        }
    }

    fn init(&mut self, frame: &eframe::Frame) {
        self.initialized = true;
        engine::start_watchdog();
        engine::log("arranque");
        // Suspender pestañas inactivas tras N segundos (env KAZE_SUSPEND_SECS,
        // por defecto 5 min). Es la palanca real de RAM: lo que no miras, no gasta.
        let secs = std::env::var("KAZE_SUSPEND_SECS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(300);
        self.suspend_after = Duration::from_secs(secs.max(2));
        // Adaptivo por defecto: el umbral se aprieta cuando la RAM del sistema
        // está baja y se relaja cuando sobra. KAZE_ADAPTIVE=0 lo desactiva.
        self.adaptive = std::env::var("KAZE_ADAPTIVE").map(|v| v != "0").unwrap_or(true);
        // Calidad adaptativa: baja la escala de rasterización bajo presión de RAM.
        // Palanca menor (memoria de GPU), off por defecto para no perder nitidez;
        // KAZE_ADAPTIVE_QUALITY=1 la activa.
        self.adaptive_quality =
            std::env::var("KAZE_ADAPTIVE_QUALITY").map(|v| v != "0").unwrap_or(false);
        self.hwnd = hwnd_from(frame);
        let Some(hwnd) = self.hwnd else {
            self.init_error = Some("No se pudo obtener el HWND de la ventana".to_owned());
            return;
        };
        match Storage::new() {
            Ok(s) => self.storage = Some(s),
            Err(e) => self.init_error = Some(format!("SQLite falló (sesión no persistirá): {e}")),
        }
        let whitelist = self
            .storage
            .as_ref()
            .map(|s| s.load_adblock_whitelist())
            .unwrap_or_default();
        self.adblock = Some(Adblock::new(whitelist));

        match Engine::new(hwnd) {
            Ok(mut engine) => {
                self.accel_rx = engine.take_accel_rx();
                self.engine = Some(engine);
            }
            Err(e) => {
                self.init_error = Some(format!("WebView2 init falló: {e}"));
                return;
            }
        }

        let (mut restored, active) = self
            .storage
            .as_ref()
            .and_then(|s| s.load_session().ok())
            .unwrap_or_default();
        if let Some(storage) = &self.storage {
            self.tabs.restore_groups(storage.load_groups());
        }
        if restored.is_empty() {
            restored = vec![(HOME_URL.to_owned(), String::new(), None)];
        }
        for (url, title, group) in &restored {
            let mut tab = tabs::Tab::restored(url, title);
            tab.group = *group;
            self.tabs.tabs.push(tab);
        }
        let bounds = RECT {
            left: 0,
            top: 80,
            right: 1200,
            bottom: 800,
        };
        if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
            self.tabs
                .activate(active.min(restored.len() - 1), engine, bounds, ab);
            // Modo benchmark: cargar todas las pestañas (medir RAM multi-tab real).
            if std::env::var("KAZE_LOAD_ALL").is_ok() {
                self.tabs.load_all(engine, bounds, ab);
            }
        }
        if let Some(tab) = self.tabs.active_tab() {
            self.url_input = display_url(&tab.url);
        }
    }

    /// Atajos que llegaron desde dentro del WebView (AcceleratorKeyPressed).
    fn drain_accels(&mut self, pending: &mut Vec<Action>) {
        let Some(rx) = &self.accel_rx else { return };
        let accels: Vec<Accel> = rx.try_iter().collect();
        let n_tabs = self.tabs.tabs.len();
        for accel in accels {
            match accel {
                Accel::NewTab => pending.push(Action::NewTab),
                Accel::NewPrivate => pending.push(Action::NewPrivateTab),
                Accel::CloseTab => pending.push(Action::CloseTab(self.tabs.active)),
                Accel::NextTab if n_tabs > 0 => {
                    pending.push(Action::ActivateTab((self.tabs.active + 1) % n_tabs));
                }
                Accel::PrevTab if n_tabs > 0 => {
                    pending.push(Action::ActivateTab(
                        (self.tabs.active + n_tabs - 1) % n_tabs,
                    ));
                }
                Accel::FocusBar => self.request_bar_focus(),
                Accel::History => self.toggle_history(),
                Accel::Bookmark => pending.push(Action::ToggleBookmark),
                Accel::Bookmarks => self.toggle_bookmarks(),
                Accel::Reload => pending.push(Action::Reload),
                Accel::Back => pending.push(Action::Back),
                Accel::Forward => pending.push(Action::Forward),
                Accel::GotoTab(n) => {
                    let idx = if n == 8 { n_tabs.saturating_sub(1) } else { n };
                    if idx < n_tabs {
                        pending.push(Action::ActivateTab(idx));
                    }
                }
                _ => {}
            }
        }
    }

    /// Eventos del engine que no vienen del teclado: popups pendientes de abrir
    /// como tab (NewWindowRequested) y fallos de proceso (ProcessFailed, RNF-05).
    fn drain_engine_events(&mut self, pending: &mut Vec<Action>) {
        for r in engine::take_new_windows() {
            if self.engine.is_none() {
                // Sin engine no hay dónde abrirlo: cerrar el deferral para no
                // dejar al opener colgado en window.open.
                engine::resolve_new_window(r.id, None);
                continue;
            }
            pending.push(Action::OpenPopup(r));
        }
        // Si muere el proceso browser, CADA WebView vivo dispara su propio
        // ProcessFailed; con uno basta para recrear el Engine.
        let mut browser_exited = false;
        for e in engine::take_process_failures() {
            if e.kind == engine::ProcessFailure::BrowserExited {
                if browser_exited {
                    continue;
                }
                browser_exited = true;
            }
            pending.push(Action::ProcessFailed(e));
        }
    }

    /// Muestra un aviso transitorio en la barra de hints (ver `draw_hint_bar`).
    fn set_notice(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now()));
    }

    /// Devuelve el foco Win32 a nuestra ventana (el WebView lo retiene) y
    /// pide foco egui para la barra.
    fn request_bar_focus(&mut self) {
        self.focus_bar_next_frame = true;
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    fn toggle_history(&mut self) {
        self.show_history = !self.show_history;
        if self.show_history {
            self.show_bookmarks = false;
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    let _ = SetFocus(Some(hwnd));
                }
            }
        }
    }

    fn toggle_bookmarks(&mut self) {
        self.show_bookmarks = !self.show_bookmarks;
        if self.show_bookmarks {
            self.show_history = false;
            if let Some(hwnd) = self.hwnd {
                unsafe {
                    let _ = SetFocus(Some(hwnd));
                }
            }
        }
    }

    /// Añade o quita el marcador de la página activa.
    fn toggle_current_bookmark(&mut self) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        let (url, title) = (tab.url.clone(), tab.title.clone());
        if url == engine::NEWTAB_URL || !url.starts_with("http") {
            return;
        }
        if let Some(storage) = &self.storage {
            if storage.bookmark_id(&url).is_some() {
                let _ = storage.remove_bookmark_by_url(&url);
            } else {
                let _ = storage.add_bookmark(&url, &title, None);
            }
        }
    }

    /// Atajos cuando el foco está en la UI egui (barra, paneles).
    fn collect_shortcuts(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let n_tabs = self.tabs.tabs.len();
        let ctrl_shift = egui::Modifiers::CTRL.plus(egui::Modifiers::SHIFT);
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
        let (new_tab, close_tab, prev_tab, next_tab, focus_bar, history, reload_r, reload, back, forward, goto_n) =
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
            pending.push(Action::ActivateTab((self.tabs.active + n_tabs - 1) % n_tabs));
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

    /// Decodifica los favicons PNG que dejó WebView2 a texturas egui (una vez por cambio).
    fn decode_favicons(&mut self, ctx: &egui::Context) {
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

    fn draw_tabstrip(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        ui.add_space(4.0);

        // Datos de render en locales para no tener self.tabs prestado dentro del
        // closure del ScrollArea (ahí se llama self.icon, que toma &self).
        let active = self.tabs.active;
        let just_switched = self.scroll_to_active;
        self.scroll_to_active = false;
        // (idx, label, group, selected, favicon, suspended, loaded, private)
        let rows: Vec<(
            usize,
            String,
            Option<u32>,
            bool,
            Option<egui::TextureHandle>,
            bool,
            bool,
            bool,
        )> = self
            .tabs
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    i,
                    t.label(),
                    t.group,
                    i == active,
                    t.favicon.clone(),
                    t.suspended,
                    t.live.is_some(),
                    t.private,
                )
            })
            .collect();
        let groups = self.tabs.groups_snapshot();
        let add_icon = self.icon(ICON_ADD, "+");

        ui.horizontal(|ui| {
            let plus_w = 40.0;
            egui::ScrollArea::horizontal()
                .max_width(ui.available_width() - plus_w)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        let mut shown_pill: std::collections::HashSet<u32> =
                            std::collections::HashSet::new();
                        for (i, label, group, selected, favicon, suspended, loaded, private) in
                            &rows
                        {
                            // Dormida = suspendida O nunca cargada (lazy): en ambos
                            // casos no gasta RAM, así que se muestra igual (gris/💤).
                            let dormant = *suspended || !*loaded;
                            // Pill del grupo, una vez, en su primera tab.
                            let collapsed = if let Some(gid) = group {
                                if !shown_pill.contains(gid) {
                                    shown_pill.insert(*gid);
                                    if let Some(g) = groups.iter().find(|g| g.id == *gid) {
                                        draw_group_pill(ui, g, count_group(&rows, *gid), pending);
                                    }
                                }
                                groups
                                    .iter()
                                    .find(|g| g.id == *gid)
                                    .map(|g| g.collapsed)
                                    .unwrap_or(false)
                            } else {
                                false
                            };
                            // Grupo colapsado: no dibujar sus tabs (salvo overlay activo).
                            if collapsed {
                                continue;
                            }

                            // Texto de la etiqueta según estado.
                            let text = if *selected {
                                let t = egui::RichText::new(label).strong();
                                if *private { t.color(KAZE_ELECTRIC) } else { t }
                            } else if dormant {
                                egui::RichText::new(label)
                                    .italics()
                                    .color(egui::Color32::from_rgb(0x6a, 0x63, 0x82))
                            } else if *private {
                                egui::RichText::new(label)
                                    .color(KAZE_ELECTRIC.linear_multiply(0.85))
                            } else {
                                egui::RichText::new(label)
                            };
                            // Pill: fondo elevado en la activa; los demás transparentes.
                            let fill = if *selected {
                                egui::Color32::from_rgb(0x2a, 0x25, 0x40)
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let inner = egui::Frame::new()
                                .fill(fill)
                                .corner_radius(7.0)
                                .inner_margin(egui::Margin {
                                    left: 9,
                                    right: 5,
                                    top: 4,
                                    bottom: 4,
                                })
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    // Marca de estado a la izquierda: favicon / 💤 / 🕶.
                                    if *private {
                                        ui.label(egui::RichText::new("🕶").size(13.0));
                                    } else if dormant {
                                        ui.label(
                                            egui::RichText::new("💤")
                                                .size(12.0)
                                                .color(egui::Color32::from_rgb(0x6a, 0x63, 0x82)),
                                        );
                                    } else if let Some(tex) = favicon {
                                        let src = egui::load::SizedTexture::from_handle(tex);
                                        ui.add(
                                            egui::Image::new(src)
                                                .fit_to_exact_size(egui::vec2(15.0, 15.0)),
                                        );
                                    }
                                    let lbl = ui.add(
                                        egui::Label::new(text)
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                    );
                                    let x = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("✕").size(10.0).weak(),
                                        )
                                        .frame(false),
                                    );
                                    (lbl, x)
                                });
                            let (lbl, x) = inner.inner;
                            if (lbl.clicked() || inner.response.clicked()) && !*selected {
                                pending.push(Action::ActivateTab(*i));
                            }
                            if lbl.secondary_clicked() || inner.response.secondary_clicked() {
                                pending.push(Action::OpenTabMenu(*i));
                            }
                            if x.clicked() {
                                pending.push(Action::CloseTab(*i));
                            }
                            if *selected && just_switched {
                                inner.response.scroll_to_me(Some(egui::Align::Center));
                            }
                            ui.add_space(2.0);
                        }
                    });
                });

            if ui
                .button(add_icon)
                .on_hover_text("Nueva tab (Ctrl+T)")
                .clicked()
            {
                pending.push(Action::NewTab);
            }
        });

        // Editor de nombre de grupo (fuera del tabstrip para evitar conflictos de borrow).
        if let Some(gid) = self.editing_group {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label("Nombre del grupo:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.group_name_buf).desired_width(200.0),
                );
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("OK").clicked() || enter {
                    pending.push(Action::RenameGroup(gid, self.group_name_buf.clone()));
                    self.editing_group = None;
                }
                if ui.button("Cancelar").clicked() {
                    self.editing_group = None;
                }
            });
        }
    }

    /// Menú de pestaña, en el flujo (barra desplegable) — nunca lo tapa el WebView.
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
        let label = tab.label();
        let groups = self.tabs.groups_snapshot();
        let mut close = false;

        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(0x22, 0x1e, 0x33))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("“{label}”")).weak());
                    ui.separator();
                    if !is_active && loaded && !suspended && ui.button("💤 Suspender").clicked() {
                        pending.push(Action::SuspendTab(idx));
                        close = true;
                    }
                    if !is_active && loaded && suspended && ui.button("Reanudar").clicked() {
                        pending.push(Action::ResumeTab(idx));
                        close = true;
                    }
                    if ui.button("Nuevo grupo").clicked() {
                        pending.push(Action::NewGroup(idx));
                        close = true;
                    }
                    for g in &groups {
                        if Some(g.id) != cur_group
                            && ui.button(format!("→ {}", g.name)).clicked()
                        {
                            pending.push(Action::AddToGroup(idx, g.id));
                            close = true;
                        }
                    }
                    if cur_group.is_some() && ui.button("Quitar del grupo").clicked() {
                        pending.push(Action::UngroupTab(idx));
                        close = true;
                    }
                    if ui.button("Cerrar pestaña").clicked() {
                        pending.push(Action::CloseTab(idx));
                        close = true;
                    }
                    ui.separator();
                    if ui.button("✕").on_hover_text("Cerrar menú").clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.tab_menu = None;
        }
    }

    /// Menú de grupo, en el flujo (renombrar/color/deshacer).
    fn draw_group_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(gid) = self.group_menu else { return };
        let Some(group) = self.tabs.group(gid) else {
            self.group_menu = None;
            return;
        };
        let name = group.name.clone();
        let mut close = false;
        egui::Frame::group(ui.style())
            .fill(egui::Color32::from_rgb(0x22, 0x1e, 0x33))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(format!("Grupo “{name}”")).weak());
                    ui.separator();
                    if ui.button("Renombrar").clicked() {
                        pending.push(Action::BeginRenameGroup(gid));
                        close = true;
                    }
                    ui.label("Color:");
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
                    if ui.button("Deshacer grupo").clicked() {
                        pending.push(Action::DeleteGroup(gid));
                        close = true;
                    }
                    if ui.button("✕").on_hover_text("Cerrar menú").clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.group_menu = None;
        }
    }

    /// Dibuja el overlay a pantalla completa (menú / historial / marcadores) en el
    /// flujo, llenando el área de contenido, con el WebView oculto.
    fn draw_overlay(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let bg = egui::Color32::from_rgb(0x14, 0x11, 0x1e);
        let avail = ui.available_size();
        egui::Frame::new()
            .fill(bg)
            .inner_margin(egui::Margin::symmetric(0, 18))
            .show(ui, |ui| {
                ui.set_min_size(avail);
                // Columna centrada con ancho máximo (look de "página").
                let colw = avail.x.min(880.0);
                ui.vertical_centered(|ui| {
                    ui.allocate_ui(egui::vec2(colw, avail.y - 36.0), |ui| {
                        if self.show_menu {
                            self.overlay_menu(ui, pending);
                        } else if self.show_history {
                            self.overlay_history(ui, pending);
                        } else if self.show_bookmarks {
                            self.overlay_bookmarks(ui, pending);
                        } else if self.show_site_info {
                            self.overlay_site_info(ui, pending);
                        }
                    });
                });
            });
        // Cerrar con Escape.
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_overlays();
        }
    }

    fn close_overlays(&mut self) {
        self.show_menu = false;
        self.show_history = false;
        self.show_bookmarks = false;
        self.show_site_info = false;
    }

    /// Panel de información del sitio (candado): seguridad + permisos + cookies.
    fn overlay_site_info(&mut self, ui: &mut egui::Ui, _pending: &mut [Action]) {
        if Self::overlay_header(ui, "Información del sitio") {
            self.show_site_info = false;
        }
        let (url, is_private) = self
            .tabs
            .active_tab()
            .map(|t| (t.url.clone(), t.private))
            .unwrap_or_default();
        let host = short_host(&url);
        ui.label(egui::RichText::new(&host).size(18.0).strong());
        ui.add_space(10.0);

        // Estado de seguridad.
        if is_private {
            ui.label(
                egui::RichText::new("🕶  Navegación privada")
                    .color(KAZE_ELECTRIC)
                    .size(14.0),
            );
        } else if url.starts_with("https://") {
            ui.label(
                egui::RichText::new("🔒  La conexión es segura (HTTPS)")
                    .color(egui::Color32::from_rgb(0x9e, 0xce, 0x6a))
                    .size(14.0),
            );
        } else if url.starts_with("http://") {
            ui.label(
                egui::RichText::new("⚠  La conexión NO es segura (HTTP)")
                    .color(KAZE_MAGENTA)
                    .size(14.0),
            );
            ui.label(
                egui::RichText::new(
                    "No introduzcas contraseñas ni datos de pago en este sitio.",
                )
                .weak()
                .size(12.5),
            );
        } else {
            ui.label(egui::RichText::new("Página interna de Kaze").weak().size(14.0));
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(10.0);

        // Permisos del sitio.
        ui.label(egui::RichText::new("Permisos").strong().size(15.0));
        ui.add_space(4.0);
        let perms = engine::remembered_for(&host);
        if perms.is_empty() {
            ui.weak("Este sitio no tiene permisos configurados. Se te preguntará cuando los pida.");
        } else {
            for (kind, allow) in &perms {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(engine::permission_short(*kind)).size(14.0));
                    let state = if *allow { "Permitido" } else { "Bloqueado" };
                    let col = if *allow {
                        egui::Color32::from_rgb(0x9e, 0xce, 0x6a)
                    } else {
                        KAZE_MAGENTA
                    };
                    ui.label(egui::RichText::new(state).color(col).size(13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Restablecer").clicked() {
                            engine::forget_permission(&host, *kind);
                        }
                        let (lbl, to) = if *allow {
                            ("Bloquear", false)
                        } else {
                            ("Permitir", true)
                        };
                        if ui.small_button(lbl).clicked() {
                            engine::set_remembered(&host, *kind, to);
                        }
                    });
                });
            }
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(10.0);

        // Cookies y datos.
        ui.label(egui::RichText::new("Cookies y datos del sitio").strong().size(15.0));
        ui.add_space(4.0);
        if url.starts_with("http") {
            if ui.button("🗑  Borrar cookies y datos de este sitio").clicked() {
                if let Some(core) = self
                    .tabs
                    .active_tab()
                    .and_then(|t| t.live.as_ref())
                    .map(|wv| wv.core.clone())
                {
                    engine::clear_site_cookies(&core, &url);
                }
            }
            ui.add_space(4.0);
            ui.weak("Se eliminarán las cookies y el estado de sesión de este sitio.");
        } else {
            ui.weak("Sin datos para esta página.");
        }
    }

    /// Cabecera de un overlay: título grande + botón cerrar. Devuelve true si se cerró.
    fn overlay_header(ui: &mut egui::Ui, title: &str) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new(title).size(26.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(egui::RichText::new("✕").size(16.0)).frame(false))
                    .clicked()
                {
                    close = true;
                }
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(10.0);
        close
    }

    fn overlay_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if Self::overlay_header(ui, "Menú") {
            self.show_menu = false;
        }
        let item = |ui: &mut egui::Ui, label: &str| -> bool {
            ui.add_sized(
                [ui.available_width(), 40.0],
                egui::Button::new(egui::RichText::new(label).size(15.0))
                    .fill(egui::Color32::from_rgb(0x1e, 0x1b, 0x2e)),
            )
            .clicked()
        };
        if item(ui, "＋   Nueva pestaña") {
            pending.push(Action::NewTab);
            self.show_menu = false;
        }
        if item(ui, "🕶   Nueva pestaña de incógnito") {
            pending.push(Action::NewPrivateTab);
            self.show_menu = false;
        }
        ui.add_space(8.0);
        if item(ui, "☆   Marcadores") {
            self.show_menu = false;
            self.show_bookmarks = true;
        }
        if item(ui, "🕘   Historial") {
            self.show_menu = false;
            self.show_history = true;
        }
        ui.add_space(8.0);
        if item(ui, "↗   Abrir esta página en Brave") {
            pending.push(Action::OpenInFallback);
            self.show_menu = false;
        }
    }

    /// Prompt de permiso (ubicación, cámara, micro, notificaciones): barra en el
    /// flujo bajo la toolbar, nunca tapada por el WebView.
    fn draw_permission_prompt(&mut self, ui: &mut egui::Ui) {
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
                            .button(egui::RichText::new("Permitir").color(KAZE_INK))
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
    fn draw_hint_bar(&mut self, ui: &mut egui::Ui) {
        // El aviso transitorio (popup bloqueado, crash recuperado…) pisa el
        // hover_hint normal durante unos segundos y luego se borra solo.
        if let Some((_, at)) = &self.notice {
            if at.elapsed() >= Duration::from_secs(6) {
                self.notice = None;
            }
        }
        let (text, color) = match &self.notice {
            Some((msg, _)) => (msg.clone(), egui::Color32::from_rgb(0xe0, 0xaf, 0x68)),
            None => (self.hover_hint.clone(), egui::Color32::from_rgb(0x8b, 0x84, 0xa3)),
        };
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 16.0;
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(egui::RichText::new(&text).size(11.5).color(color))
                        .truncate(),
                );
            });
        });
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        // Logo Kaze (rayo de marca) generado por código, cacheado como textura.
        if self.bolt_texture.is_none() {
            let (rgba, w, h) =
                logo_rgba(48).unwrap_or_else(|| (kaze_bolt_rgba(48, false), 48, 48));
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            self.bolt_texture =
                Some(ui.ctx().load_texture("kaze-bolt", img, egui::TextureOptions::LINEAR));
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
            "Kaze — nueva pestaña\nRAM del sistema: {}%  ·  suspender tras {}s{}\n{} pestañas inactivas",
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
                self.icon(ICON_STAR_FILLED, "*").color(KAZE_ELECTRIC)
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
                    (ICON_PRIVATE, KAZE_ELECTRIC, "Navegación privada")
                } else if url.starts_with("https://") {
                    (ICON_LOCK, soft, "Conexión segura (HTTPS)")
                } else if url.starts_with("http://") {
                    (ICON_INFO, KAZE_MAGENTA, "Conexión no segura (HTTP)")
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
                KAZE_MAGENTA
            } else if self.mem_load >= 70 {
                KAZE_ELECTRIC
            } else {
                KAZE_INK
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
            self.icon(ICON_SHIELD, "S").color(KAZE_MAGENTA)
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
            ab.set_whitelisted(&host, now_off);
            if let Some(storage) = &self.storage {
                let _ = storage.set_site_adblock_off(&host, now_off);
            }
            pending.push(Action::Reload);
        }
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
        if clicked_any || (!self.bar_has_focus && !hovered_any) {
            self.close_suggestions();
        }
    }

    fn overlay_history(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if Self::overlay_header(ui, "Historial") {
            self.show_history = false;
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.history_query)
                .desired_width(ui.available_width())
                .hint_text("Buscar en el historial…"),
        );
        ui.add_space(12.0);
        let rows = self
            .storage
            .as_ref()
            .map(|s| s.history_list(self.history_query.trim(), 300))
            .unwrap_or_default();
        let mut navigate: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.add_space(20.0);
                    ui.weak("No hay páginas en el historial.");
                }
                for (url, title) in &rows {
                    ui.horizontal(|ui| {
                        let t = if title.trim().is_empty() {
                            url.clone()
                        } else {
                            title.clone()
                        };
                        if ui
                            .selectable_label(false, egui::RichText::new(t).size(14.0))
                            .clicked()
                        {
                            navigate = Some(url.clone());
                        }
                        ui.label(
                            egui::RichText::new(short_host(url))
                                .size(12.0)
                                .color(egui::Color32::from_rgb(0x6a, 0x63, 0x82)),
                        );
                    });
                }
            });
        if let Some(url) = navigate {
            pending.push(Action::NavigateTo(url));
            self.show_history = false;
        }
    }

    fn overlay_bookmarks(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let close = Self::overlay_header(ui, "Marcadores");
        let folders = self
            .storage
            .as_ref()
            .map(|s| s.list_folders())
            .unwrap_or_default();
        let bookmarks = self
            .storage
            .as_ref()
            .map(|s| s.list_bookmarks())
            .unwrap_or_default();

        ui.horizontal(|ui| {
            if ui.button("＋ Nueva carpeta").clicked() {
                self.adding_folder = true;
                self.folder_name_buf.clear();
            }
        });

        if self.adding_folder {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label("Nombre:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.folder_name_buf).desired_width(220.0),
                );
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Crear").clicked() || enter)
                    && !self.folder_name_buf.trim().is_empty()
                {
                    pending.push(Action::AddFolder(self.folder_name_buf.trim().to_owned()));
                    self.adding_folder = false;
                }
                if ui.button("Cancelar").clicked() {
                    self.adding_folder = false;
                }
            });
        }

        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if bookmarks.is_empty() {
                    ui.add_space(20.0);
                    ui.weak("Sin marcadores. Usa la estrella o Ctrl+D para guardar la página actual.");
                }
                // Marcadores en la raíz (sin carpeta).
                Self::draw_bookmark_rows(ui, &bookmarks, None, &folders, pending);
                // Cada carpeta con sus marcadores.
                for (fid, fname) in &folders {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("📁  {fname}")).strong().size(15.0));
                        if ui.small_button("renombrar").clicked() {
                            self.editing_folder = Some(*fid);
                            self.folder_name_buf = fname.clone();
                        }
                        if ui.small_button("borrar").clicked() {
                            pending.push(Action::DeleteFolder(*fid));
                        }
                    });
                    if self.editing_folder == Some(*fid) {
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.folder_name_buf)
                                    .desired_width(200.0),
                            );
                            let enter =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button("OK").clicked() || enter {
                                pending.push(Action::RenameFolder(
                                    *fid,
                                    self.folder_name_buf.trim().to_owned(),
                                ));
                                self.editing_folder = None;
                            }
                        });
                    }
                    Self::draw_bookmark_rows(ui, &bookmarks, Some(*fid), &folders, pending);
                }
            });
        if close {
            self.show_bookmarks = false;
        }
    }

    /// Filas de marcadores de una carpeta (o raíz si folder=None).
    fn draw_bookmark_rows(
        ui: &mut egui::Ui,
        bookmarks: &[storage::Bookmark],
        folder: Option<i64>,
        folders: &[(i64, String)],
        pending: &mut Vec<Action>,
    ) {
        for b in bookmarks.iter().filter(|b| b.folder == folder) {
            ui.horizontal(|ui| {
                ui.add_space(if folder.is_some() { 16.0 } else { 4.0 });
                let label = if b.title.trim().is_empty() {
                    b.url.clone()
                } else {
                    format!("{}  —  {}", b.title, b.url)
                };
                if ui.selectable_label(false, label).clicked() {
                    pending.push(Action::NavigateTo(b.url.clone()));
                }
                ui.menu_button("mover", |ui| {
                    if folder.is_some() && ui.button("↑ Raíz").clicked() {
                        pending.push(Action::MoveBookmark(b.id, None));
                        ui.close();
                    }
                    for (fid, fname) in folders {
                        if Some(*fid) != folder && ui.button(fname).clicked() {
                            pending.push(Action::MoveBookmark(b.id, Some(*fid)));
                            ui.close();
                        }
                    }
                });
                if ui.small_button("✕").clicked() {
                    pending.push(Action::DeleteBookmark(b.id));
                }
            });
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
                    if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
                        self.tabs.new_tab(engine, bounds, HOME_URL, ab);
                    }
                    self.focus_bar_next_frame = true;
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::NewPrivateTab => {
                    if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
                        self.tabs.new_private_tab(engine, bounds, ab);
                    }
                    self.focus_bar_next_frame = true;
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::OpenInFallback => {
                    if let Some(url) = self.tabs.active_tab().map(|t| t.url.clone()) {
                        if url.starts_with("http") {
                            open_in_fallback(&url);
                        }
                    }
                }
                Action::CloseTab(i) => {
                    if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
                        self.tabs.close(i, engine, bounds, HOME_URL, ab);
                    }
                    self.scroll_to_active = true;
                }
                Action::ActivateTab(i) => {
                    if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
                        self.tabs.activate(i, engine, bounds, ab);
                    }
                    self.scroll_to_active = true;
                    self.close_overlays();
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
                Action::NewGroup(i) => {
                    let gid = self.tabs.create_group(i);
                    self.editing_group = Some(gid);
                    self.group_name_buf = self
                        .tabs
                        .group(gid)
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                }
                Action::AddToGroup(i, gid) => self.tabs.assign_group(i, gid),
                Action::UngroupTab(i) => self.tabs.ungroup(i),
                Action::ToggleGroup(gid) => self.tabs.toggle_group(gid),
                Action::DeleteGroup(gid) => {
                    self.tabs.delete_group(gid);
                    if self.editing_group == Some(gid) {
                        self.editing_group = None;
                    }
                }
                Action::RecolorGroup(gid, color) => {
                    if let Some(g) = self.tabs.group_mut(gid) {
                        g.color = color;
                    }
                }
                Action::RenameGroup(gid, name) => {
                    if let Some(g) = self.tabs.group_mut(gid) {
                        g.name = if name.trim().is_empty() {
                            g.name.clone()
                        } else {
                            name
                        };
                    }
                }
                Action::BeginRenameGroup(gid) => {
                    self.group_name_buf = self
                        .tabs
                        .group(gid)
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                    self.editing_group = Some(gid);
                }
                Action::ToggleBookmark => self.toggle_current_bookmark(),
                Action::AddFolder(name) => {
                    if let Some(s) = &self.storage {
                        let _ = s.add_folder(&name);
                    }
                }
                Action::DeleteFolder(id) => {
                    if let Some(s) = &self.storage {
                        let _ = s.remove_folder(id);
                    }
                    if self.editing_folder == Some(id) {
                        self.editing_folder = None;
                    }
                }
                Action::RenameFolder(id, name) => {
                    if !name.trim().is_empty() {
                        if let Some(s) = &self.storage {
                            let _ = s.rename_folder(id, name.trim());
                        }
                    }
                }
                Action::MoveBookmark(id, folder) => {
                    if let Some(s) = &self.storage {
                        let _ = s.move_bookmark(id, folder);
                    }
                }
                Action::DeleteBookmark(id) => {
                    if let Some(s) = &self.storage {
                        let _ = s.remove_bookmark(id);
                    }
                }
                Action::SuspendTab(i) => self.tabs.suspend_tab(i),
                Action::ResumeTab(i) => self.tabs.resume_tab(i),
                Action::OpenTabMenu(i) => {
                    self.tab_menu = if self.tab_menu == Some(i) { None } else { Some(i) };
                    self.group_menu = None;
                }
                Action::OpenGroupMenu(gid) => {
                    self.group_menu = if self.group_menu == Some(gid) {
                        None
                    } else {
                        Some(gid)
                    };
                    self.tab_menu = None;
                }
                Action::OpenPopup(req) => {
                    engine::log(&format!("OpenPopup id={} creando tab...", req.id));
                    let core = if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
                        self.tabs
                            .new_popup_tab(engine, bounds, &req.uri, ab, req.private, req.opener)
                    } else {
                        None
                    };
                    engine::log(&format!("OpenPopup id={} tab creada={}", req.id, core.is_some()));
                    engine::resolve_new_window(req.id, core.as_ref());
                    if core.is_none() {
                        self.set_notice("No se pudo abrir la ventana emergente");
                    }
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::ProcessFailed(ev) => match ev.kind {
                    engine::ProcessFailure::RendererCrashed => {
                        if let Some(i) = self.tabs.index_of(ev.tab) {
                            if i == self.tabs.active {
                                // La visible se recarga ya.
                                self.tabs.reload_tab(i);
                                self.set_notice(
                                    "La pestaña se reinició tras un fallo del renderizador",
                                );
                            } else {
                                // Una inactiva vuelve a lazy: se recrea al activarla
                                // (recargarla ahora resucitaría su renderer sin que
                                // nadie la mire).
                                self.tabs.drop_webview(i);
                            }
                        }
                    }
                    engine::ProcessFailure::RendererUnresponsive => {
                        self.set_notice("La página no responde (F5 para recargar)");
                    }
                    engine::ProcessFailure::BrowserExited => {
                        self.recreate_engine(bounds);
                    }
                    engine::ProcessFailure::Other => {}
                },
            }
        }
    }

    /// RNF-05: el proceso browser de WebView2 murió. Invalida todos los
    /// controllers y recrea el Engine entero; las pestañas recargan su
    /// WebView de forma lazy la próxima vez que se activen.
    fn recreate_engine(&mut self, bounds: RECT) {
        self.tabs.invalidate_all();
        self.engine = None;
        self.accel_rx = None;
        let Some(hwnd) = self.hwnd else {
            self.init_error = Some("No se pudo obtener el HWND de la ventana".to_owned());
            return;
        };
        match Engine::new(hwnd) {
            Ok(mut engine) => {
                self.accel_rx = engine.take_accel_rx();
                self.engine = Some(engine);
            }
            Err(e) => {
                self.init_error = Some(format!("WebView2 init falló: {e}"));
                return;
            }
        }
        if let (Some(engine), Some(ab)) = (&self.engine, &self.adblock) {
            self.tabs.activate(self.tabs.active, engine, bounds, ab);
        }
        self.set_notice("WebView2 se reinició; las pestañas se recargarán al activarlas");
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

        if outcome.url_changed {
            // Navegación nueva: el contador del badge arranca de cero.
            if let Some(tab) = self.tabs.active_tab() {
                tab.blocked.store(0, Ordering::Relaxed);
            }
        }
        // Las pestañas de incógnito NO se registran en el historial.
        let private = self.tabs.active_tab().map(|t| t.private).unwrap_or(false);
        if let Some(storage) = &self.storage {
            if !private && outcome.url_changed && url.starts_with("http") {
                let _ = storage.record_visit(&url, &title);
            } else if !private && outcome.title_changed && url.starts_with("http") {
                let _ = storage.update_title(&url, &title);
            }
        }

        if !self.bar_has_focus {
            self.url_input = display_url(&url);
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
        let active_idx = self.tabs.active_snapshot_index();
        let groups = self.tabs.groups_snapshot();
        // La clave incluye urls, grupo por tab, y estado de grupos: cualquier
        // cambio (mover a grupo, colapsar, renombrar) dispara el guardado.
        let key = format!(
            "{}|{}|{}",
            active_idx,
            snapshot_tabs
                .iter()
                .map(|(u, _, g)| format!("{u}#{g:?}"))
                .collect::<Vec<_>>()
                .join("\n"),
            groups
                .iter()
                .map(|g| format!("{}:{}:{}", g.id, g.name, g.collapsed))
                .collect::<Vec<_>>()
                .join(",")
        );
        if key != self.last_session_snapshot {
            if let Some(storage) = &mut self.storage {
                if storage
                    .save_session(&snapshot_tabs, active_idx, &groups)
                    .is_ok()
                {
                    self.last_session_snapshot = key;
                }
            }
        }
    }
}

/// Cuenta cuántas filas pertenecen al grupo `gid`.
fn count_group(
    rows: &[(
        usize,
        String,
        Option<u32>,
        bool,
        Option<egui::TextureHandle>,
        bool,
        bool,
        bool,
    )],
    gid: u32,
) -> usize {
    rows.iter()
        .filter(|(_, _, g, _, _, _, _, _)| *g == Some(gid))
        .count()
}

/// Dibuja la "pill" de un grupo: color + nombre + contador. Click = colapsar;
/// click derecho = renombrar / color / deshacer.
fn draw_group_pill(
    ui: &mut egui::Ui,
    group: &tabs::TabGroup,
    count: usize,
    pending: &mut Vec<Action>,
) {
    let color = egui::Color32::from_rgb(group.color[0], group.color[1], group.color[2]);
    let arrow = if group.collapsed { "▸" } else { "▾" };
    let label = format!("{arrow} {} ({count})", group.name);
    // Texto negro o blanco según la luminancia del color del grupo.
    let lum = 0.299 * group.color[0] as f32
        + 0.587 * group.color[1] as f32
        + 0.114 * group.color[2] as f32;
    let fg = if lum > 150.0 {
        egui::Color32::from_rgb(0x15, 0x17, 0x1f)
    } else {
        egui::Color32::WHITE
    };
    let text = egui::RichText::new(label).color(fg).strong();
    let resp = ui.add(egui::Button::new(text).fill(color).corner_radius(6.0));
    if resp.clicked() {
        pending.push(Action::ToggleGroup(group.id));
    }
    if resp.secondary_clicked() {
        pending.push(Action::OpenGroupMenu(group.id));
    }
    ui.add_space(2.0);
}

// ---------- Logo de marca (rayo Kaze) generado por código ----------

/// Polígono del rayo (normalizado, y hacia abajo).
const BOLT: &[(f32, f32)] = &[
    (0.58, 0.06),
    (0.30, 0.52),
    (0.47, 0.52),
    (0.42, 0.94),
    (0.72, 0.44),
    (0.55, 0.44),
];

fn point_in_poly(x: f32, y: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

fn rounded_rect_contains(px: f32, py: f32, size: f32, r: f32) -> bool {
    if px < 0.0 || py < 0.0 || px > size || py > size {
        return false;
    }
    let cx = if px < r {
        r
    } else if px > size - r {
        size - r
    } else {
        return true;
    };
    let cy = if py < r {
        r
    } else if py > size - r {
        size - r
    } else {
        return true;
    };
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r
}

/// Rayo Kaze en RGBA. `with_bg`: cuadrado redondeado indigo detrás (icono de
/// ventana) o transparente (para la toolbar). Gradiente eléctrico→morado, con
/// antialiasing por supersampleo 3x3.
fn kaze_bolt_rgba(size: usize, with_bg: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let s = size as f32;
    let radius = 0.22 * s;
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            if with_bg && rounded_rect_contains(x as f32 + 0.5, y as f32 + 0.5, s, radius) {
                rgba[idx] = 0x1e;
                rgba[idx + 1] = 0x1b;
                rgba[idx + 2] = 0x2e;
                rgba[idx + 3] = 0xff;
            }
            let mut cover = 0u32;
            for sy in 0..3 {
                for sx in 0..3 {
                    let fx = (x as f32 + (sx as f32 + 0.5) / 3.0) / s;
                    let fy = (y as f32 + (sy as f32 + 0.5) / 3.0) / s;
                    if point_in_poly(fx, fy, BOLT) {
                        cover += 1;
                    }
                }
            }
            if cover > 0 {
                let fy = (y as f32 + 0.5) / s;
                let t = ((fy - 0.06) / 0.88).clamp(0.0, 1.0);
                let (r, g, b) = (
                    lerp_u8(0xab, 0x7c, t),
                    lerp_u8(0x55, 0x3a, t),
                    lerp_u8(0xf7, 0xed, t),
                );
                let a = (cover as f32 / 9.0 * 255.0) as u8;
                if with_bg {
                    let af = a as f32 / 255.0;
                    rgba[idx] = (r as f32 * af + rgba[idx] as f32 * (1.0 - af)) as u8;
                    rgba[idx + 1] = (g as f32 * af + rgba[idx + 1] as f32 * (1.0 - af)) as u8;
                    rgba[idx + 2] = (b as f32 * af + rgba[idx + 2] as f32 * (1.0 - af)) as u8;
                    rgba[idx + 3] = rgba[idx + 3].max(a);
                } else {
                    rgba[idx] = r;
                    rgba[idx + 1] = g;
                    rgba[idx + 2] = b;
                    rgba[idx + 3] = a;
                }
            }
        }
    }
    rgba
}

/// Logo Kaze real (assets/logo.png, transparente) decodificado a RGBA cuadrado
/// de `size`px. None si el PNG no se pudo decodificar (cae al bolt procedural).
fn logo_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?;
    let rgba = img
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((rgba.into_raw(), w, h))
}

/// Carga de memoria del sistema en % (0-100), vía GlobalMemoryStatusEx.
fn memory_load() -> u32 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        if GlobalMemoryStatusEx(&mut s).is_ok() {
            s.dwMemoryLoad
        } else {
            0
        }
    }
}

/// Umbral de suspensión adaptativo: relajado cuando sobra RAM, agresivo bajo
/// presión (como el bitrate de streaming se adapta al ancho de banda). `base`
/// es el umbral relajado (config del usuario); `load` es el % de RAM en uso.
/// Factor de calidad de render según la presión de RAM (1.0 = nítido). Bajo
/// presión, menos escala = menos memoria de GPU, algo más borroso.
fn quality_factor(load: u32) -> f64 {
    match load {
        0..=69 => 1.0,
        70..=84 => 0.85,
        85..=91 => 0.75,
        _ => 0.65,
    }
}

fn adaptive_threshold(base: Duration, load: u32) -> Duration {
    let base = base.as_secs().max(2);
    let secs = match load {
        0..=59 => base,               // RAM de sobra: no molestar
        60..=74 => (base / 3).max(60), // empieza a apretar
        75..=84 => 45,                 // presión media
        85..=91 => 15,                 // presión alta
        _ => 5,                        // crítico: suspender casi ya
    };
    Duration::from_secs(secs)
}

/// Abre una URL en Brave si está instalado, si no en el navegador por defecto.
fn open_in_fallback(url: &str) {
    let brave = [
        "C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
        "C:\\Program Files (x86)\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    ]
    .iter()
    .find(|p| std::path::Path::new(p).exists());
    if let Some(brave) = brave {
        let _ = std::process::Command::new(brave).arg(url).spawn();
    } else {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
}

/// Host corto de una URL para mostrar (sin esquema ni www).
fn short_host(url: &str) -> String {
    adblock::host_of(url)
        .map(|h| h.to_owned())
        .unwrap_or_else(|| url.to_owned())
}

fn hwnd_from(frame: &eframe::Frame) -> Option<HWND> {
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut core::ffi::c_void)),
        _ => None,
    }
}
