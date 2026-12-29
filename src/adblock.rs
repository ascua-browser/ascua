//! Adblock nativo: el engine adblock-rust de Brave + listas EasyList/EasyPrivacy
//! cacheadas en %APPDATA%/ascua/filters. Módulo engine-agnóstico: la capa COM
//! (motor/webview2.rs) le pregunta should_block por cada request de red.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::Resource;

use crate::registro;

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

/// Dominios que se tratan como YouTube (ellos y sus subdominios).
const YOUTUBE_DOMAINS: &[&str] = &["youtube.com", "youtube-nocookie.com", "youtubekids.com"];

fn is_youtube(url: &str) -> bool {
    let Some(host) = host_of(url) else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    YOUTUBE_DOMAINS.iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    })
}

/// Forma canónica de un host en la lista blanca (minúsculas ASCII). Solo copia
/// si hace falta: se consulta en cada request.
pub fn normalize_host(host: &str) -> Cow<'_, str> {
    if host.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(host.to_ascii_lowercase())
    } else {
        Cow::Borrowed(host)
    }
}

pub struct Adblock {
    engine: Mutex<Option<Engine>>,
    whitelist: RwLock<HashSet<String>>,
    ready: AtomicBool,
    /// Si se inyectan scriptlets en YouTube (ajuste `youtube_adblock`).
    youtube: AtomicBool,
    /// Si se pueden descargar las listas (ajuste `update_filter_lists`).
    update: AtomicBool,
    /// Hay una carga de listas en marcha.
    loading: AtomicBool,
}

impl Adblock {
    /// Crea el estado compartido y lanza la carga de listas en un thread:
    /// primero construye con la cache local (si hay), después refresca de red
    /// si las listas faltan o tienen más de 7 días y `update` lo permite. Nunca
    /// bloquea el arranque.
    pub fn new(whitelist: HashSet<String>, update: bool) -> Arc<Self> {
        let this = Arc::new(Self::without_lists(whitelist));
        this.update.store(update, Ordering::Relaxed);
        this.start_loading();
        this
    }

    fn start_loading(self: &Arc<Self>) {
        if !self.loading.swap(true, Ordering::AcqRel) {
            let bg = Arc::clone(self);
            std::thread::spawn(move || {
                bg.load_lists();
                bg.loading.store(false, Ordering::Release);
            });
        }
    }

    /// Permite o impide descargar las listas. Al permitirlo se comprueban ya.
    pub fn set_update_lists(self: &Arc<Self>, on: bool) {
        if !self.update.swap(on, Ordering::Relaxed) && on {
            self.start_loading();
        }
    }

    fn may_download(&self) -> bool {
        self.update.load(Ordering::Relaxed)
    }

    /// Ya se ha intentado cargar y no hay ninguna lista con la que bloquear.
    pub fn without_any_list(&self) -> bool {
        !self.loading.load(Ordering::Acquire) && !self.is_ready()
    }

    /// Sin listas ni hilo de carga, para probar lo que necesita un `Adblock`.
    #[cfg(test)]
    pub(crate) fn sin_listas() -> Arc<Self> {
        Arc::new(Self::without_lists(HashSet::new()))
    }

