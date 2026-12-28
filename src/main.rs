#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Ascua — Fase 1: multi-tab + sesión + historial (panel Ctrl+H y autocompletado),
//! atajos capturados también dentro del WebView, iconos Fluent del sistema.

mod adblock;
mod app;
mod engine;
mod fuzzy;
mod settings;
mod storage;
mod tabs;
mod ui;
mod util;

use eframe::egui;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, w};

use app::AscuaApp;
use ui::theme::{apply_style, load_fonts, window_icon_rgba};

fn main() -> eframe::Result {
    // Antes de crear nada en %APPDATA%\ascua: mueve los datos de la versión anterior.
    // Si falla se avisa y se sale sin crear nada, para que el siguiente arranque reintente.
    if let Err(e) = storage::migrate_legacy_data_dir() {
        let text = HSTRING::from(format!(
            "No se pudieron mover tus datos de la versión anterior (Kaze). \
             Cierra Kaze si sigue abierto y vuelve a abrir Ascua. \
             Tus datos no se han modificado.\n\n{e}"
        ));
        unsafe {
            MessageBoxW(None, &text, w!("Ascua"), MB_OK | MB_ICONERROR);
        }
        std::process::exit(1);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_title("Ascua")
            .with_icon(std::sync::Arc::new({
                let (rgba, width, height) = window_icon_rgba(128);
                egui::IconData {
                    rgba,
                    width,
                    height,
                }
            })),
        ..Default::default()
    };
    eframe::run_native(
        "ascua",
        options,
        Box::new(|cc| {
            let icons_loaded = load_fonts(&cc.egui_ctx);
            apply_style(&cc.egui_ctx);
            Ok(Box::new(AscuaApp {
                icons_loaded,
                ..Default::default()
            }))
        }),
    )
}
