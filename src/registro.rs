//! Logs de diagnóstico en `<datos>\logs`. No guardan direcciones completas (como
//! mucho el host) salvo con `ASCUA_DEBUG_LOG_URLS=1`, y rotan por tamaño. Lo
//! originado en una pestaña privada no debe llegar aquí: quien llama lo omite o
//! lo pasa por [`direccion`].

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

use crate::adblock::host_of;
use crate::storage::{self, Storage};

/// Con valor `1` los logs guardan las direcciones completas (solo para depurar).
const ENV_DEBUG_LOG_URLS: &str = "ASCUA_DEBUG_LOG_URLS";
/// Tamaño máximo de cada log; al superarlo pasa a `<nombre>.1`.
const MAX_LOG: u64 = 1024 * 1024;
/// Longitud máxima de una línea, en bytes.
const MAX_LINEA: usize = 4096;
/// Ajuste que marca que ya se vaciaron los logs de versiones anteriores.
const MARCA_PURGA: &str = "logs_purgados";

fn con_direcciones() -> bool {
    static VALOR: OnceLock<bool> = OnceLock::new();
    *VALOR.get_or_init(|| std::env::var(ENV_DEBUG_LOG_URLS).is_ok_and(|v| v == "1"))
}

fn carpeta() -> PathBuf {
    PathBuf::from(format!("{}\\logs", storage::data_dir()))
}

/// Añade una línea con timestamp a `<datos>\logs\<file>`.
pub fn log_to(file: &str, msg: &str) {
    static CERROJO: Mutex<()> = Mutex::new(());
    let ts = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let msg = if con_direcciones() {
        msg.to_owned()
    } else {
        sin_direcciones(msg)
    };
    let linea = format!("[{ts}] {}\n", recortar(&msg, MAX_LINEA));
    let dir = carpeta();
    let _ = std::fs::create_dir_all(&dir);
    // La UI y la carga de listas escriben desde hilos distintos.
    let _guarda = CERROJO.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = escribir(&dir.join(file), &linea, MAX_LOG);
}

/// Cómo se nombra una dirección en un log.
pub fn direccion(url: &str, privada: bool) -> String {
    nombrar(url, privada, con_direcciones())
}

fn nombrar(url: &str, privada: bool, completa: bool) -> String {
    if privada {
        "(privada)".to_owned()
    } else if completa {
        url.to_owned()
    } else {
        host_of(url).unwrap_or("(sin host)").to_owned()
    }
}

/// Sustituye cada `esquema://…` del texto por su host. Red de seguridad para lo
/// que llega dentro de un mensaje ajeno, como el texto de un error.
fn sin_direcciones(msg: &str) -> String {
    msg.split_inclusive(char::is_whitespace)
        .map(|trozo| {
            let texto = trozo.trim_end();
            let Some(separador) = texto.find("://") else {
                return trozo.to_owned();
            };
            let inicio = texto[..separador]
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || "+.-".contains(c)))
                .map_or(0, |i| {
                    i + texto[i..].chars().next().map_or(1, char::len_utf8)
                });
            format!(
                "{}{}{}",
                &texto[..inicio],
                host_of(&texto[inicio..]).unwrap_or("(sin host)"),
                &trozo[texto.len()..]
            )
        })
        .collect()
}

/// Corta a `maximo` bytes sin partir un carácter.
fn recortar(texto: &str, maximo: usize) -> &str {
    let mut fin = texto.len().min(maximo);
    while !texto.is_char_boundary(fin) {
        fin -= 1;
    }
    &texto[..fin]
}

/// Si hay que rotar antes de añadir `nuevos` bytes. Un log vacío no se rota,
/// aunque la línea no quepa.
fn debe_rotar(actual: u64, nuevos: u64, maximo: u64) -> bool {
    actual > 0 && actual.saturating_add(nuevos) > maximo
}

/// Nombre del único archivo anterior que se conserva.
fn ruta_anterior(ruta: &Path) -> PathBuf {
    let mut anterior = ruta.as_os_str().to_owned();
    anterior.push(".1");
    PathBuf::from(anterior)
}

