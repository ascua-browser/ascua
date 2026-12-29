//! Integración con Windows fuera del motor web: carpeta Descargas, abrir
//! archivos y direcciones con su programa, Explorador y navegador predeterminado.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, AssocQueryStringW, FOLDERID_Downloads,
    KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// Primer idioma de la interfaz de Windows (`es-ES`, `en-US`…); vacío si no se
/// puede saber.
pub(crate) fn idioma_windows() -> String {
    let mut buffer = [0u16; 512];
    let mut largo = buffer.len() as u32;
    let mut cuantos = 0u32;
    let resultado = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut cuantos,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut largo,
        )
    };
    if resultado.is_err() {
        return String::new();
    }
    // Lista separada por nulos: vale el primero.
    let primero = buffer.split(|&c| c == 0).next().unwrap_or_default();
    String::from_utf16_lossy(primero)
}

/// Carpeta Descargas del usuario (respeta si la ha movido de sitio).
pub(crate) fn carpeta_descargas_usuario() -> PathBuf {
    let conocida = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) }.ok();
    match conocida {
        Some(ruta) => {
            // SAFETY: cadena terminada en nulo que reservó Windows; se copia y
            // se libera una sola vez.
            let texto = unsafe {
                let texto = String::from_utf16_lossy(ruta.as_wide());
                CoTaskMemFree(Some(ruta.0.cast_const().cast()));
                texto
            };
            PathBuf::from(texto)
        }
        None => PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads"),
    }
}

/// `ShellExecuteW` devuelve un valor mayor que 32 cuando ha podido lanzarlo.
fn ejecutar(verbo: PCWSTR, objetivo: &str, carpeta: Option<&Path>) -> bool {
    let objetivo = HSTRING::from(objetivo);
    let carpeta = carpeta.map(|c| HSTRING::from(c.as_os_str()));
    let carpeta = carpeta
        .as_ref()
        .map_or(PCWSTR::null(), |c| PCWSTR(c.as_ptr()));
    let resultado = unsafe {
        ShellExecuteW(
            None,
            verbo,
            &objetivo,
            PCWSTR::null(),
            carpeta,
            SW_SHOWNORMAL,
        )
    };
    resultado.0 as usize > 32
}

/// Abre un archivo con su programa (verbo por defecto).
pub(crate) fn abrir_archivo(ruta: &str) -> bool {
    ejecutar(PCWSTR::null(), ruta, Path::new(ruta).parent())
}

/// Abre el Explorador con el archivo seleccionado.
pub(crate) fn mostrar_en_carpeta(ruta: &str) -> bool {
    let explorador =
        PathBuf::from(std::env::var("SystemRoot").unwrap_or_default()).join("explorer.exe");
    // Explorer no entiende el entrecomillado normal de argumentos: va en crudo.
    // Una ruta de Windows no puede contener comillas.
    std::process::Command::new(explorador)
        .raw_arg(format!("/select,\"{ruta}\""))
        .spawn()
        .is_ok()
}

/// Solo las direcciones web salen hacia otro programa.
pub(crate) fn es_url_web(url: &str) -> bool {
    let empieza = |p: &str| {
        url.get(..p.len())
            .is_some_and(|i| i.eq_ignore_ascii_case(p))
    };
    (empieza("http://") || empieza("https://")) && !url.chars().any(char::is_control)
}

/// Abre una dirección en el navegador predeterminado del sistema.
pub(crate) fn abrir_en_navegador(url: &str) -> bool {
    es_url_web(url) && ejecutar(w!("open"), url, None)
}

/// Si el navegador predeterminado para `https` es este mismo ejecutable.
pub(crate) fn es_ascua_el_predeterminado() -> bool {
    let mut buffer = [0u16; 1024];
    let mut largo = buffer.len() as u32;
    let resultado = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            w!("https"),
            w!("open"),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut largo,
        )
    };
    if resultado.is_err() {
        return false;
    }
    // `largo` incluye el nulo final.
    let asociado = String::from_utf16_lossy(&buffer[..(largo as usize).saturating_sub(1)]);
    std::env::current_exe()
        .is_ok_and(|propio| propio.to_string_lossy().to_lowercase() == asociado.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_http_y_https_van_al_navegador_externo() {
        for url in ["http://a.es", "https://a.es/x?y=1", "HTTPS://A.ES"] {
            assert!(es_url_web(url), "{url}");
        }
        for url in [
            "",
            "a.es",
            "ascua://newtab",
            "file:///C:/a.exe",
            "javascript:alert(1)",
            "httpx://a.es",
            "http:a.es",
            "C:\\Windows\\notepad.exe",
            "https://a.es/\n",
        ] {
            assert!(!es_url_web(url), "{url}");
        }
    }
}
