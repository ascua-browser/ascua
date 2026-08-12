//! TabManager: vec de tabs, activa, ciclo de vida de controllers.
//! Restauración lazy: una tab restaurada no crea controller hasta activarse.

use std::sync::atomic::AtomicU32;
use std::sync::Arc;

use windows::Win32::Foundation::RECT;

use crate::adblock::Adblock;
use crate::engine::{self, Engine, WebView};

pub struct Tab {
    pub url: String,
    pub title: String,
    pub live: Option<WebView>,
    /// Requests bloqueados por el adblock en esta tab (lo escribe el handler
    /// de red, lo lee la UI para el badge).
    pub blocked: Arc<AtomicU32>,
}

impl Tab {
    pub fn restored(url: &str, title: &str) -> Self {
        Self {
            url: url.to_owned(),
            title: title.to_owned(),
            live: None,
            blocked: Arc::new(AtomicU32::new(0)),
        }
    }

    pub fn label(&self) -> String {
        let t = if self.title.trim().is_empty() {
            &self.url
        } else {
            &self.title
        };
        let mut label: String = t.chars().take(20).collect();
        if t.chars().count() > 20 {
            label.push('…');
        }
        if label.is_empty() {
            label = "Nueva tab".to_owned();
        }
        label
    }
}

#[derive(Default)]
pub struct SyncOutcome {
    pub url_changed: bool,
    pub title_changed: bool,
}

#[derive(Default)]
pub struct TabManager {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

impl TabManager {
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn new_tab(&mut self, engine: &Engine, bounds: RECT, url: &str, adblock: &Arc<Adblock>) {
        self.tabs.push(Tab::restored(url, ""));
        let idx = self.tabs.len() - 1;
        self.activate(idx, engine, bounds, adblock);
    }

    /// Activa la tab `idx`: crea su controller si hace falta (lazy) y ajusta visibilidades.
    pub fn activate(&mut self, idx: usize, engine: &Engine, bounds: RECT, adblock: &Arc<Adblock>) {
        if idx >= self.tabs.len() {
            return;
        }
        self.active = idx;
        if self.tabs[idx].live.is_none() {
            let url = self.tabs[idx].url.clone();
            let counter = Arc::clone(&self.tabs[idx].blocked);
            match engine.create_webview(bounds, &url, Arc::clone(adblock), counter) {
                Ok(wv) => self.tabs[idx].live = Some(wv),
                Err(_) => return,
            }
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            if let Some(wv) = &tab.live {
                unsafe {
                    let _ = wv.controller.SetIsVisible(i == idx);
                    if i == idx {
                        let _ = wv.controller.SetBounds(bounds);
                    }
                }
            }
        }
    }

    /// Cierra la tab `idx`. Garantiza que siempre queda al menos una tab.
    pub fn close(
        &mut self,
        idx: usize,
        engine: &Engine,
        bounds: RECT,
        home: &str,
        adblock: &Arc<Adblock>,
    ) {
        if idx >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(idx);
        if let Some(wv) = tab.live {
            unsafe {
                let _ = wv.controller.Close();
            }
        }
        if self.tabs.is_empty() {
            self.new_tab(engine, bounds, home, adblock);
            return;
        }
        let new_active = if idx <= self.active {
            self.active.saturating_sub(if idx < self.active { 1 } else { 0 })
        } else {
            self.active
        };
        let new_active = new_active.min(self.tabs.len() - 1);
        self.activate(new_active, engine, bounds, adblock);
    }

    pub fn set_bounds_active(&self, bounds: RECT) {
        if let Some(wv) = self.active_tab().and_then(|t| t.live.as_ref()) {
            unsafe {
                let _ = wv.controller.SetBounds(bounds);
            }
        }
    }

    /// Sincroniza url/título de la tab activa desde el engine.
    pub fn sync_active(&mut self) -> SyncOutcome {
        let mut outcome = SyncOutcome::default();
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return outcome;
        };
        let Some(wv) = &tab.live else { return outcome };
        let url = engine::source_url(&wv.core);
        let title = engine::document_title(&wv.core);
        if !url.is_empty() && url != tab.url {
            tab.url = url;
            outcome.url_changed = true;
        }
        if title != tab.title {
            tab.title = title;
            outcome.title_changed = true;
        }
        outcome
    }

    /// Snapshot (url, título) por tab, para persistir sesión.
    pub fn snapshot(&self) -> Vec<(String, String)> {
        self.tabs
            .iter()
            .map(|t| (t.url.clone(), t.title.clone()))
            .collect()
    }
}
