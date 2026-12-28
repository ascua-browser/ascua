//! TabManager: vec de tabs, activa, ciclo de vida de controllers.
//! Restauración lazy: una tab restaurada no crea controller hasta activarse.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::Win32::Foundation::RECT;

use crate::adblock::Adblock;
use crate::engine::{self, Engine, FaviconSlot, WebView};

/// Contador global de ids de tab (empieza en 1; 0 queda libre como "sin opener").
static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

pub struct Tab {
    /// Id estable de la tab (no cambia al reordenar el Vec); usado para
    /// relacionar popups con su opener y localizar la tab tras un ProcessFailed.
    pub id: u64,
    pub url: String,
    pub title: String,
    pub live: Option<WebView>,
    /// Grupo al que pertenece la tab (id), o None si está suelta.
    pub group: Option<u32>,
    /// Requests bloqueados por el adblock en esta tab (lo escribe el handler
    /// de red, lo lee la UI para el badge).
    pub blocked: Arc<AtomicU32>,
    /// Bytes PNG del favicon dejados por el handler de WebView2 (los decodifica la UI).
    pub favicon_png: FaviconSlot,
    /// Favicon ya decodificado como textura egui.
    pub favicon: Option<egui::TextureHandle>,
    /// Última vez que la pestaña estuvo activa (para suspender las inactivas).
    pub last_active: Instant,
    /// Si la WebView está suspendida (memoria liberada, estado preservado).
    pub suspended: bool,
    /// Pestaña de incógnito (WebView2 InPrivate; no se registra en historial).
    pub private: bool,
}

/// Grupo de pestañas: nombre + color + colapsado. Estilo grupos de Chrome/Edge.
#[derive(Clone)]
pub struct TabGroup {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    pub collapsed: bool,
}

/// Paleta para grupos nuevos (se cicla por orden de creación). Marca Ascua
/// primero (morado, eléctrico, magenta), luego hues distintos para diferenciar.
pub const GROUP_COLORS: &[[u8; 3]] = &[
    [0x7c, 0x3a, 0xed], // ascua purple
    [0xab, 0x55, 0xf7], // electric
    [0xec, 0x40, 0x99], // magenta
    [0x9e, 0xce, 0x6a], // verde
    [0xe0, 0xaf, 0x68], // ámbar
    [0x7d, 0xcf, 0xff], // cian
];

impl Tab {
    pub fn restored(url: &str, title: &str) -> Self {
        Self {
            id: NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed),
            url: url.to_owned(),
            title: title.to_owned(),
            live: None,
            group: None,
            blocked: Arc::new(AtomicU32::new(0)),
            favicon_png: Arc::new(Mutex::new(None)),
            favicon: None,
            last_active: Instant::now(),
            suspended: false,
            private: false,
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
    pub groups: Vec<TabGroup>,
    next_group_id: u32,
}

impl TabManager {
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    /// Índice de la tab con el id dado (los ids son estables; el índice no).
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn new_tab(&mut self, engine: &Engine, bounds: RECT, url: &str, adblock: &Arc<Adblock>) {
        // Una tab nueva hereda el grupo de la activa (como Chrome: "+" dentro
        // de un grupo abre ahí). Si la activa está suelta, la nueva también.
        let inherit = self.active_tab().and_then(|t| t.group);
        self.tabs.push(Tab::restored(url, ""));
        let idx = self.tabs.len() - 1;
        self.tabs[idx].group = inherit;
        self.activate(idx, engine, bounds, adblock);
    }

    /// Nueva pestaña de incógnito (WebView2 InPrivate). No hereda grupo.
    pub fn new_private_tab(&mut self, engine: &Engine, bounds: RECT, adblock: &Arc<Adblock>) {
        let mut tab = Tab::restored(engine::PRIVATE_NEWTAB_URL, "");
        tab.private = true;
        self.tabs.push(tab);
        let idx = self.tabs.len() - 1;
        self.activate(idx, engine, bounds, adblock);
    }

    /// Nueva pestaña para un popup (NewWindowRequested): se inserta justo a la
    /// derecha del opener (como Chrome) y hereda su grupo e incógnito. Crea el
    /// WebView con `create_popup_webview` (sin navegar: WebView2 navega él solo
    /// tras `SetNewWindow`) y lo deja activo de inmediato. Devuelve el
    /// `ICoreWebView2` recién creado para que el caller complete el deferral.
    pub fn new_popup_tab(
        &mut self,
        engine: &Engine,
        bounds: RECT,
        url: &str,
        adblock: &Arc<Adblock>,
        private: bool,
        opener: u64,
    ) -> Option<ICoreWebView2> {
        let opener_idx = self.index_of(opener);
        let inherit = opener_idx
            .and_then(|i| self.tabs[i].group)
            .or_else(|| self.active_tab().and_then(|t| t.group));
        let mut tab = Tab::restored(url, "");
        tab.group = inherit;
        tab.private = private;
        let tab_id = tab.id;
        let idx = opener_idx.map(|i| i + 1).unwrap_or(self.tabs.len());
        self.tabs.insert(idx, tab);
        let counter = Arc::clone(&self.tabs[idx].blocked);
        let favicon = Arc::clone(&self.tabs[idx].favicon_png);
        match engine.create_popup_webview(
            bounds,
            Arc::clone(adblock),
            counter,
            favicon,
            private,
            tab_id,
        ) {
            Ok(wv) => {
                let core = wv.core.clone();
                self.tabs[idx].live = Some(wv);
                // No recreará el controller: `live` ya tiene Some.
                self.activate(idx, engine, bounds, adblock);
                Some(core)
            }
            Err(_) => {
                self.tabs.remove(idx);
                None
            }
        }
    }

