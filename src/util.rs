//! Funciones libres sin estado de interfaz.

use std::time::Duration;

use crate::adblock;
use crate::engine;

/// Lo que se muestra en la barra para una URL de tab (vacío en la nueva pestaña).
pub(crate) fn display_url(url: &str) -> String {
    if url == engine::NEWTAB_URL || url == engine::PRIVATE_NEWTAB_URL {
        String::new()
    } else {
        url.to_owned()
    }
}

/// Decide si el texto de la barra es una URL o una búsqueda y devuelve la URL
/// final (búsqueda en DuckDuckGo). None si no hay nada que navegar.
pub(crate) fn url_from_input(input: &str) -> Option<String> {
    let mut url = input.trim().to_owned();
    if url.is_empty() {
        return None;
    }
    if !url.contains("://") {
        if url.contains('.') && !url.contains(' ') {
            url = format!("https://{url}");
        } else {
            url = format!("https://duckduckgo.com/?q={}", url.replace(' ', "+"));
        }
    }
    Some(url)
}

/// Carga de memoria del sistema en % (0-100), vía GlobalMemoryStatusEx.
pub(crate) fn memory_load() -> u32 {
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
pub(crate) fn quality_factor(load: u32) -> f64 {
    match load {
        0..=69 => 1.0,
        70..=84 => 0.85,
        85..=91 => 0.75,
        _ => 0.65,
    }
}

pub(crate) fn adaptive_threshold(base: Duration, load: u32) -> Duration {
    let base = base.as_secs().max(2);
    let secs = match load {
        0..=59 => base,                // RAM de sobra: no molestar
        60..=74 => (base / 3).max(60), // empieza a apretar
        75..=84 => 45,                 // presión media
        85..=91 => 15,                 // presión alta
        _ => 5,                        // crítico: suspender casi ya
    };
    Duration::from_secs(secs)
}

/// Abre una URL en Brave si está instalado, si no en el navegador por defecto.
pub(crate) fn open_in_fallback(url: &str) {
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
pub(crate) fn short_host(url: &str) -> String {
    adblock::host_of(url)
        .map(|h| h.to_owned())
        .unwrap_or_else(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_from_input_con_esquema_se_respeta() {
        assert_eq!(
            url_from_input("http://example.com/a?b=1").as_deref(),
            Some("http://example.com/a?b=1")
        );
        assert_eq!(
            url_from_input("ascua://newtab").as_deref(),
            Some("ascua://newtab")
        );
        // Solo se recortan los extremos; los espacios internos se quedan.
        assert_eq!(
            url_from_input("  https://a.b/c d  ").as_deref(),
            Some("https://a.b/c d")
        );
    }

    #[test]
    fn url_from_input_dominio_sin_esquema() {
        assert_eq!(
            url_from_input(" example.com ").as_deref(),
            Some("https://example.com")
        );
        // Basta un punto y ningún espacio.
        assert_eq!(url_from_input("1.5").as_deref(), Some("https://1.5"));
    }

    #[test]
    fn url_from_input_busqueda() {
        assert_eq!(
            url_from_input("hola mundo").as_deref(),
            Some("https://duckduckgo.com/?q=hola+mundo")
        );
        assert_eq!(
            url_from_input("hola").as_deref(),
            Some("https://duckduckgo.com/?q=hola")
        );
        // Con punto pero con espacios: búsqueda.
        assert_eq!(
            url_from_input("example.com precios").as_deref(),
            Some("https://duckduckgo.com/?q=example.com+precios")
        );
        // Sin punto: búsqueda, aunque parezca host:puerto.
        assert_eq!(
            url_from_input("localhost:3000").as_deref(),
            Some("https://duckduckgo.com/?q=localhost:3000")
        );
        // La consulta no se codifica: solo se cambian espacios por '+'.
        assert_eq!(
            url_from_input("c++ & c#").as_deref(),
            Some("https://duckduckgo.com/?q=c+++&+c#")
        );
    }

    #[test]
    fn url_from_input_vacio() {
        assert_eq!(url_from_input(""), None);
        assert_eq!(url_from_input("  \t\n "), None);
    }

    #[test]
    fn display_url_oculta_las_paginas_de_nueva_pestana() {
        assert_eq!(display_url(engine::NEWTAB_URL), "");
        assert_eq!(display_url(engine::PRIVATE_NEWTAB_URL), "");
        assert_eq!(display_url("https://example.com/"), "https://example.com/");
        assert_eq!(display_url(""), "");
    }

    #[test]
    fn short_host_quita_esquema_www_puerto_y_ruta() {
        assert_eq!(short_host("https://www.example.com/a?b"), "example.com");
        assert_eq!(short_host("http://sub.host:8080/x"), "sub.host");
        assert_eq!(short_host("ascua://newtab"), "newtab");
        // Sin host reconocible se devuelve la entrada tal cual.
        assert_eq!(short_host("example.com/a"), "example.com/a");
        assert_eq!(short_host("https:///ruta"), "https:///ruta");
        assert_eq!(short_host(""), "");
    }

    #[test]
    fn quality_factor_por_tramos() {
        for (load, factor) in [
            (0, 1.0),
            (69, 1.0),
            (70, 0.85),
            (84, 0.85),
            (85, 0.75),
            (91, 0.75),
            (92, 0.65),
            (100, 0.65),
        ] {
            assert_eq!(quality_factor(load), factor, "load={load}");
        }
    }

    #[test]
    fn adaptive_threshold_por_tramos() {
        let base = Duration::from_secs(300);
        for (load, secs) in [
            (0, 300),
            (59, 300),
            (60, 100),
            (74, 100),
            (75, 45),
            (84, 45),
            (85, 15),
            (91, 15),
            (92, 5),
            (100, 5),
        ] {
            assert_eq!(
                adaptive_threshold(base, load),
                Duration::from_secs(secs),
                "load={load}"
            );
        }
    }

    #[test]
    fn adaptive_threshold_con_base_corta() {
        let secs = |base, load| adaptive_threshold(Duration::from_secs(base), load).as_secs();
        // La base nunca baja de 2 s.
        assert_eq!(secs(0, 0), 2);
        // El tramo 60-74 tiene un suelo de 60 s, aunque la base sea menor.
        assert_eq!(secs(90, 60), 60);
        assert_eq!(secs(2, 60), 60);
        // Los tramos fijos no dependen de la base.
        assert_eq!(secs(2, 75), 45);
    }
}
