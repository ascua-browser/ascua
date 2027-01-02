#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Ascua — Fase 1: multi-tab + sesión + historial (panel Ctrl+H y autocompletado),
//! atajos capturados también dentro del WebView, iconos Fluent del sistema.

mod adblock;
mod app;
mod asistente;
mod diagnostico;
mod downloads;
mod entorno;
mod esquina;
mod fuzzy;
mod i18n;
mod instancias;
mod memoria;
mod motor;
mod peticion;
mod registro;
mod settings;
mod shell;
mod storage;
mod tabs;
mod ui;
mod unica;
mod update;
mod util;
mod ventana;

use eframe::egui;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, w};

use app::{AscuaApp, hwnd_from};
use ui::theme::{apply_style, load_fonts};
use velopack::VelopackApp;

fn main() -> eframe::Result {
    // Antes que nada, mientras seguro que no hay más hilos: que el entorno no
    // cambie cómo arranca WebView2 (ni lo herede el actualizador).
    // SAFETY: principio de `main`, todavía no se ha creado ningún hilo.
    let saneado = unsafe { entorno::sanear() };
    // Lo primero después: atiende las llamadas del instalador (puede terminar el
    // proceso) y aplica una actualización ya descargada (lo reinicia), salvo que
    // el ajuste o el entorno tengan las actualizaciones apagadas, o haya otro
    // Ascua abierto (el actualizador lo mataría).
    let aplicar = settings::EnvOverrides::read().auto_update_guardado(&storage::data_dir())
        && !instancias::hay_otra();
    VelopackApp::build()
        .set_auto_apply_on_startup(aplicar)
        .run();
    // Hasta leer los ajustes: ASCUA_LANG y, si no, el idioma de Windows.
    i18n::fijar(
        settings::EnvOverrides::read()
            .idioma(&settings::Settings::default(), &shell::idioma_windows()),
    );
    // Un solo Ascua por perfil (unica.rs). Los arranques del instalador
    // (`--veloapp-*`) ya han terminado arriba; si alguno siguiera, no entrega.
    let argumentos: Vec<_> = std::env::args_os().skip(1).collect();
    let del_instalador = argumentos
        .first()
        .is_some_and(|a| a.to_string_lossy().starts_with("--veloapp"));
    let (peticion, argumento_ignorado) = peticion::Peticion::de_argumentos(argumentos);
    let mut cerrojo = None;
    let mut primera = None;
    if !del_instalador {
        let nombres = unica::Nombres::del_perfil(&storage::data_dir());
        match unica::arrancar(&nombres, &peticion, unica::PLAZO, diagnostico::log) {
            unica::Arranque::Primera(c, p) => (cerrojo, primera) = (Some(c), Some(p)),
            unica::Arranque::Entregada => return Ok(()),
            unica::Arranque::SinRespuesta => {
                // Sin carpeta no se crea: lo impediría la migración del primero.
                if std::path::Path::new(&storage::data_dir()).is_dir() {
                    diagnostico::log(
                        "ERROR: ya hay un Ascua abierto con este perfil y no responde; no se abre otro",
                    );
                }
                std::process::exit(1);
            }
        }
    }
    // Antes de crear nada en %APPDATA%\ascua: mueve los datos de la versión anterior.
    // Si falla se avisa y se sale sin crear nada, para que el siguiente arranque reintente.
    if let Err(e) = storage::migrate_legacy_data_dir() {
        let text = HSTRING::from(i18n::migracion_fallida(i18n::idioma(), &e.to_string()));
        unsafe {
            MessageBoxW(None, &text, w!("Ascua"), MB_OK | MB_ICONERROR);
        }
        std::process::exit(1);
    }
    // Antes de escribir ningún log.
    if let Ok(storage) = storage::Storage::new() {
        registro::purgar_logs_antiguos(&storage);
    }
    if argumento_ignorado {
        diagnostico::log("argumento de la línea de órdenes que no se puede abrir: se ignora");
    }
    if saneado.argumentos_conservados {
        diagnostico::log(
            "AVISO: ASCUA_DEBUG_WEBVIEW_ARGS=1, se aplican los argumentos adicionales de WebView2 del entorno",
        );
    }
    // ASCUA_NATIVE_TITLEBAR=1: salida de emergencia, con la barra de título de
    // Windows encima de la franja (ver ventana.rs).
    let native_titlebar = std::env::var("ASCUA_NATIVE_TITLEBAR").is_ok_and(|v| v == "1");
    // Depuración: ASCUA_DEBUG_SIZE=<ancho>x<alto>, tamaño inicial en píxeles
    // lógicos.
    let tamano = std::env::var("ASCUA_DEBUG_SIZE")
        .ok()
        .and_then(|v| util::tamano_de_depuracion(&v))
        .unwrap_or([1200.0, 800.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(tamano)
        .with_title("Ascua")
        // Vacío: eframe no pone el suyo ni reescala uno a partir de una sola
        // imagen; se ponen los del ejecutable (ver ventana::poner_icono).
        .with_icon(std::sync::Arc::new(egui::IconData::default()));
    if !native_titlebar {
        // Que siempre quepa la franja: contador, navegación, barra de
        // direcciones y botones de ventana.
        viewport = viewport.with_min_inner_size([480.0, 240.0]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let resultado = eframe::run_native(
        "ascua",
        options,
        Box::new(move |cc| {
            let icons_loaded = load_fonts(&cc.egui_ctx);
            apply_style(&cc.egui_ctx);
            // Aquí, antes del primer cuadro: el cambio de marco no reentra en él.
            let custom_titlebar = !native_titlebar && hwnd_from(cc).is_some_and(ventana::instalar);
            if let Some(hwnd) = hwnd_from(cc) {
                ventana::poner_icono(hwnd);
            }
            if let Some(primera) = &primera {
                primera.conectar(cc.egui_ctx.clone(), hwnd_from(cc));
            }
            Ok(Box::new(AscuaApp {
                icons_loaded,
                custom_titlebar,
                unica: primera,
                al_arrancar: match peticion {
                    peticion::Peticion::Abrir(url) => Some(url),
                    peticion::Peticion::Nueva => None,
                },
                ..Default::default()
            }))
        }),
    );
    // El perfil se suelta al final, con la sesión ya guardada.
    drop(cerrojo);
    resultado
}
