#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Kaze — prototipo de layout (Fase 1, Q6/R4):
//! ventana winit/eframe + franja egui arriba + WebView2 como child HWND debajo.
//! Valida: creación COM, bounds/resize/DPI, navegación básica.

use std::sync::mpsc;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Environment,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{Error as WinError, HSTRING, PCWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

const HOME_URL: &str = "https://github.com";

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
    url_input: String,
    webview: Option<WebView>,
    init_error: Option<String>,
    last_bounds: Option<RECT>,
    hwnd: Option<HWND>,
}

struct WebView {
    #[allow(dead_code)] // se usará para Close()/zoom en cuanto pasemos de prototipo
    controller: ICoreWebView2Controller,
    core: ICoreWebView2,
}

impl eframe::App for KazeApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        ui.horizontal(|ui| {
            if ui.button("←").clicked() {
                if let Some(wv) = &self.webview {
                    unsafe {
                        let _ = wv.core.GoBack();
                    }
                }
            }
            if ui.button("→").clicked() {
                if let Some(wv) = &self.webview {
                    unsafe {
                        let _ = wv.core.GoForward();
                    }
                }
            }
            if ui.button("⟳").clicked() {
                if let Some(wv) = &self.webview {
                    unsafe {
                        let _ = wv.core.Reload();
                    }
                }
            }
            let go_width = 40.0;
            let resp = ui.add_sized(
                [ui.available_width() - go_width, 24.0],
                egui::TextEdit::singleline(&mut self.url_input),
            );
            // WebView2 roba el foco de teclado Win32 al completar una navegación:
            // egui muestra el caret pero las teclas van a la página. Al ganar foco
            // la barra, devolvemos el foco Win32 a nuestra ventana.
            if resp.gained_focus() || resp.clicked() {
                if let Some(hwnd) = self.hwnd {
                    unsafe {
                        let _ = SetFocus(Some(hwnd));
                    }
                }
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Ir").clicked() || enter {
                self.navigate_from_input();
            }
        });
        if let Some(err) = &self.init_error {
            ui.colored_label(egui::Color32::RED, err);
        }

        // Área restante = donde vive el WebView2 (child HWND), en píxeles físicos.
        let content = ui.available_rect_before_wrap();
        let ppp = ui.ctx().pixels_per_point();
        let bounds = RECT {
            left: (content.left() * ppp).round() as i32,
            top: (content.top() * ppp).round() as i32,
            right: (content.right() * ppp).round() as i32,
            bottom: (content.bottom() * ppp).round() as i32,
        };

        if self.webview.is_none() && self.init_error.is_none() {
            self.hwnd = hwnd_from(frame);
            match create_webview(frame, bounds) {
                Ok(wv) => {
                    self.webview = Some(wv);
                    self.url_input = HOME_URL.to_owned();
                    self.last_bounds = Some(bounds);
                }
                Err(e) => self.init_error = Some(format!("WebView2 init falló: {e}")),
            }
        } else if let Some(wv) = &self.webview {
            if self.last_bounds.map(|b| !rect_eq(b, bounds)).unwrap_or(true) {
                unsafe {
                    let _ = wv.controller.SetBounds(bounds);
                }
                self.last_bounds = Some(bounds);
            }
        }
    }
}

impl KazeApp {
    fn navigate_from_input(&mut self) {
        let Some(wv) = &self.webview else { return };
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
        let h = HSTRING::from(url);
        unsafe {
            let _ = wv.core.Navigate(PCWSTR(h.as_ptr()));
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

fn create_webview(frame: &eframe::Frame, bounds: RECT) -> Result<WebView, webview2_com::Error> {
    let hwnd = hwnd_from(frame)
        .ok_or_else(|| webview2_com::Error::WindowsError(WinError::from(E_POINTER)))?;

    let data_dir = format!(
        "{}\\kaze\\webview2-data",
        std::env::var("APPDATA").unwrap_or_default()
    );
    let data_dir = HSTRING::from(data_dir);

    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data_dir, None, &handler)
                .map_err(Into::into)
        }),
        Box::new(move |error_code, environment| {
            error_code?;
            tx.send(environment.ok_or_else(|| WinError::from(E_POINTER)))
                .expect("send environment");
            Ok(())
        }),
    )?;
    let environment: ICoreWebView2Environment = rx.recv().expect("recv environment")?;

    let (tx, rx) = mpsc::channel();
    let env = environment.clone();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            env.CreateCoreWebView2Controller(hwnd, &handler).map_err(Into::into)
        }),
        Box::new(move |error_code, controller| {
            error_code?;
            tx.send(controller.ok_or_else(|| WinError::from(E_POINTER)))
                .expect("send controller");
            Ok(())
        }),
    )?;
    let controller: ICoreWebView2Controller = rx.recv().expect("recv controller")?;

    let core = unsafe {
        controller.SetBounds(bounds)?;
        controller.SetIsVisible(true)?;
        controller.CoreWebView2()?
    };
    let home = HSTRING::from(HOME_URL);
    unsafe {
        core.Navigate(PCWSTR(home.as_ptr()))?;
    }

    Ok(WebView { controller, core })
}
