//! Adblock nativo: el engine adblock-rust de Brave + listas EasyList/EasyPrivacy
//! cacheadas en %APPDATA%/kaze/filters. Módulo engine-agnóstico: la capa COM
//! (engine.rs) le pregunta should_block por cada request de red.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;

const LISTS: &[(&str, &str)] = &[
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt"),
];
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);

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
        let dir = PathBuf::from(format!(
            "{}\\kaze\\filters",
            std::env::var("APPDATA").unwrap_or_default()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn load_lists(&self) {
        let dir = Self::filters_dir();
        log_line("load_lists: inicio");

        let mut cached = Vec::new();
        let mut needs_fetch = false;
        for (name, _) in LISTS {
            let path = dir.join(name);
            match std::fs::metadata(&path).and_then(|m| m.modified()) {
                Ok(mtime) => {
                    let age = SystemTime::now().duration_since(mtime).unwrap_or_default();
                    if age > REFRESH_AFTER {
                        needs_fetch = true;
                    }
                    match std::fs::read_to_string(&path) {
                        Ok(text) => {
                            log_line(&format!("cache {name}: {} bytes", text.len()));
                            cached.push(text);
                        }
                        Err(_) => needs_fetch = true,
                    }
                }
                Err(_) => {
                    log_line(&format!("cache {name}: no existe"));
                    needs_fetch = true;
                }
            }
        }
        if !cached.is_empty() {
            self.build_engine(cached);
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
                        if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
                            fresh.push(text);
                        }
                    }
                }
            }
            if !fresh.is_empty() {
                self.build_engine(fresh);
            }
        }
        log_line("load_lists: fin");
    }

    fn build_engine(&self, texts: Vec<String>) {
        let mut set = FilterSet::new(false);
        for text in texts {
            set.add_filter_list(text, ParseOptions::default());
        }
        let engine = Engine::new_with_filter_set(set);
        *self.engine.lock().unwrap() = Some(engine);
        self.ready.store(true, Ordering::Release);
        log_line("engine construido y listo");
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
        if let Some(host) = host_of(source_url) {
            if self.is_whitelisted(host) {
                return false;
            }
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
    use std::io::Write;
    let dir = format!("{}\\kaze\\logs", std::env::var("APPDATA").unwrap_or_default());
    let _ = std::fs::create_dir_all(&dir);
    let ts = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{dir}\\adblock.log"))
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