    // ---- Grupos ----

    pub fn group(&self, id: u32) -> Option<&TabGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: u32) -> Option<&mut TabGroup> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    /// Crea un grupo nuevo con la tab `idx` dentro. Devuelve el id.
    pub fn create_group(&mut self, idx: usize) -> u32 {
        let id = self.next_group_id;
        self.next_group_id += 1;
        let color = GROUP_COLORS[self.groups.len() % GROUP_COLORS.len()];
        self.groups.push(TabGroup {
            id,
            name: format!("Grupo {}", self.groups.len() + 1),
            color,
            collapsed: false,
        });
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.group = Some(id);
        }
        id
    }

    pub fn assign_group(&mut self, idx: usize, group_id: u32) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.group = Some(group_id);
        }
    }

    pub fn ungroup(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.group = None;
        }
        self.gc_groups();
    }

    pub fn toggle_group(&mut self, group_id: u32) {
        if let Some(g) = self.group_mut(group_id) {
            g.collapsed = !g.collapsed;
        }
    }

    /// Deshace un grupo: saca todas sus tabs y lo borra.
    pub fn delete_group(&mut self, group_id: u32) {
        for tab in self.tabs.iter_mut() {
            if tab.group == Some(group_id) {
                tab.group = None;
            }
        }
        self.groups.retain(|g| g.id != group_id);
    }

    /// Borra grupos que se quedaron sin tabs.
    fn gc_groups(&mut self) {
        let used: std::collections::HashSet<u32> =
            self.tabs.iter().filter_map(|t| t.group).collect();
        self.groups.retain(|g| used.contains(&g.id));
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
            let favicon = Arc::clone(&self.tabs[idx].favicon_png);
            let private = self.tabs[idx].private;
            let tab_id = self.tabs[idx].id;
            match engine.create_webview(
                bounds,
                &url,
                Arc::clone(adblock),
                counter,
                favicon,
                private,
                tab_id,
            ) {
                Ok(wv) => self.tabs[idx].live = Some(wv),
                Err(_) => return,
            }
        }
        // Reanudar la pestaña activa si estaba suspendida y marcar su actividad.
        self.tabs[idx].last_active = Instant::now();
        if self.tabs[idx].suspended {
            if let Some(wv) = &self.tabs[idx].live {
                engine::resume(&wv.core);
            }
            self.tabs[idx].suspended = false;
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

    /// Suspende manualmente una pestaña (click derecho → dormir). No la activa.
    pub fn suspend_tab(&mut self, idx: usize) {
        if idx == self.active {
            return; // la activa es visible; TrySuspend fallaría
        }
        if let Some(tab) = self.tabs.get_mut(idx) {
            if !tab.suspended {
                if let Some(wv) = &tab.live {
                    engine::suspend(&wv.core);
                    tab.suspended = true;
                }
            }
        }
    }

    /// Reanuda manualmente una pestaña suspendida (sin activarla).
    pub fn resume_tab(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            if tab.suspended {
                if let Some(wv) = &tab.live {
                    engine::resume(&wv.core);
                }
                tab.suspended = false;
                tab.last_active = Instant::now();
            }
        }
    }

    /// Recarga una tab tras un crash del renderer (ProcessFailed, RNF-05):
    /// si tiene controller vivo, Reload y la marca como activa/no suspendida.
    pub fn reload_tab(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            if let Some(wv) = &tab.live {
                unsafe {
                    let _ = wv.core.Reload();
                }
                tab.suspended = false;
                tab.last_active = Instant::now();
            }
        }
    }

    /// Descarta el WebView de una tab (crash de su renderer estando inactiva):
    /// vuelve al estado lazy y se recrea al activarla. Conserva url/título/
    /// grupo/favicon. No gasta RAM mientras tanto.
    pub fn drop_webview(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            if let Some(wv) = tab.live.take() {
                unsafe {
                    let _ = wv.controller.Close();
                }
            }
            tab.suspended = false;
        }
    }

    /// Invalida todos los controllers vivos (el proceso browser murió: RNF-05).
    /// Conserva url/título/grupo/favicon de cada tab; las pestañas recrean su
    /// WebView de forma lazy la próxima vez que se activen.
    pub fn invalidate_all(&mut self) {
        for idx in 0..self.tabs.len() {
            self.drop_webview(idx);
        }
    }

    /// Suspende las pestañas inactivas que llevan más de `idle` sin usarse (libera
    /// su RAM preservando estado). La activa nunca se suspende. Devuelve cuántas
    /// se suspendieron en esta llamada.
    pub fn tick_suspend(&mut self, idle: Duration) -> usize {
        let active = self.active;
        let now = Instant::now();
        let mut n = 0;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            if i == active || tab.suspended {
                continue;
            }
            let Some(wv) = &tab.live else { continue };
            if now.duration_since(tab.last_active) >= idle {
                engine::suspend(&wv.core);
                tab.suspended = true;
                n += 1;
            }
        }
        n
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
        self.gc_groups();
        if self.tabs.is_empty() {
            self.new_tab(engine, bounds, home, adblock);
            return;
        }
        let new_active = if idx <= self.active {
            self.active
                .saturating_sub(if idx < self.active { 1 } else { 0 })
        } else {
            self.active
        };
        let new_active = new_active.min(self.tabs.len() - 1);
        self.activate(new_active, engine, bounds, adblock);
    }

    /// Crea el controller de TODAS las tabs (para benchmark de RAM multi-tab).
    /// Deja visible solo la activa. Normalmente no se usa: el modo normal es lazy.
    pub fn load_all(&mut self, engine: &Engine, bounds: RECT, adblock: &Arc<Adblock>) {
        for idx in 0..self.tabs.len() {
            if self.tabs[idx].live.is_none() {
                let url = self.tabs[idx].url.clone();
                let counter = Arc::clone(&self.tabs[idx].blocked);
                let favicon = Arc::clone(&self.tabs[idx].favicon_png);
                let private = self.tabs[idx].private;
                let tab_id = self.tabs[idx].id;
                if let Ok(wv) = engine.create_webview(
                    bounds,
                    &url,
                    Arc::clone(adblock),
                    counter,
                    favicon,
                    private,
                    tab_id,
                ) {
                    unsafe {
                        let _ = wv.controller.SetIsVisible(idx == self.active);
                    }
                    self.tabs[idx].live = Some(wv);
                }
            }
        }
    }

    pub fn set_bounds_active(&self, bounds: RECT) {
        if let Some(wv) = self.active_tab().and_then(|t| t.live.as_ref()) {
            unsafe {
                let _ = wv.controller.SetBounds(bounds);
            }
        }
    }

    /// Aplica la escala de rasterización a todas las pestañas vivas no suspendidas.
    pub fn set_rasterization_scale(&self, scale: f64) {
        for tab in &self.tabs {
            if !tab.suspended {
                if let Some(wv) = &tab.live {
                    engine::set_rasterization_scale(&wv.controller, scale);
                }
            }
        }
    }

    /// Muestra/oculta el WebView activo. Se usa para ocultarlo mientras hay un
    /// popup de egui (menú, tooltip) abierto: al ser ventana nativa, el WebView
    /// tapa cualquier overlay de egui que caiga sobre la página.
    pub fn set_active_visible(&self, visible: bool) {
        if let Some(wv) = self.active_tab().and_then(|t| t.live.as_ref()) {
            unsafe {
                let _ = wv.controller.SetIsVisible(visible);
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
        // La nueva pestaña se pinta con NavigateToString → Source == "about:blank";
        // no sobrescribir la url interna (ascua://newtab) con eso.
        if !url.is_empty() && url != "about:blank" && url != tab.url {
            tab.url = url;
            outcome.url_changed = true;
        }
        if title != tab.title {
            tab.title = title;
            outcome.title_changed = true;
        }
        outcome
    }

    /// Snapshot (url, título, group_id) por tab, para persistir sesión. Excluye
    /// las pestañas de incógnito (no deben sobrevivir a un reinicio).
    pub fn snapshot(&self) -> Vec<(String, String, Option<u32>)> {
        self.tabs
            .iter()
            .filter(|t| !t.private)
            .map(|t| (t.url.clone(), t.title.clone(), t.group))
            .collect()
    }

    /// Índice de la pestaña activa dentro del snapshot (que excluye incógnito).
    pub fn active_snapshot_index(&self) -> usize {
        if self.active_tab().map(|t| t.private).unwrap_or(false) {
            return 0;
        }
        self.tabs
            .iter()
            .take(self.active)
            .filter(|t| !t.private)
            .count()
    }

    pub fn groups_snapshot(&self) -> Vec<TabGroup> {
        self.groups.clone()
    }

    /// Restaura los grupos guardados y ajusta el contador de ids.
    pub fn restore_groups(&mut self, groups: Vec<TabGroup>) {
        self.next_group_id = groups.iter().map(|g| g.id + 1).max().unwrap_or(0);
        self.groups = groups;
    }
}