    /// Estado inicial sin engine: no toca disco ni red.
    fn without_lists(whitelist: HashSet<String>) -> Self {
        let whitelist = whitelist
            .iter()
            .map(|h| normalize_host(h).into_owned())
            .collect();
        Self {
            engine: Mutex::new(None),
            whitelist: RwLock::new(whitelist),
            ready: AtomicBool::new(false),
            youtube: AtomicBool::new(true),
            update: AtomicBool::new(true),
            loading: AtomicBool::new(false),
        }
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

        if needs_fetch && !self.may_download() {
            log_line("load_lists: descarga desactivada");
        } else if needs_fetch {
            let mut fresh = Vec::new();
            for (name, url) in LISTS {
                // El ajuste se puede apagar a mitad de la carga.
                if !self.may_download() {
                    fresh.extend(read_cache(name));
                    continue;
                }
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
            let downloaded = self.may_download().then(|| download(RESOURCES_URL));
            let resources = match downloaded {
                None => read_cache(RESOURCES_FILE),
                Some(Ok(text)) => {
                    log_line(&format!(
                        "download {RESOURCES_FILE}: OK, {} bytes",
                        text.len()
                    ));
                    let _ = std::fs::write(dir.join(RESOURCES_FILE), &text);
                    Some(text)
                }
                Some(Err(e)) => {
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
        let youtube = is_youtube(url);
        if youtube && !self.youtube.load(Ordering::Relaxed) {
            return String::new();
        }
        let mut out = String::new();
        // YouTube: nuestro scriptlet dedicado (adblock-rust no resuelve los de uBO).
        if youtube {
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

    /// Activa o desactiva los scriptlets de YouTube; se nota al navegar o recargar.
    pub fn set_youtube_adblock(&self, on: bool) {
        self.youtube.store(on, Ordering::Relaxed);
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
        let host = normalize_host(host);
        self.whitelist.read().unwrap().contains(host.as_ref())
    }

    pub fn set_whitelisted(&self, host: &str, off: bool) {
        let host = normalize_host(host);
        let mut w = self.whitelist.write().unwrap();
        if off {
            w.insert(host.into_owned());
        } else {
            w.remove(host.as_ref());
        }
    }

    /// Camino caliente: corre por CADA request de red. Whitelist primero,
    /// después el engine. Sin engine todavía (listas cargando) no bloquea nada.
    /// Con `private` no se anota nada en el log.
    pub fn should_block(
        &self,
        url: &str,
        source_url: &str,
        request_type: &str,
        private: bool,
    ) -> bool {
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
        if verdict && !private {
            log_line(&format!(
                "BLOCK [{request_type}] {}",
                registro::direccion(url, private)
            ));
        }
        verdict
    }
}

fn log_line(msg: &str) {
    registro::log_to("adblock.log", msg);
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
///
/// Exige esquema: el `://` solo cuenta si no va detrás de una ruta, consulta o
/// fragmento, así que `example.com/?u=https://otro.com` no tiene host. Se
/// descarta el userinfo y las IPv6 conservan los corchetes. El host se devuelve
/// con las mayúsculas originales.
pub fn host_of(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.contains(['/', '?', '#']) {
        return None;
    }
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, after)| after);
    let end = if host_port.starts_with('[') {
        host_port.find(']')? + 1
    } else {
        host_port.find(':').unwrap_or(host_port.len())
    };
    let host = &host_port[..end];
    if host.is_empty() {
        return None;
    }
    match host.get(..4) {
        Some(prefix) if prefix.eq_ignore_ascii_case("www.") => Some(&host[4..]),
        _ => Some(host),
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
    fn host_de_url_ignora_el_userinfo() {
        for url in [
            "https://usuario:clave@example.com/x",
            "https://usuario@example.com:8080",
            "https://a@b@example.com?q",
        ] {
            assert_eq!(host_of(url), Some("example.com"), "{url}");
        }
        // Una @ fuera de la autoridad no es userinfo.
        for url in [
            "https://example.com/@otro.com",
            "https://example.com?m=a@otro.com",
            "https://example.com#@otro.com",
        ] {
            assert_eq!(host_of(url), Some("example.com"), "{url}");
        }
        assert_eq!(host_of("https://usuario@/x"), None);
    }

    #[test]
    fn host_de_url_ipv6_conserva_los_corchetes() {
        assert_eq!(host_of("http://[::1]:8080/x"), Some("[::1]"));
        assert_eq!(host_of("http://[2001:db8::1]"), Some("[2001:db8::1]"));
        assert_eq!(host_of("http://u:c@[::1]/"), Some("[::1]"));
        assert_eq!(host_of("http://[::1/x"), None);
    }

    #[test]
    fn host_de_url_quita_www_sin_distinguir_mayusculas() {
        assert_eq!(host_of("https://WWW.Example.com"), Some("Example.com"));
        assert_eq!(host_of("https://Www.example.com/a"), Some("example.com"));
    }

    #[test]
    fn host_de_url_no_busca_el_esquema_en_ruta_consulta_o_fragmento() {
        for url in [
            "example.com/?u=https://youtube.com",
            "example.com?u=https://youtube.com",
            "example.com#https://youtube.com",
            "/ir/https://youtube.com",
        ] {
            assert_eq!(host_of(url), None, "{url}");
        }
    }

    #[test]
    fn normaliza_el_host_a_minusculas_ascii() {
        assert_eq!(normalize_host("Example.COM"), "example.com");
        assert_eq!(normalize_host("[::A]"), "[::a]");
        assert_eq!(normalize_host("España.es"), "españa.es");
        assert!(matches!(normalize_host("example.com"), Cow::Borrowed(_)));
    }

    #[test]
    fn la_lista_blanca_no_distingue_mayusculas() {
        let ab = Adblock::without_lists(HashSet::from(["Example.COM".to_owned()]));
        assert!(ab.is_whitelisted("example.com"));
        assert!(ab.is_whitelisted("EXAMPLE.com"));
        ab.set_whitelisted("Otro.Com", true);
        assert!(ab.is_whitelisted("otro.com"));
        ab.set_whitelisted("OTRO.COM", false);
        assert!(!ab.is_whitelisted("otro.com"));
        ab.set_whitelisted("example.com", false);
        assert!(!ab.is_whitelisted("Example.COM"));
    }

    #[test]
    fn sin_scriptlet_de_youtube_si_esta_desactivado() {
        let ab = Adblock::without_lists(HashSet::new());
        let url = "https://www.youtube.com/watch?v=x";
        assert!(ab.scriptlets_for(url).contains(YOUTUBE_SCRIPTLET));
        ab.set_youtube_adblock(false);
        assert_eq!(ab.scriptlets_for(url), "");
        ab.set_youtube_adblock(true);
        assert!(!ab.scriptlets_for(url).is_empty());
    }

    #[test]
    fn reconoce_dominios_de_youtube() {
        for url in [
            "https://youtube.com",
            "https://www.youtube.com/watch?v=x",
            "https://m.youtube.com/",
            "https://www.youtube-nocookie.com/embed/x",
            "https://www.youtubekids.com/",
            "https://WWW.YouTube.COM/",
            "https://M.YOUTUBE-NOCOOKIE.COM/",
            "https://usuario@youtube.com:443/",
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
    fn youtube_exige_dominio_exacto_o_subdominio() {
        for url in [
            "https://notyoutube.com/",
            "https://fakeyoutube-nocookie.com/",
            "https://miyoutubekids.com/",
            "https://youtube.com:clave@example.com/",
        ] {
            assert!(!is_youtube(url), "{url}");
        }
    }
}
