//! Lo que se le pide abrir a Ascua desde fuera: el argumento de la línea de
//! órdenes y su forma de mensaje cuando un segundo Ascua se lo pasa al primero
//! (unica.rs). Lo que llega por ese canal es de otro proceso: no se fía nada.

use std::ffi::OsString;
use std::path::{Component, Path, Prefix};

use crate::shell;

/// Primera palabra de cada mensaje; cambia si cambia el formato.
const CABECERA: &str = "ASCUA1";
/// Tamaño máximo de un mensaje, en bytes. Una línea de órdenes de Windows no
/// pasa de 32 767 caracteres.
pub(crate) const MAX_MENSAJE: usize = 32 * 1024;
/// Archivos que la página sabe enseñar. Lo demás no se abre: navegar a él solo
/// serviría para «descargarlo».
const EXTENSIONES: [&str; 14] = [
    "htm", "html", "xhtml", "mht", "mhtml", "pdf", "svg", "txt", "png", "jpg", "jpeg", "gif",
    "webp", "bmp",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Peticion {
    /// Una pestaña nueva, sin más.
    Nueva,
    /// Esta dirección (`http`, `https` o `file` local) en una pestaña nueva.
    Abrir(String),
}

impl Peticion {
    /// Interpreta los argumentos (sin el nombre del programa): vale el primero
    /// que no sea una opción. El `bool` avisa de que había uno que no se abre.
    pub(crate) fn de_argumentos(argumentos: impl IntoIterator<Item = OsString>) -> (Self, bool) {
        let primero = argumentos
            .into_iter()
            .find(|a| !a.to_string_lossy().starts_with('-'));
        let Some(argumento) = primero else {
            return (Self::Nueva, false);
        };
        match argumento.to_str().and_then(direccion_de) {
            Some(url) => (Self::Abrir(url), false),
            None => (Self::Nueva, true),
        }
    }

    pub(crate) fn codificar(&self) -> String {
        match self {
            Self::Nueva => format!("{CABECERA} nueva\n"),
            Self::Abrir(url) => format!("{CABECERA} abrir {url}\n"),
        }
    }

    /// `None` si el mensaje no es exactamente uno de los que escribe
    /// [`Self::codificar`] o la dirección no se puede abrir.
    pub(crate) fn decodificar(mensaje: &[u8]) -> Option<Self> {
        if mensaje.len() > MAX_MENSAJE {
            return None;
        }
        let texto = std::str::from_utf8(mensaje).ok()?;
        let resto = texto
            .strip_suffix('\n')?
            .strip_prefix(CABECERA)?
            .strip_prefix(' ')?;
        if resto == "nueva" {
            return Some(Self::Nueva);
        }
        let url = resto.strip_prefix("abrir ")?;
        direccion_aceptable(url).then(|| Self::Abrir(url.to_owned()))
    }
}

/// La dirección que corresponde a un argumento: una web, un `file:` ya escrito
/// o la ruta de un archivo que existe.
fn direccion_de(argumento: &str) -> Option<String> {
    if direccion_aceptable(argumento) {
        return Some(argumento.to_owned());
    }
    // Relativa a la carpeta desde la que se lanzó.
    let ruta = std::path::absolute(argumento).ok()?;
    // Antes de tocar el disco: una ruta de red haría una conexión.
    if !en_unidad_local(&ruta) || !ruta.is_file() {
        return None;
    }
    let url = url_de_archivo(ruta.to_str()?);
    direccion_aceptable(&url).then_some(url)
}

fn en_unidad_local(ruta: &Path) -> bool {
    matches!(
        ruta.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
    )
}

/// `C:\a b\c.html` como `file:///C:/a%20b/c.html`.
fn url_de_archivo(ruta: &str) -> String {
    let mut url = String::from("file:///");
    for byte in ruta.bytes() {
        match byte {
            b'\\' => url.push('/'),
            b'/' | b':' | b'-' | b'_' | b'.' | b'~' => url.push(byte as char),
            _ if byte.is_ascii_alphanumeric() => url.push(byte as char),
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

fn direccion_aceptable(url: &str) -> bool {
    url.len() < MAX_MENSAJE - 32 && (shell::es_url_web(url) || es_archivo_local(url))
}

/// `file:///X:/…` con una extensión de [`EXTENSIONES`], sin consulta ni
/// fragmento y sin equipo remoto.
fn es_archivo_local(url: &str) -> bool {
    let Some(ruta) = url.strip_prefix("file:///") else {
        return false;
    };
    let unidad = ruta.as_bytes();
    if unidad.len() < 3
        || !unidad[0].is_ascii_alphabetic()
        || unidad[1] != b':'
        || unidad[2] != b'/'
        || ruta.chars().any(|c| c.is_control() || c == '?' || c == '#')
    {
        return false;
    }
    ruta.rsplit_once('.')
        .is_some_and(|(_, ext)| EXTENSIONES.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn de(argumentos: &[&str]) -> (Peticion, bool) {
        Peticion::de_argumentos(argumentos.iter().map(OsString::from))
    }

    fn abrir(url: &str) -> Peticion {
        Peticion::Abrir(url.to_owned())
    }

    #[test]
    fn de_la_linea_de_ordenes_sale_la_primera_direccion() {
        assert_eq!(de(&[]), (Peticion::Nueva, false));
        assert_eq!(de(&["--opcion"]), (Peticion::Nueva, false));
        assert_eq!(
            de(&["-x", "https://a.es/b?c=1#d", "https://z.es/"]),
            (abrir("https://a.es/b?c=1#d"), false)
        );
        for malo in [
            "javascript:alert(1)",
            "ascua://newtab",
            "a.es",
            "no-existe.html",
            r"\\equipo\recurso\a.html",
            "file://equipo/a.html",
        ] {
            assert_eq!(de(&[malo]), (Peticion::Nueva, true), "{malo}");
        }
    }

    #[test]
    fn un_archivo_que_existe_se_abre_como_file() {
        let dir = std::env::temp_dir().join(format!("ascua-peticion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pagina = dir.join("una página #1.HTML");
        let programa = dir.join("programa.exe");
        std::fs::write(&pagina, "x").unwrap();
        std::fs::write(&programa, "x").unwrap();
        let (peticion, ignorado) = Peticion::de_argumentos([pagina.into_os_string()]);
        let Peticion::Abrir(url) = peticion else {
            panic!("no se abre");
        };
        assert!(!ignorado);
        assert!(url.starts_with("file:///"), "{url}");
        assert!(url.ends_with("/una%20p%C3%A1gina%20%231.HTML"), "{url}");
        assert_eq!(
            Peticion::de_argumentos([programa.into_os_string()]),
            (Peticion::Nueva, true)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn el_mensaje_va_y_vuelve() {
        for peticion in [
            Peticion::Nueva,
            abrir("https://a.es/con espacio?q=ñ"),
            abrir("file:///C:/a%20b/c.pdf"),
        ] {
            let mensaje = peticion.codificar();
            assert_eq!(
                Peticion::decodificar(mensaje.as_bytes()),
                Some(peticion),
                "{mensaje}"
            );
        }
    }

    #[test]
    fn un_mensaje_que_no_es_nuestro_se_rechaza() {
        for malo in [
            "",
            "ASCUA1 nueva",
            "ASCUA2 nueva\n",
            "ASCUA1 borrar\n",
            "ASCUA1 abrir \n",
            "ASCUA1 abrir javascript:alert(1)\n",
            "ASCUA1 abrir data:text/html,x\n",
            "ASCUA1 abrir ascua://newtab\n",
            "ASCUA1 abrir C:\\Windows\\notepad.exe\n",
            "ASCUA1 abrir file:///C:/a.exe\n",
            "ASCUA1 abrir file://equipo/a.html\n",
            "ASCUA1 abrir file:////equipo/a.html\n",
            "ASCUA1 abrir file:///C:/a.exe?.html\n",
            "ASCUA1 abrir https://a.es/\nASCUA1 nueva\n",
        ] {
            assert_eq!(Peticion::decodificar(malo.as_bytes()), None, "{malo:?}");
        }
        assert_eq!(Peticion::decodificar(b"ASCUA1 abrir https://\xff\n"), None);
        let largo = format!("ASCUA1 abrir https://a.es/{}\n", "a".repeat(MAX_MENSAJE));
        assert_eq!(Peticion::decodificar(largo.as_bytes()), None);
    }
}
