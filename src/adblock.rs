//! Adblock nativo: el engine adblock-rust de Brave + listas EasyList/EasyPrivacy
//! cacheadas en %APPDATA%/ascua/filters. Módulo engine-agnóstico: la capa COM
//! (engine.rs) le pregunta should_block por cada request de red.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::Resource;

const LISTS: &[(&str, &str)] = &[
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    (
        "easyprivacy.txt",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
    // Lista de uBlock Origin: scriptlets y reglas que EasyList no cubre
    // (YouTube y anti-adblock dependen de esta).
    (
        "ublock-filters.txt",
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt",
    ),
];
// Scriptlets oficiales de Brave (mismo formato Resource de adblock-rust).
const RESOURCES_FILE: &str = "resources.json";
const RESOURCES_URL: &str =
    "https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json";
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);

/// Scriptlet propio de Ascua para YouTube. adblock-rust 0.13 no puede resolver
/// los scriptlets modernos de uBO (json-prune-fetch-response, etc.) que las
/// reglas de YouTube necesitan — su ensamblador solo lee el formato viejo.
/// En vez de eso inyectamos este script dedicado. Ver youtube_adblock.js.
const YOUTUBE_SCRIPTLET: &str = include_str!("youtube_adblock.js");

fn is_youtube(url: &str) -> bool {
    match host_of(url) {
        Some(h) => {
            h.ends_with("youtube.com")
                || h.ends_with("youtube-nocookie.com")
                || h.ends_with("youtubekids.com")
        }
        None => false,
    }
}

pub struct Adblock {
    engine: Mutex<Option<Engine>>,
    whitelist: RwLock<HashSet<String>>,
    ready: AtomicBool,
}

impl Adblock {
    /// Crea el estado compartido y lanza la carga de listas en un thread:
    /// primero construye con la cache local (si hay), después refresca de red
    /// si las listas faltan o tienen más de 7 días. Nunca bloquea el arranque.
    pub fn new(whitelist: HashSet<String>) -> Arc<Self> {
        let this = Arc::new(Self {
            engine: Mutex::new(None),
            whitelist: RwLock::new(whitelist),
            ready: AtomicBool::new(false),
        });
        let bg = Arc::clone(&this);
        std::thread::spawn(move || bg.load_lists());
        this
    }