fn escribir(ruta: &Path, linea: &str, maximo: u64) -> io::Result<()> {
    let actual = std::fs::metadata(ruta).map(|m| m.len()).unwrap_or(0);
    if debe_rotar(actual, linea.len() as u64, maximo) {
        // Sustituye al `.1` que hubiera.
        std::fs::rename(ruta, ruta_anterior(ruta))?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ruta)?
        .write_all(linea.as_bytes())
}

/// Deja a cero todos los archivos de `dir`; que no exista no es un fallo.
fn vaciar(dir: &Path) -> io::Result<()> {
    let entradas = match std::fs::read_dir(dir) {
        Ok(entradas) => entradas,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entrada in entradas {
        let entrada = entrada?;
        if entrada.file_type()?.is_file() {
            std::fs::File::create(entrada.path())?;
        }
    }
    Ok(())
}

/// Vacía una sola vez los logs que dejaron las versiones anteriores, que podían
/// contener direcciones de sesiones privadas.
pub fn purgar_logs_antiguos(storage: &Storage) {
    purgar_en(storage, &carpeta());
}

fn purgar_en(storage: &Storage, dir: &Path) {
    // Sin marca si algo falla: se reintenta en el siguiente arranque.
    if storage.get_setting(MARCA_PURGA).is_none() && vaciar(dir).is_ok() {
        let _ = storage.set_setting(MARCA_PURGA, "true");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Carpeta temporal vacía, propia de cada test.
    fn temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ascua-log-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn se_rota_solo_al_superar_el_maximo() {
        assert!(!debe_rotar(0, 10, 5), "un log vacío no se rota");
        assert!(!debe_rotar(4, 6, 10));
        assert!(debe_rotar(5, 6, 10));
        assert!(debe_rotar(u64::MAX, 1, 10));
    }

    #[test]
    fn la_rotacion_conserva_un_unico_archivo_anterior() {
        let dir = temporal("rotacion");
        let log = dir.join("a.log");
        for linea in ["uno\n", "dos\n", "tres\n", "cuatro\n"] {
            escribir(&log, linea, 8).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "cuatro\n");
        assert_eq!(
            std::fs::read_to_string(ruta_anterior(&log)).unwrap(),
            "tres\n"
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn una_direccion_se_queda_en_el_host() {
        let url = "https://www.a.es/ruta?q=secreto";
        assert_eq!(nombrar(url, false, false), "a.es");
        assert_eq!(nombrar(url, false, true), url);
        assert_eq!(
            nombrar("data:text/html,secreto", false, false),
            "(sin host)"
        );
        // Lo privado no se nombra ni depurando.
        for completa in [false, true] {
            assert_eq!(nombrar(url, true, completa), "(privada)");
        }
    }

    #[test]
    fn las_direcciones_dentro_de_un_texto_se_recortan() {
        for (entrada, salida) in [
            ("arranque", "arranque"),
            ("buscador: https://a.es/?q=%s", "buscador: a.es"),
            ("uri=https://u:c@a.es:8/x#y fin", "uri=a.es fin"),
            ("error \"http://b.org/c?d=1\": 404", "error \"b.org 404"),
            ("en (blob:https://a.es/1)\n", "en (blob:a.es\n"),
            ("«https://a.es/x", "«a.es"),
            ("file:///C:/Users/x/y.html", "(sin host)"),
        ] {
            assert_eq!(sin_direcciones(entrada), salida, "{entrada}");
        }
    }

    #[test]
    fn una_linea_larga_se_corta_sin_partir_caracteres() {
        assert_eq!(recortar("abc", 10), "abc");
        assert_eq!(recortar("añb", 2), "a");
    }

    #[test]
    fn los_logs_antiguos_se_vacian_una_sola_vez() {
        let dir = temporal("purga");
        let log = dir.join("adblock.log");
        std::fs::write(&log, "https://a.es/privada").unwrap();
        let storage = Storage::in_memory().unwrap();
        purgar_en(&storage, &dir);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "");
        std::fs::write(&log, "nuevo").unwrap();
        purgar_en(&storage, &dir);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "nuevo");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sin_carpeta_de_logs_la_purga_no_falla() {
        let dir = temporal("sin-carpeta").join("no-existe");
        let storage = Storage::in_memory().unwrap();
        purgar_en(&storage, &dir);
        assert!(storage.get_setting(MARCA_PURGA).is_some());
    }
}