    fn filters_dir() -> PathBuf {
        let dir = PathBuf::from(format!("{}\\filters", crate::storage::data_dir()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn load_lists(&self) {
        let dir = Self::filters_dir();
        log_line("load_lists: inicio");

        let is_stale = |name: &str| -> bool {
            match std::fs::metadata(dir.join(name)).and_then(|m| m.modified()) {
                Ok(mtime) => {
                    SystemTime::now().duration_since(mtime).unwrap_or_default() > REFRESH_AFTER
                }
                Err(_) => true,
            }
        };
        let read_cache =
            |name: &str| -> Option<String> { std::fs::read_to_string(dir.join(name)).ok() };

        let mut cached = Vec::new();
        let mut needs_fetch = is_stale(RESOURCES_FILE);
        for (name, _) in LISTS {
            if is_stale(name) {
                needs_fetch = true;
            }
            match read_cache(name) {
                Some(text) => {
                    log_line(&format!("cache {name}: {} bytes", text.len()));
                    cached.push(text);
                }
                None => log_line(&format!("cache {name}: no existe")),
            }
        }
        if !cached.is_empty() {
            self.build_engine(cached, read_cache(RESOURCES_FILE));
        }

        if needs_fetch {
            let mut fresh = Vec::new();
            for (name, url) in LISTS {
                match download(url) {
                    Ok(text) => {
                        log_line(&format!("download {name}: OK, {} bytes", text.len()));
                        let _ = std::fs::write(dir.join(name), &text);
                        fresh.push(text);
                    }
                    // Sin red: seguir con la copia local si existe.
                    Err(e) => {
                        log_line(&format!("download {name}: ERROR: {e}"));
                        if let Some(text) = read_cache(name) {
                            fresh.push(text);
                        }
                    }
                }
            }
            let resources = match download(RESOURCES_URL) {
                Ok(text) => {
                    log_line(&format!(
                        "download {RESOURCES_FILE}: OK, {} bytes",
                        text.len()
                    ));
                    let _ = std::fs::write(dir.join(RESOURCES_FILE), &text);
                    Some(text)
                }
                Err(e) => {
                    log_line(&format!("download {RESOURCES_FILE}: ERROR: {e}"));
                    read_cache(RESOURCES_FILE)
                }
            };
            if !fresh.is_empty() {
                self.build_engine(fresh, resources);
            }
        }
        log_line("load_lists: fin");
    }

    fn build_engine(&self, texts: Vec<String>, resources_json: Option<String>) {
        let mut set = FilterSet::new(false);
        for text in texts {
            set.add_filter_list(text, ParseOptions::default());
        }
        let mut engine = Engine::new_with_filter_set(set);
        if let Some(json) = resources_json {
            match serde_json::from_str::<Vec<Resource>>(&json) {
                Ok(resources) => {
                    log_line(&format!(
                        "resources: {} scriptlets cargados",
                        resources.len()
                    ));
                    engine.use_resources(resources);
                }
                Err(e) => log_line(&format!("resources: error de parseo: {e}")),
            }
        }
        *self.engine.lock().unwrap() = Some(engine);
        self.ready.store(true, Ordering::Release);
        log_line("engine construido y listo");
    }

    /// CSS de filtros cosméticos (reglas ## de las listas) para una URL.
    /// Vacío si el sitio está en whitelist o el engine no está listo.
    pub fn cosmetic_css_for(&self, url: &str) -> String {
        if self.host_whitelisted(url) {
            return String::new();
        }
        let guard = self.engine.lock().unwrap();
        let Some(engine) = guard.as_ref() else {
            return String::new();
        };
        let resources = engine.url_cosmetic_resources(url);
        if resources.hide_selectors.is_empty() {
            return String::new();
        }
        let mut css = resources
            .hide_selectors
            .into_iter()
            .collect::<Vec<_>>()
            .join(",");
        css.push_str("{display:none !important;}");
        css
    }

    /// Scriptlets (JS a inyectar a document-start) para una URL — lo que mata
    /// los ads de YouTube y los detectores de adblock.
    pub fn scriptlets_for(&self, url: &str) -> String {
        if self.host_whitelisted(url) {
            return String::new();
        }
        let mut out = String::new();
        // YouTube: nuestro scriptlet dedicado (adblock-rust no resuelve los de uBO).
        if is_youtube(url) {
            out.push_str(YOUTUBE_SCRIPTLET);
            out.push('\n');
        }
        // Resto de sitios: los scriptlets que adblock-rust sí resuelva.
        let guard = self.engine.lock().unwrap();
        if let Some(engine) = guard.as_ref() {
            let injected = engine.url_cosmetic_resources(url).injected_script;
            if !injected.is_empty() {
                out.push_str(&injected);
            }
        }
        out
    }

    fn host_whitelisted(&self, url: &str) -> bool {
        host_of(url)
            .map(|h| self.is_whitelisted(h))
            .unwrap_or(false)
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn is_whitelisted(&self, host: &str) -> bool {
        self.whitelist.read().unwrap().contains(host)
    }

    pub fn set_whitelisted(&self, host: &str, off: bool) {
        let mut w = self.whitelist.write().unwrap();
        if off {
            w.insert(host.to_owned());
        } else {
            w.remove(host);
        }
    }

    /// Camino caliente: corre por CADA request de red. Whitelist primero,
    /// después el engine. Sin engine todavía (listas cargando) no bloquea nada.
    pub fn should_block(&self, url: &str, source_url: &str, request_type: &str) -> bool {
        if let Some(host) = host_of(source_url)
            && self.is_whitelisted(host)
        {
            return false;
        }
        let guard = self.engine.lock().unwrap();
        let Some(engine) = guard.as_ref() else {
            return false;
        };
        let verdict = match Request::new(url, source_url, request_type, "GET") {
            Ok(req) => engine.check_network_request(&req).should_block(),
            Err(_) => false,
        };
        if verdict {
            log_line(&format!(
                "BLOCK [{request_type}] {}",
                &url[..url.len().min(120)]
            ));
        }
        verdict
    }
}

fn log_line(msg: &str) {
    log_to("adblock.log", msg);
}

/// Añade una línea con timestamp a %APPDATA%/ascua/logs/<file>.
pub fn log_to(file: &str, msg: &str) {
    use std::io::Write;
    let dir = format!("{}\\logs", crate::storage::data_dir());
    let _ = std::fs::create_dir_all(&dir);
    let ts = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{dir}\\{file}"))
    {
        let _ = f.write_all(format!("[{ts}] {msg}\n").as_bytes());
    }
}

fn download(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    use ureq::tls::{RootCerts, TlsConfig};
    // Verificador de plataforma: usa el almacén de certificados de Windows,
    // necesario en redes corporativas con inspección TLS (CA propia).
    let agent = ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent();
    let mut resp = agent.get(url).call()?;
    Ok(resp.body_mut().read_to_string()?)
}

/// Host de una URL, sin `www.`. Parse manual suficiente para whitelist/UI.
pub fn host_of(url: &str) -> Option<&str> {
    let rest = url.split("://").nth(1)?;
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    if host.is_empty() {
        None
    } else {
        Some(host.strip_prefix("www.").unwrap_or(host))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_de_url_quita_esquema_y_www() {
        assert_eq!(host_of("https://www.example.com/a"), Some("example.com"));
        assert_eq!(host_of("http://sub.example.com"), Some("sub.example.com"));
        assert_eq!(host_of("ascua://newtab"), Some("newtab"));
    }

    #[test]
    fn host_de_url_corta_en_puerto_ruta_consulta_y_fragmento() {
        for url in [
            "https://example.com:8080/x",
            "https://example.com/x:1",
            "https://example.com?q=1",
            "https://example.com#seccion",
            "https://example.com/?u=https://otro.com",
        ] {
            assert_eq!(host_of(url), Some("example.com"), "{url}");
        }
    }

    #[test]
    fn host_de_url_sin_esquema_o_sin_host() {
        for url in [
            "",
            "example.com",
            "www.example.com/a",
            "about:blank",
            "https://",
            "https:///ruta",
            "file:///C:/x.html",
        ] {
            assert_eq!(host_of(url), None, "{url}");
        }
    }

    #[test]
    fn host_de_url_rara() {
        // Comportamiento actual; ver informe
        assert_eq!(
            host_of("https://usuario:clave@example.com/"),
            Some("usuario")
        );
        assert_eq!(host_of("http://[::1]:8080/"), Some("["));
        assert_eq!(host_of("https://WWW.Example.com"), Some("WWW.Example.com"));
        assert_eq!(
            host_of("example.com/?u=https://youtube.com"),
            Some("youtube.com")
        );
    }

    #[test]
    fn reconoce_dominios_de_youtube() {
        for url in [
            "https://youtube.com",
            "https://www.youtube.com/watch?v=x",
            "https://m.youtube.com/",
            "https://www.youtube-nocookie.com/embed/x",
            "https://www.youtubekids.com/",
        ] {
            assert!(is_youtube(url), "{url}");
        }
    }

    #[test]
    fn descarta_lo_que_no_es_youtube() {
        for url in [
            "https://example.com/youtube.com",
            "https://youtube.com.example.com/",
            "https://youtu.be/x",
            "youtube.com",
        ] {
            assert!(!is_youtube(url), "{url}");
        }
    }

    #[test]
    fn youtube_por_sufijo_acepta_dominios_ajenos() {
        // Comportamiento actual; ver informe
        assert!(is_youtube("https://notyoutube.com/"));
        assert!(is_youtube("https://youtube.com:clave@example.com/"));
    }
}
