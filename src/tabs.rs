//! TabManager: vec de tabs, activa, ciclo de vida de controllers.
//! Restauración lazy: una tab restaurada no crea controller hasta activarse.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::adblock::Adblock;
use crate::asistente::Asistente;
use crate::i18n::{self, Idioma, Texto};
use crate::motor::{self, FaviconSlot, Motor, NuevaVista, TipoMotor, Vista, Zona};
use crate::storage::SessionTab;
use eframe::egui;

/// Contador global de ids de tab (empieza en 1; 0 queda libre como "sin opener").
static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

pub struct Tab {
    /// Id estable de la tab (no cambia al reordenar el Vec); usado para
    /// relacionar popups con su opener y localizar la tab tras un ProcessFailed.
    pub id: u64,
    pub url: String,
    pub title: String,
    pub live: Option<Box<dyn Vista>>,
    /// Motor que pinta (o pintará) la pestaña.
    #[allow(dead_code)] // Aún no se lee: solo hay un motor.
    pub motor: TipoMotor,
    /// Grupo al que pertenece la tab (id), o None si está suelta.
    pub group: Option<u32>,
    /// Fijada arriba de la columna. Nunca es privada ni pertenece a un grupo.
    pub pinned: bool,
    /// Requests bloqueados por el adblock en esta tab (lo escribe el handler
    /// de red, lo lee la UI para el badge).
    pub blocked: Arc<AtomicU32>,
    /// Bytes PNG del favicon dejados por el handler de WebView2 (los decodifica la UI).
    pub favicon_png: FaviconSlot,
    /// Si la página se está cargando (lo escribe el motor).
    pub cargando: Arc<AtomicBool>,
    /// Si la página emite sonido, silenciada o no (lo escribe el motor).
    pub sonando: Arc<AtomicBool>,
    /// Si la página está en «pantalla completa» (lo escribe el motor).
    pub pantalla_completa: Arc<AtomicBool>,
    /// Silenciada por el usuario. No se guarda entre arranques.
    pub muted: bool,
    /// `tick_suspend` no podía suspenderla en su última pasada (sonaba o tenía
    /// una emergente enlazada).
    retenida: bool,
    /// Favicon ya decodificado como textura egui.
    pub favicon: Option<egui::TextureHandle>,
    /// El mismo, en PNG y al tamaño en que se pinta, para guardarlo con la
    /// sesión si está fijada.
    pub favicon_guardado: Option<Arc<[u8]>>,
    /// Última vez que la pestaña estuvo activa (para suspender las inactivas).
    pub last_active: Instant,
    /// Si la WebView está suspendida (memoria liberada, estado preservado).
    pub suspended: bool,
    /// Pestaña de incógnito (WebView2 InPrivate; no se registra en historial).
    pub private: bool,
    /// Pestaña que la abrió como ventana emergente.
    pub opener: Option<u64>,
    /// Emergente del panel del asistente: la pestaña que estaba a la vista, a
    /// la que se vuelve cuando se cierra sola.
    volver_a: Option<u64>,
    /// Si la página conserva `window.opener` (lo escribe el motor). Solo
    /// significa algo con `opener`.
    pub enlazada: Arc<AtomicBool>,
}

/// Estado del sonido de una pestaña.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sonido {
    Ninguno,
    Sonando,
    Silenciada,
}

/// Dónde se suelta una pestaña arrastrada.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Destino {
    /// Posición de inserción, contada antes de sacar la que se mueve.
    pub indice: usize,
    pub grupo: Option<u32>,
    /// A la rejilla de fijadas (que no tienen grupo).
    pub fijada: bool,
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
            motor: TipoMotor::default(),
            group: None,
            pinned: false,
            blocked: Arc::new(AtomicU32::new(0)),
            favicon_png: Arc::new(Mutex::new(None)),
            cargando: Arc::new(AtomicBool::new(false)),
            sonando: Arc::new(AtomicBool::new(false)),
            pantalla_completa: Arc::new(AtomicBool::new(false)),
            muted: false,
            retenida: false,
            favicon: None,
            favicon_guardado: None,
            last_active: Instant::now(),
            suspended: false,
            private: false,
            opener: None,
            volver_a: None,
            enlazada: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Deja el favicon guardado de una pestaña restaurada como si acabara de
    /// llegar de la vista: se ve sin cargar la página.
    pub fn restaurar_favicon(&mut self, png: Arc<[u8]>) {
        *self.favicon_png.lock().unwrap() = Some(png.to_vec());
        self.favicon_guardado = Some(png);
    }

    /// Lo que hay que pedir al motor para crear la vista de esta pestaña.
    fn pedir_vista<'a>(
        &self,
        zona: Zona,
        url: Option<&'a str>,
        adblock: &Arc<Adblock>,
    ) -> NuevaVista<'a> {
        NuevaVista {
            zona,
            url,
            adblock: Arc::clone(adblock),
            bloqueadas: Arc::clone(&self.blocked),
            favicon: Arc::clone(&self.favicon_png),
            cargando: Arc::clone(&self.cargando),
            sonando: Arc::clone(&self.sonando),
            pantalla_completa: Arc::clone(&self.pantalla_completa),
            lateral: false,
            tema: None,
            silenciada: self.muted,
            privada: self.private,
            enlazada: Arc::clone(&self.enlazada),
            pestana: self.id,
        }
    }

    /// Lo que enseña el altavoz. La silenciada se marca suene o no.
    pub fn sonido(&self) -> Sonido {
        if self.muted {
            Sonido::Silenciada
        } else if self.sonando.load(Ordering::Relaxed) {
            Sonido::Sonando
        } else {
            Sonido::Ninguno
        }
    }

    /// Una sin vista se puede: el silencio se aplica al crearla.
    pub fn puede_silenciar(&self) -> bool {
        self.live.as_ref().is_none_or(|v| v.puede_silenciar())
    }

    /// Reanuda la vista y le repone el silencio, que una vista dormida puede
    /// no haber admitido.
    fn despertar(&mut self) {
        if let Some(vista) = &self.live {
            vista.reanudar();
            vista.silenciar(self.muted);
        }
        self.suspended = false;
    }

    /// Las privadas no se fijan: fijar es guardar.
    pub fn fijable(&self) -> bool {
        !self.private
    }

    /// Título que se muestra. El de las páginas internas sale de su dirección,
    /// no del guardado, para que siga al idioma vigente; el resto usa el título
    /// de la página o, si no tiene, la dirección.
    pub fn titulo_visible(&self, idioma: Idioma) -> &str {
        let fijo = |texto| i18n::en_idioma(idioma, texto);
        match self.url.as_str() {
            motor::NEWTAB_URL => fijo(Texto::NuevaPestana),
            motor::PRIVATE_NEWTAB_URL => fijo(Texto::NavegacionPrivada),
            _ if !self.title.trim().is_empty() => &self.title,
            "" => fijo(Texto::NuevaPestana),
            url => url,
        }
    }
}

/// La página interna a la que se ha vuelto por el historial, si es el caso. El
/// motor la pinta desde texto: su dirección es "about:blank" (igual que una carga
/// sin empezar) y, al volver a ella por el historial, vacía. El título las
/// distingue.
fn interna_en_blanco(fuente: &str, titulo: &str, privada: bool) -> Option<&'static str> {
    if fuente != "about:blank" && !fuente.is_empty() {
        return None;
    }
    let (url, texto) = if privada {
        (motor::PRIVATE_NEWTAB_URL, Texto::NavegacionPrivada)
    } else {
        (motor::NEWTAB_URL, Texto::NuevaPestana)
    };
    [Idioma::Es, Idioma::En]
        .iter()
        .any(|&idioma| i18n::en_idioma(idioma, texto) == titulo)
        .then_some(url)
}

#[derive(Default)]
pub struct SyncOutcome {
    pub url_changed: bool,
    pub title_changed: bool,
}

/// La vista del panel del asistente. Por dentro es una pestaña (mismo perfil,
/// bloqueador, permisos y suspensión), pero no está en `tabs`: ni se ve en la
/// columna, ni se guarda con la sesión, ni se cuenta entre las cerradas.
pub struct Lateral {
    pub tab: Tab,
    /// El asistente cuya web tiene cargada.
    pub asistente: &'static Asistente,
}

#[derive(Default)]
pub struct TabManager {
    /// `None` hasta que el panel se abre por primera vez.
    pub lateral: Option<Lateral>,
    /// Si el usuario tiene el panel abierto (aunque ahora no se vea).
    pub panel_abierto: bool,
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

    pub fn new_tab(&mut self, motor: &dyn Motor, bounds: Zona, url: &str, adblock: &Arc<Adblock>) {
        // Una tab nueva hereda el grupo de la activa (como Chrome: "+" dentro
        // de un grupo abre ahí). Si la activa está suelta, la nueva también.
        let inherit = self.active_tab().and_then(|t| t.group);
        self.tabs.push(Tab::restored(url, ""));
        let idx = self.tabs.len() - 1;
        self.tabs[idx].group = inherit;
        let idx = self.compactar_siguiendo(idx);
        self.activate(idx, motor, bounds, adblock);
    }

    /// Nueva pestaña al final y fuera de todo grupo: lo que llega de fuera no
    /// es parte de lo que se estaba haciendo.
    pub fn nueva_suelta(
        &mut self,
        motor: &dyn Motor,
        bounds: Zona,
        url: &str,
        adblock: &Arc<Adblock>,
    ) {
        self.tabs.push(Tab::restored(url, ""));
        let idx = self.compactar_siguiendo(self.tabs.len() - 1);
        self.activate(idx, motor, bounds, adblock);
    }

    /// Nueva pestaña de incógnito (sin rastro en disco). No hereda grupo.
    pub fn new_private_tab(&mut self, motor: &dyn Motor, bounds: Zona, adblock: &Arc<Adblock>) {
        let mut tab = Tab::restored(motor::PRIVATE_NEWTAB_URL, "");
        tab.private = true;
        self.tabs.push(tab);
        let idx = self.tabs.len() - 1;
        self.activate(idx, motor, bounds, adblock);
    }

    /// Nueva pestaña para un popup (NewWindowRequested): se inserta justo a la
    /// derecha del opener (como Chrome) y hereda su grupo e incógnito. Crea la
    /// vista sin dirección (la navega el motor al adoptarla) y la deja activa de
    /// inmediato. Devuelve la vista para que el caller complete la petición.
    pub fn new_popup_tab(
        &mut self,
        motor: &dyn Motor,
        bounds: Zona,
        url: &str,
        adblock: &Arc<Adblock>,
        private: bool,
        opener: u64,
    ) -> Option<&dyn Vista> {
        let opener_idx = self.index_of(opener);
        let del_panel = self.lateral.as_ref().is_some_and(|l| l.tab.id == opener);
        let inherit = opener_idx
            .and_then(|i| self.tabs[i].group)
            .or_else(|| self.active_tab().and_then(|t| t.group))
            // La del panel no es parte de lo que se estaba haciendo.
            .filter(|_| !del_panel);
        let mut tab = Tab::restored(url, "");
        tab.group = inherit;
        tab.private = private;
        tab.opener = Some(opener);
        tab.volver_a = self.active_tab().map(|t| t.id).filter(|_| del_panel);
        tab.motor = motor.tipo();
        let idx = opener_idx.map(|i| i + 1).unwrap_or(self.tabs.len());
        self.tabs.insert(idx, tab);
        match motor.crear_vista(self.tabs[idx].pedir_vista(bounds, None, adblock)) {
            Ok(vista) => {
                self.tabs[idx].live = Some(vista);
                // Puede heredar un grupo que no es el de su vecina.
                let idx = self.compactar_siguiendo(idx);
                // No recreará la vista: `live` ya tiene Some.
                self.activate(idx, motor, bounds, adblock);
                self.tabs[idx].live.as_deref()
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

    /// Crea un grupo nuevo con la tab `idx` dentro y borra el que deje vacío.
    /// Devuelve el id.
    pub fn create_group(&mut self, idx: usize) -> u32 {
        self.create_group_in(idx, i18n::idioma())
    }

    /// Como `create_group`, con el nombre por defecto en `idioma`.
    pub fn create_group_in(&mut self, idx: usize, idioma: Idioma) -> u32 {
        let id = self.next_group_id;
        self.next_group_id += 1;
        let color = GROUP_COLORS[self.groups.len() % GROUP_COLORS.len()];
        // El primer número libre: contar grupos repite nombres tras borrar uno.
        let name = (1..)
            .map(|n| i18n::nombre_grupo(idioma, n))
            .find(|nombre| self.groups.iter().all(|g| g.name != *nombre))
            .expect("hay más números que grupos");
        self.groups.push(TabGroup {
            id,
            name,
            color,
            collapsed: false,
        });
        if let Some(tab) = self.tabs.get_mut(idx)
            && !tab.pinned
        {
            tab.group = Some(id);
        }
        self.gc_groups();
        self.compactar();
        id
    }

    /// Mete la tab `idx` en el grupo `group_id` y borra el que deje vacío.
    pub fn assign_group(&mut self, idx: usize, group_id: u32) {
        let fuera = |t: &Tab| t.pinned || t.group == Some(group_id);
        if self.tabs.get(idx).is_none_or(fuera) {
            return;
        }
        // Entra al final del grupo: es el grupo el que se queda en su sitio.
        let ultima = self.tabs.iter().rposition(|t| t.group == Some(group_id));
        self.tabs[idx].group = Some(group_id);
        if let Some(ultima) = ultima {
            let destino = if idx < ultima { ultima } else { ultima + 1 };
            let activa = self.tabs.get(self.active).map(|t| t.id);
            let tab = self.tabs.remove(idx);
            self.tabs.insert(destino, tab);
            self.seguir(activa);
        }
        self.gc_groups();
        self.compactar();
    }

    pub fn ungroup(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            tab.group = None;
        }
        self.gc_groups();
        self.compactar();
    }

    // ---- Fijadas ----

    /// Cuántas pestañas fijadas hay: van siempre las primeras del `Vec`.
    pub fn fijadas(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    /// Fija la tab `idx` (sale de su grupo y pasa al final de las fijadas) o la
    /// suelta (queda la primera de las demás). Las privadas no se fijan.
    pub fn alternar_fijada(&mut self, idx: usize) {
        if !self.tabs.get(idx).is_some_and(Tab::fijable) {
            return;
        }
        let activa = self.tabs.get(self.active).map(|t| t.id);
        let mut tab = self.tabs.remove(idx);
        tab.pinned = !tab.pinned;
        tab.group = None;
        // En los dos casos, la frontera entre las fijadas y el resto.
        let destino = self.fijadas();
        self.tabs.insert(destino, tab);
        self.seguir(activa);
        self.gc_groups();
        self.compactar();
    }

    /// Lleva la tab `idx` a `destino`: reordena, la mete o saca de un grupo y la
    /// fija o desfija. Las privadas no se fijan; si el destino partiría un
    /// grupo o la frontera de las fijadas, se ajusta al hueco válido.
    pub fn mover(&mut self, idx: usize, destino: Destino) {
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        if destino.fijada && !tab.fijable() {
            return;
        }
        let grupo = destino
            .grupo
            .filter(|&g| !destino.fijada && self.group(g).is_some());
        let activa = self.tabs.get(self.active).map(|t| t.id);
        let mut tab = self.tabs.remove(idx);
        tab.pinned = destino.fijada;
        tab.group = grupo;
        let antes = usize::from(idx < destino.indice);
        let mut hueco = destino.indice.saturating_sub(antes).min(self.tabs.len());
        let fijadas = self.fijadas();
        hueco = if destino.fijada {
            hueco.min(fijadas)
        } else {
            hueco.max(fijadas)
        };
        let de_su_grupo = |t: &Tab| grupo.is_some() && t.group == grupo;
        if let Some(primera) = self.tabs.iter().position(de_su_grupo) {
            let ultima = self.tabs.iter().rposition(de_su_grupo).unwrap_or(primera);
            hueco = hueco.clamp(primera, ultima + 1);
        } else {
            // En medio de otro grupo: detrás de él.
            while hueco > 0
                && hueco < self.tabs.len()
                && self.tabs[hueco].group.is_some()
                && self.tabs[hueco - 1].group == self.tabs[hueco].group
            {
                hueco += 1;
            }
        }
        self.tabs.insert(hueco, tab);
        self.seguir(activa);
        self.gc_groups();
        self.compactar();
    }

    /// Silencia la tab `idx` o le quita el silencio.
    pub fn alternar_silencio(&mut self, idx: usize) {
        let Some(tab) = self.tabs.get_mut(idx) else {
            return;
        };
        if !tab.puede_silenciar() {
            return;
        }
        tab.muted = !tab.muted;
        if let Some(vista) = &tab.live {
            vista.silenciar(tab.muted);
        }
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

    /// Pone delante las fijadas y junta las pestañas de cada grupo donde está la
    /// primera. Así el orden del `Vec` es el que se ve en la columna, y también
    /// el del teclado.
    pub fn compactar(&mut self) {
        let activa = self.tabs.get(self.active).map(|t| t.id);
        let mut primeras: Vec<u32> = Vec::new();
        let mut claves: Vec<(u64, usize)> = Vec::with_capacity(self.tabs.len());
        for (i, tab) in self.tabs.iter().enumerate() {
            let clave = match tab.group {
                Some(g) => {
                    if !primeras.contains(&g) {
                        primeras.push(g);
                    }
                    self.tabs
                        .iter()
                        .position(|t| t.group == Some(g))
                        .unwrap_or(i)
                }
                None => i,
            };
            claves.push((tab.id, clave));
        }
        let posicion = |id| claves.iter().find(|c| c.0 == id).map_or(0, |c| c.1);
        // Estable: dentro de cada grupo se respeta el orden que había.
        self.tabs.sort_by_key(|t| (!t.pinned, posicion(t.id)));
        self.seguir(activa);
    }

    /// Como `compactar`, devolviendo dónde ha quedado la pestaña `idx`.
    fn compactar_siguiendo(&mut self, idx: usize) -> usize {
        let id = self.tabs.get(idx).map(|t| t.id);
        self.compactar();
        id.and_then(|id| self.index_of(id)).unwrap_or(idx)
    }

    /// Tras reordenar, `active` vuelve a apuntar a la misma pestaña.
    fn seguir(&mut self, activa: Option<u64>) {
        if let Some(i) = activa.and_then(|id| self.index_of(id)) {
            self.active = i;
        }
    }

    /// Las pestañas que recorre el teclado, en orden visual: las de un grupo
    /// plegado no se ven y se saltan. Si no queda ninguna a la vista, todas.
    fn recorribles(&self) -> Vec<usize> {
        let a_la_vista: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| {
                self.tabs[i]
                    .group
                    .and_then(|g| self.group(g))
                    .is_none_or(|g| !g.collapsed)
            })
            .collect();
        if a_la_vista.is_empty() {
            (0..self.tabs.len()).collect()
        } else {
            a_la_vista
        }
    }

    /// La que sigue a la activa (Ctrl+Tab) o la anterior, dando la vuelta.
    pub fn vecina(&self, adelante: bool) -> Option<usize> {
        let v = self.recorribles();
        let otra = if adelante {
            v.iter().find(|&&i| i > self.active).or(v.first())
        } else {
            v.iter().rev().find(|&&i| i < self.active).or(v.last())
        };
        otra.copied()
    }

    /// La de Ctrl+1..8 (`n` de 0 a 7); con 8 (Ctrl+9), la última.
    pub fn en_posicion(&self, n: usize) -> Option<usize> {
        let v = self.recorribles();
        if n == 8 {
            v.last().copied()
        } else {
            v.get(n).copied()
        }
    }

    /// Despliega el grupo de la pestaña `idx`, para que se vea al activarla.
    pub fn mostrar(&mut self, idx: usize) {
        if let Some(g) = self.tabs.get(idx).and_then(|t| t.group)
            && let Some(g) = self.group_mut(g)
        {
            g.collapsed = false;
        }
    }

    /// Borra grupos que se quedaron sin tabs.
    fn gc_groups(&mut self) {
        let used: std::collections::HashSet<u32> =
            self.tabs.iter().filter_map(|t| t.group).collect();
        self.groups.retain(|g| used.contains(&g.id));
    }

    /// Activa la tab `idx`: crea su vista si hace falta (lazy) y ajusta visibilidades.
    pub fn activate(
        &mut self,
        idx: usize,
        motor: &dyn Motor,
        bounds: Zona,
        adblock: &Arc<Adblock>,
    ) {
        if idx >= self.tabs.len() {
            return;
        }
        self.active = idx;
        if self.tabs[idx].live.is_none() && !self.load(idx, motor, bounds, adblock) {
            return;
        }
        // Reanudar la pestaña activa si estaba suspendida y marcar su actividad.
        self.tabs[idx].last_active = Instant::now();
        if self.tabs[idx].suspended {
            self.tabs[idx].despertar();
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            if let Some(vista) = &tab.live {
                vista.poner_visible(i == idx);
                if i == idx {
                    vista.poner_zona(bounds);
                }
            }
        }
    }

    /// Crea la vista de la tab `idx`. `false` si el motor no ha podido.
    fn load(
        &mut self,
        idx: usize,
        motor: &dyn Motor,
        bounds: Zona,
        adblock: &Arc<Adblock>,
    ) -> bool {
        let tab = &mut self.tabs[idx];
        let url = tab.url.clone();
        match motor.crear_vista(tab.pedir_vista(bounds, Some(&url), adblock)) {
            Ok(vista) => {
                tab.live = Some(vista);
                tab.motor = motor.tipo();
                true
            }
            Err(_) => false,
        }
    }

    /// Suspende manualmente una pestaña (click derecho → dormir). No la activa.
    pub fn suspend_tab(&mut self, idx: usize) {
        if idx == self.active {
            return; // la activa es visible; no se puede suspender
        }
        if let Some(tab) = self.tabs.get_mut(idx)
            && !tab.suspended
            && let Some(vista) = &tab.live
        {
            tab.suspended = vista.suspender();
        }
    }

    /// Reanuda manualmente una pestaña suspendida (sin activarla).
    pub fn resume_tab(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx)
            && tab.suspended
        {
            tab.despertar();
            tab.last_active = Instant::now();
        }
    }

    /// Recarga una tab tras un crash del renderer (ProcessFailed, RNF-05):
    /// si tiene vista viva, la recarga y la marca como activa/no suspendida.
    pub fn reload_tab(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx)
            && let Some(vista) = &tab.live
        {
            vista.recargar();
            tab.suspended = false;
            tab.last_active = Instant::now();
        }
    }

    /// Descarta la vista de una tab (crash de su renderer estando inactiva):
    /// vuelve al estado lazy y se recrea al activarla. Conserva url/título/
    /// grupo/favicon. No gasta RAM mientras tanto.
    pub fn drop_webview(&mut self, idx: usize) {
        if let Some(tab) = self.tabs.get_mut(idx) {
            if let Some(vista) = tab.live.take() {
                vista.cerrar();
            }
            tab.suspended = false;
            tab.cargando.store(false, Ordering::Relaxed);
            tab.sonando.store(false, Ordering::Relaxed);
            tab.retenida = false;
        }
    }

    /// Invalida todas las vistas vivas (el proceso browser murió: RNF-05).
    /// Conserva url/título/grupo/favicon de cada tab; las pestañas recrean su
    /// vista de forma lazy la próxima vez que se activen.
    pub fn invalidate_all(&mut self) {
        for idx in 0..self.tabs.len() {
            self.drop_webview(idx);
        }
        self.destruir_lateral();
    }

    /// Ids de las dos puntas de cada relación `window.opener` viva: suspender la
    /// abridora o la emergente dejaría a medias un inicio de sesión.
    fn enlazadas(&self) -> Vec<u64> {
        let mut ids = Vec::new();
        for tab in &self.tabs {
            if tab.live.is_none() || !tab.enlazada.load(Ordering::Relaxed) {
                continue;
            }
            let abridora = tab.opener.and_then(|o| {
                let panel = self.lateral.as_ref().map(|l| &l.tab);
                let en_columna = self.index_of(o).map(|i| &self.tabs[i]);
                en_columna.or(panel.filter(|p| p.id == o))
            });
            if let Some(abridora) = abridora
                && abridora.live.is_some()
            {
                ids.extend([tab.id, abridora.id]);
            }
        }
        ids
    }

    /// Suspende las pestañas inactivas que llevan más de `idle` sin usarse (libera
    /// su RAM preservando estado). El plazo cuenta desde que la pestaña deja de
    /// ser la activa: mientras lo es, cada pasada lo pone a cero.
    /// La activa nunca se suspende, ni una que esté
    /// sonando sin silenciar (suspenderla cortaría el audio), ni las dos puntas de
    /// una emergente enlazada. Para estas, el plazo empieza a contar cuando dejan
    /// de estarlo. Devuelve cuántas se suspendieron en
    /// esta llamada.
    pub fn tick_suspend(&mut self, idle: Duration) -> usize {
        let active = self.active;
        let now = Instant::now();
        let enlazadas = self.enlazadas();
        let mut n = 0;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            // La activa también se sigue: puede callarse y dejar de serlo.
            if tab.sonido() == Sonido::Sonando || enlazadas.contains(&tab.id) {
                tab.retenida = true;
                continue;
            }
            if std::mem::take(&mut tab.retenida) {
                tab.last_active = now;
            }
            if i == active {
                tab.last_active = now;
                continue;
            }
            if tab.suspended {
                continue;
            }
            let Some(vista) = &tab.live else { continue };
            if now.duration_since(tab.last_active) >= idle && vista.suspender() {
                tab.suspended = true;
                n += 1;
            }
        }
        // El panel cerrado, como una inactiva más; abierto (aunque algo lo tape
        // un momento) no se duerme: cortaría una respuesta a medias.
        if let Some(Lateral { tab, .. }) = &mut self.lateral {
            if self.panel_abierto || tab.sonido() == Sonido::Sonando || enlazadas.contains(&tab.id)
            {
                tab.last_active = now;
            } else if !tab.suspended
                && let Some(vista) = &tab.live
                && now.duration_since(tab.last_active) >= idle
                && vista.suspender()
            {
                tab.suspended = true;
                n += 1;
            }
        }
        n
    }

    // ---- Panel del asistente ----

    /// Deja la vista del panel visible en `zona` con la web de `asistente`; la
    /// crea si hace falta. `url` es lo que hay que cargar; `None` deja lo que
    /// tuviera (o `inicio`, si es nueva o de otro asistente).
    #[allow(clippy::too_many_arguments)]
    pub fn mostrar_lateral(
        &mut self,
        motor: &dyn Motor,
        zona: Zona,
        asistente: &'static Asistente,
        url: Option<&str>,
        inicio: &str,
        adblock: &Arc<Adblock>,
    ) {
        if let Some(Lateral {
            tab,
            asistente: cargado,
        }) = &mut self.lateral
            && tab.live.is_some()
        {
            if tab.suspended {
                tab.despertar();
            }
            tab.last_active = Instant::now();
            let cambia = *cargado != asistente;
            *cargado = asistente;
            if let Some(vista) = &tab.live {
                if let Some(url) = url.or(cambia.then_some(inicio)) {
                    vista.navegar(url);
                }
                vista.poner_zona(zona);
                vista.poner_visible(true);
            }
            return;
        }
        let mut tab = Tab::restored(url.unwrap_or(inicio), "");
        let pedido = NuevaVista {
            lateral: true,
            tema: Some(crate::ui::theme::tema_del_panel()),
            ..tab.pedir_vista(zona, Some(url.unwrap_or(inicio)), adblock)
        };
        if let Ok(vista) = motor.crear_vista(pedido) {
            tab.live = Some(vista);
            self.lateral = Some(Lateral { tab, asistente });
        } else {
            self.panel_abierto = false;
        }
    }

    /// La vista del panel, si la hay.
    pub fn vista_lateral(&self) -> Option<&dyn Vista> {
        self.lateral.as_ref().and_then(|l| l.tab.live.as_deref())
    }

    pub fn ocultar_lateral(&self) {
        if let Some(vista) = self.vista_lateral() {
            vista.poner_visible(false);
        }
    }

    /// Cierra de verdad la vista del panel (ya no hay asistente, o se ha caído).
    pub fn destruir_lateral(&mut self) {
        self.panel_abierto = false;
        if let Some(vista) = self.lateral.take().and_then(|l| l.tab.live) {
            vista.cerrar();
        }
    }

    /// Índice de la pestaña `id`, que se va a cerrar sin que lo pida el usuario.
    /// Si es la activa, antes pasa el turno a la que la abrió.
    pub fn prepare_self_close(&mut self, id: u64) -> Option<usize> {
        let idx = self.index_of(id)?;
        let destino = self.tabs[idx].volver_a.or(self.tabs[idx].opener);
        if idx == self.active
            && let Some(destino) = destino.and_then(|o| self.index_of(o))
        {
            self.active = destino;
        }
        Some(idx)
    }

    /// Como `prepare_self_close`, para `window.close()`. Solo valen las que abrió
    /// otra página: Chromium también deja cerrarse a una sin historial detrás, y
    /// eso permitiría a cualquier sitio cerrar una pestaña del usuario.
    pub fn prepare_script_close(&mut self, id: u64) -> Option<usize> {
        self.tabs[self.index_of(id)?].opener?;
        self.prepare_self_close(id)
    }

    /// Cierra la tab `idx`. Garantiza que siempre queda al menos una tab.
    pub fn close(
        &mut self,
        idx: usize,
        motor: &dyn Motor,
        bounds: Zona,
        home: &str,
        adblock: &Arc<Adblock>,
    ) {
        if idx >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(idx);
        if let Some(vista) = tab.live {
            vista.cerrar();
        }
        self.gc_groups();
        if self.tabs.is_empty() {
            self.new_tab(motor, bounds, home, adblock);
            return;
        }
        let new_active = if idx <= self.active {
            self.active
                .saturating_sub(if idx < self.active { 1 } else { 0 })
        } else {
            self.active
        };
        let new_active = new_active.min(self.tabs.len() - 1);
        self.activate(new_active, motor, bounds, adblock);
    }

    /// Crea la vista de TODAS las tabs (para benchmark de RAM multi-tab).
    /// Deja visible solo la activa. Normalmente no se usa: el modo normal es lazy.
    pub fn load_all(&mut self, motor: &dyn Motor, bounds: Zona, adblock: &Arc<Adblock>) {
        for idx in 0..self.tabs.len() {
            if self.tabs[idx].live.is_none()
                && self.load(idx, motor, bounds, adblock)
                && let Some(vista) = &self.tabs[idx].live
            {
                vista.poner_visible(idx == self.active);
            }
        }
    }

    /// Lleva la carpeta de descargas vigente a las pestañas ya creadas.
    pub fn update_download_dir(&self, carpeta: &std::path::Path) {
        let vistas = self.tabs.iter().filter_map(|t| t.live.as_deref());
        for vista in vistas.chain(self.vista_lateral()) {
            vista.poner_carpeta_descargas(carpeta);
        }
    }

    pub fn set_bounds_active(&self, bounds: Zona) {
        if let Some(vista) = self.active_tab().and_then(|t| t.live.as_ref()) {
            vista.poner_zona(bounds);
        }
    }

    /// Aplica la escala de rasterización a todas las pestañas vivas no suspendidas.
    pub fn set_rasterization_scale(&self, scale: f64) {
        let panel = self.lateral.as_ref().map(|l| &l.tab);
        for tab in self.tabs.iter().chain(panel) {
            if !tab.suspended
                && let Some(vista) = &tab.live
            {
                vista.poner_escala(scale);
            }
        }
    }

    /// Muestra/oculta la vista activa. Se usa para ocultarlo mientras hay un
    /// popup de egui (menú, tooltip) abierto: al ser ventana nativa, la vista
    /// tapa cualquier overlay de egui que caiga sobre la página.
    pub fn set_active_visible(&self, visible: bool) {
        if let Some(vista) = self.active_tab().and_then(|t| t.live.as_ref()) {
            vista.poner_visible(visible);
        }
    }

    /// Lleva el asistente elegido a las nuevas pestañas ya abiertas.
    pub fn update_assistant_link(&mut self, acceso: Option<&'static Asistente>) {
        for tab in &mut self.tabs {
            if tab.url != motor::NEWTAB_URL || tab.live.is_none() {
                continue;
            }
            if tab.suspended {
                tab.despertar();
                tab.last_active = Instant::now();
            }
            if let Some(vista) = &tab.live {
                vista.actualizar_asistente(acceso);
            }
        }
    }

    /// Lleva el buscador y el idioma nuevos a las páginas internas ya abiertas.
    /// Las dormidas se despiertan (volverán a suspenderse solas).
    pub fn update_internal_pages(&mut self, search_template: &str, idioma: Idioma) {
        for tab in &mut self.tabs {
            if tab.url != motor::NEWTAB_URL && tab.url != motor::PRIVATE_NEWTAB_URL {
                continue;
            }
            if tab.live.is_none() {
                continue;
            }
            if tab.suspended {
                tab.despertar();
                tab.last_active = Instant::now();
            }
            let Some(vista) = &tab.live else { continue };
            vista.actualizar_buscador(search_template);
            let privada = tab.url == motor::PRIVATE_NEWTAB_URL;
            vista.actualizar_idioma(privada, idioma);
        }
    }

    /// Sincroniza url/título de la tab activa desde su vista.
    pub fn sync_active(&mut self) -> SyncOutcome {
        let mut outcome = SyncOutcome::default();
        let idx = self.active;
        let Some(tab) = self.tabs.get_mut(idx) else {
            return outcome;
        };
        let Some(vista) = &tab.live else {
            return outcome;
        };
        let mut url = vista.url();
        let title = vista.titulo();
        if let Some(interna) = interna_en_blanco(&url, &title, tab.private) {
            url = interna.to_owned();
        }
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

    /// Snapshot (url, título, group_id, fijada, favicon) por tab, para persistir
    /// sesión.
    /// Excluye las pestañas de incógnito (no deben sobrevivir a un reinicio).
    pub fn snapshot(&self) -> Vec<SessionTab> {
        self.tabs
            .iter()
            .filter(|t| !t.private)
            .map(|t| {
                let favicon = t.favicon_guardado.clone().filter(|_| t.pinned);
                (t.url.clone(), t.title.clone(), t.group, t.pinned, favicon)
            })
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

    /// Grupos que se guardan con la sesión: los que solo tienen pestañas de
    /// incógnito no dejan rastro.
    pub fn groups_de_sesion(&self) -> Vec<TabGroup> {
        self.groups
            .iter()
            .filter(|g| {
                self.tabs
                    .iter()
                    .any(|t| !t.private && t.group == Some(g.id))
            })
            .cloned()
            .collect()
    }

    /// Restaura los grupos guardados y ajusta el contador de ids.
    pub fn restore_groups(&mut self, groups: Vec<TabGroup>) {
        self.next_group_id = groups.iter().map(|g| g.id + 1).max().unwrap_or(0);
        self.groups = groups;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn solo_se_guarda_el_favicon_de_las_fijadas_y_se_restaura() {
        let icono: super::Arc<[u8]> = super::Arc::from([7u8].as_slice());
        let mut m = super::TabManager::default();
        for _ in 0..2 {
            let mut tab = super::Tab::restored("https://a.es/", "");
            tab.restaurar_favicon(icono.clone());
            // Queda en la ranura que la interfaz decodifica, sin vista ninguna.
            assert_eq!(*tab.favicon_png.lock().unwrap(), Some(vec![7]));
            assert!(tab.live.is_none());
            m.tabs.push(tab);
        }
        m.tabs[0].pinned = true;
        let guardados: Vec<_> = m.snapshot().into_iter().map(|t| t.4).collect();
        assert_eq!(guardados, [Some(icono), None]);
    }

    use super::*;
    use crate::motor::falso::MotorFalso;

    fn a(indice: usize, grupo: Option<u32>) -> Destino {
        Destino {
            indice,
            grupo,
            fijada: false,
        }
    }

    fn fijar_en(indice: usize) -> Destino {
        Destino {
            indice,
            grupo: None,
            fijada: true,
        }
    }

    fn titulos(m: &TabManager) -> Vec<&str> {
        m.tabs.iter().map(|t| t.title.as_str()).collect()
    }

    #[test]
    fn mover_reordena_y_la_activa_sigue_siendo_la_misma() {
        let mut m = gestor(4);
        m.active = 0;
        m.mover(0, a(3, None));
        assert_eq!(titulos(&m), ["T1", "T2", "T0", "T3"]);
        assert_eq!(m.active, 2);
        m.mover(3, a(0, None));
        assert_eq!(titulos(&m), ["T3", "T1", "T2", "T0"]);
        // Soltarla donde estaba no cambia nada.
        m.mover(1, a(1, None));
        m.mover(1, a(2, None));
        m.mover(9, a(0, None));
        assert_eq!(titulos(&m), ["T3", "T1", "T2", "T0"]);
    }

    #[test]
    fn mover_mete_en_un_grupo_cambia_de_grupo_y_saca() {
        let mut m = gestor(5);
        let g = m.create_group(0);
        m.assign_group(1, g);
        let h = m.create_group(2);
        // Dentro de un grupo, en un punto concreto.
        m.mover(4, a(1, Some(g)));
        assert_eq!(titulos(&m), ["T0", "T4", "T1", "T2", "T3"]);
        assert_eq!(m.tabs[1].group, Some(g));
        // A otro grupo.
        m.mover(0, a(4, Some(h)));
        assert_eq!(titulos(&m), ["T4", "T1", "T2", "T0", "T3"]);
        assert_eq!(
            grupos_de_tabs(&m),
            [Some(g), Some(g), Some(h), Some(h), None]
        );
        // Fuera de todo grupo, al final.
        m.mover(0, a(5, None));
        assert_eq!(titulos(&m), ["T1", "T2", "T0", "T3", "T4"]);
        assert_eq!(m.tabs[4].group, None);
    }

    #[test]
    fn el_grupo_que_se_queda_vacio_se_borra_y_el_de_una_sola_se_conserva() {
        let mut m = gestor(3);
        let g = m.create_group(1);
        m.mover(1, a(0, Some(g)));
        assert_eq!(titulos(&m), ["T1", "T0", "T2"]);
        assert_eq!(ids_de_grupos(&m), [g]);
        m.mover(0, a(3, None));
        assert!(m.groups.is_empty());
    }

    #[test]
    fn un_grupo_no_se_parte_al_soltar_en_medio_o_fuera_de_el() {
        let mut m = gestor(4);
        let g = m.create_group(1);
        m.assign_group(2, g);
        // Suelta en medio del grupo: pasa detrás, y el grupo no se mueve.
        m.mover(0, a(2, None));
        assert_eq!(titulos(&m), ["T1", "T2", "T0", "T3"]);
        // Con grupo pero lejos de él: al borde del grupo.
        m.mover(3, a(4, Some(g)));
        assert_eq!(titulos(&m), ["T1", "T2", "T3", "T0"]);
        assert_eq!(m.tabs[2].group, Some(g));
        // Un grupo que ya no existe no cuenta.
        m.mover(3, a(3, Some(99)));
        assert_eq!(m.tabs[3].group, None);
    }

    #[test]
    fn soltar_en_la_rejilla_fija_y_sacar_de_ella_desfija() {
        let mut m = gestor(4);
        let g = m.create_group(2);
        m.mover(2, fijar_en(0));
        assert_eq!(titulos(&m), ["T2", "T0", "T1", "T3"]);
        assert!(m.tabs[0].pinned && m.tabs[0].group.is_none());
        assert!(m.group(g).is_none());
        // Entre las fijadas, en su sitio; más allá de la rejilla, al final.
        m.mover(3, fijar_en(9));
        assert_eq!(titulos(&m), ["T2", "T3", "T0", "T1"]);
        m.mover(1, fijar_en(0));
        assert_eq!(titulos(&m), ["T3", "T2", "T0", "T1"]);
        // De la rejilla a la lista.
        m.mover(0, a(4, None));
        assert_eq!(titulos(&m), ["T2", "T0", "T1", "T3"]);
        assert!(!m.tabs[3].pinned);
        // Nunca por delante de las fijadas.
        m.mover(3, a(0, None));
        assert_eq!(titulos(&m), ["T2", "T3", "T0", "T1"]);
    }

    #[test]
    fn una_privada_no_se_fija_arrastrando() {
        let mut m = gestor(2);
        m.tabs[1].private = true;
        m.mover(1, fijar_en(0));
        assert_eq!(titulos(&m), ["T0", "T1"]);
        assert_eq!(m.fijadas(), 0);
        m.mover(1, a(0, None));
        assert_eq!(titulos(&m), ["T1", "T0"]);
    }

    /// Gestor con `n` pestañas sin WebView (estado lazy).
    fn gestor(n: usize) -> TabManager {
        let mut m = TabManager::default();
        for i in 0..n {
            m.tabs
                .push(Tab::restored(&format!("https://{i}.com"), &format!("T{i}")));
        }
        m
    }

    fn grupos_de_tabs(m: &TabManager) -> Vec<Option<u32>> {
        m.tabs.iter().map(|t| t.group).collect()
    }

    fn ids_de_grupos(m: &TabManager) -> Vec<u32> {
        m.groups.iter().map(|g| g.id).collect()
    }

    #[test]
    fn crea_grupos_con_id_nombre_y_color_consecutivos() {
        let mut m = gestor(2);
        assert_eq!(m.create_group_in(0, Idioma::Es), 0);
        assert_eq!(m.create_group_in(1, Idioma::Es), 1);
        assert_eq!(grupos_de_tabs(&m), [Some(0), Some(1)]);
        let g = m.group(1).unwrap();
        assert_eq!(g.name, "Grupo 2");
        assert_eq!(g.color, GROUP_COLORS[1]);
        assert!(!g.collapsed);
    }

    #[test]
    fn los_colores_de_grupo_se_ciclan() {
        let mut m = gestor(GROUP_COLORS.len() + 1);
        let mut ultimo = 0;
        for i in 0..=GROUP_COLORS.len() {
            ultimo = m.create_group(i);
        }
        assert_eq!(m.group(ultimo).unwrap().color, GROUP_COLORS[0]);
    }

    #[test]
    fn crear_grupo_con_indice_invalido_no_deja_un_grupo_vacio() {
        let mut m = gestor(1);
        m.create_group(9);
        assert!(m.groups.is_empty());
        assert_eq!(grupos_de_tabs(&m), [None]);
    }

    #[test]
    fn asigna_pestana_a_un_grupo() {
        let mut m = gestor(2);
        let g = m.create_group(0);
        m.assign_group(1, g);
        m.assign_group(9, g);
        assert_eq!(grupos_de_tabs(&m), [Some(g), Some(g)]);
    }

    #[test]
    fn mover_la_ultima_pestana_elimina_el_grupo_vacio() {
        let mut m = gestor(2);
        let a = m.create_group(0);
        let b = m.create_group(1);
        m.assign_group(0, b);
        assert_eq!(grupos_de_tabs(&m), [Some(b), Some(b)]);
        assert!(m.group(a).is_none());
        assert_eq!(ids_de_grupos(&m), [b]);
    }

    #[test]
    fn un_grupo_nuevo_para_la_unica_pestana_no_deja_huerfano_el_anterior() {
        let mut m = gestor(1);
        m.create_group_in(0, Idioma::Es);
        let b = m.create_group_in(0, Idioma::Es);
        assert_eq!(ids_de_grupos(&m), [b]);
    }

    #[test]
    fn mover_una_pestana_con_companeras_no_elimina_grupos() {
        let mut m = gestor(3);
        let a = m.create_group(0);
        m.assign_group(1, a);
        let b = m.create_group(2);
        m.assign_group(0, b);
        // Se va al final de su grupo nuevo, que no se mueve.
        assert_eq!(grupos_de_tabs(&m), [Some(a), Some(b), Some(b)]);
        assert_eq!(ids_de_grupos(&m), [a, b]);
    }

    #[test]
    fn asignar_al_mismo_grupo_no_lo_elimina() {
        let mut m = gestor(1);
        let a = m.create_group(0);
        m.assign_group(0, a);
        assert_eq!(grupos_de_tabs(&m), [Some(a)]);
        assert_eq!(ids_de_grupos(&m), [a]);
    }

    #[test]
    fn asignar_a_un_grupo_inexistente_tambien_limpia_grupos_vacios() {
        let mut m = gestor(1);
        m.create_group(0);
        m.assign_group(0, 99);
        assert_eq!(grupos_de_tabs(&m), [Some(99)]);
        assert!(m.groups.is_empty());
    }

    #[test]
    fn asignar_con_indice_fuera_de_rango_no_cambia_nada() {
        let mut m = gestor(1);
        let a = m.create_group(0);
        m.assign_group(9, a);
        assert_eq!(grupos_de_tabs(&m), [Some(a)]);
        assert_eq!(ids_de_grupos(&m), [a]);
    }

    #[test]
    fn desagrupar_borra_los_grupos_sin_pestanas() {
        let mut m = gestor(2);
        let g = m.create_group(0);
        m.assign_group(1, g);
        m.ungroup(0);
        assert_eq!(grupos_de_tabs(&m), [None, Some(g)]);
        assert_eq!(ids_de_grupos(&m), [g]);
        m.ungroup(1);
        assert!(m.groups.is_empty());
    }

    #[test]
    fn el_orden_de_las_pestanas_es_el_de_la_columna() {
        let mut m = gestor(5);
        m.active = 2;
        let activa = m.tabs[2].id;
        let g = m.create_group_in(3, Idioma::Es);
        // La primera entra al final del grupo, que no se mueve de sitio.
        m.assign_group(0, g);
        assert_eq!(grupos_de_tabs(&m), [None, None, Some(g), Some(g), None]);
        assert_eq!(m.tabs[m.active].id, activa);
        // Sacar la primera de tres: se queda delante, el grupo sigue junto.
        m.assign_group(4, g);
        let primera = m.tabs[2].id;
        m.ungroup(2);
        assert_eq!(grupos_de_tabs(&m), [None, None, None, Some(g), Some(g)]);
        assert_eq!(m.tabs[2].id, primera);
        // Una sesión guardada con el grupo repartido se junta al cargar.
        m.tabs[0].group = Some(g);
        m.compactar();
        assert_eq!(grupos_de_tabs(&m), [Some(g), Some(g), Some(g), None, None]);
    }

    #[test]
    fn el_teclado_recorre_lo_que_se_ve() {
        let mut m = gestor(5);
        let g = m.create_group_in(1, Idioma::Es);
        m.assign_group(2, g);
        m.active = 0;
        assert_eq!(m.vecina(true), Some(1));
        assert_eq!(m.en_posicion(1), Some(1));
        m.toggle_group(g);
        // Plegado: se salta.
        assert_eq!(m.vecina(true), Some(3));
        assert_eq!(m.vecina(false), Some(4));
        assert_eq!(m.en_posicion(1), Some(3));
        assert_eq!(m.en_posicion(8), Some(4));
        assert_eq!(m.en_posicion(3), None);
        // Desde dentro del grupo plegado se sale a la vecina visible.
        m.active = 2;
        assert_eq!(m.vecina(true), Some(3));
        assert_eq!(m.vecina(false), Some(0));
        // Activarla a propósito despliega su grupo.
        m.mostrar(2);
        assert!(!m.group(g).unwrap().collapsed);
    }

    #[test]
    fn colapsa_y_expande_un_grupo() {
        let mut m = gestor(1);
        let g = m.create_group(0);
        m.toggle_group(g);
        assert!(m.group(g).unwrap().collapsed);
        m.toggle_group(g);
        m.toggle_group(99);
        assert!(!m.group(g).unwrap().collapsed);
    }

    #[test]
    fn deshacer_grupo_suelta_sus_pestanas() {
        let mut m = gestor(3);
        let a = m.create_group(0);
        m.assign_group(1, a);
        let b = m.create_group(2);
        m.delete_group(a);
        assert_eq!(grupos_de_tabs(&m), [None, None, Some(b)]);
        assert_eq!(ids_de_grupos(&m), [b]);
    }

    #[test]
    fn el_nombre_de_grupo_no_se_repite_tras_borrar() {
        let mut m = gestor(3);
        let a = m.create_group_in(0, Idioma::Es);
        m.create_group_in(1, Idioma::Es);
        m.delete_group(a);
        let c = m.create_group_in(2, Idioma::Es);
        assert_eq!(c, 2);
        let nombres: Vec<&str> = m.groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(nombres, ["Grupo 2", "Grupo 1"]);
    }

    fn urls(m: &TabManager) -> Vec<&str> {
        m.tabs.iter().map(|t| t.url.as_str()).collect()
    }

    #[test]
    fn las_fijadas_van_delante_y_el_teclado_sigue_ese_orden() {
        let mut m = gestor(4);
        let g = m.create_group_in(1, Idioma::Es);
        m.active = 0;
        let activa = m.tabs[0].id;
        m.alternar_fijada(3);
        m.alternar_fijada(3);
        // La última en fijarse va al final de las fijadas.
        assert_eq!(
            urls(&m),
            [
                "https://3.com",
                "https://2.com",
                "https://0.com",
                "https://1.com"
            ]
        );
        assert_eq!(m.fijadas(), 2);
        assert_eq!(m.tabs[m.active].id, activa);
        assert_eq!(m.en_posicion(0), Some(0));
        assert_eq!(m.vecina(true), Some(3));
        assert_eq!(m.vecina(false), Some(1));
        // Un grupo plegado no afecta a las fijadas.
        m.toggle_group(g);
        assert_eq!(m.en_posicion(1), Some(1));
        // Al soltarla queda la primera de las no fijadas.
        m.alternar_fijada(0);
        assert_eq!(
            urls(&m),
            [
                "https://2.com",
                "https://3.com",
                "https://0.com",
                "https://1.com"
            ]
        );
        assert_eq!(m.fijadas(), 1);
    }

    #[test]
    fn fijar_saca_del_grupo_y_no_deja_volver_a_entrar() {
        let mut m = gestor(3);
        let g = m.create_group(1);
        m.assign_group(2, g);
        m.alternar_fijada(2);
        assert_eq!(grupos_de_tabs(&m), [None, None, Some(g)]);
        assert!(m.tabs[0].pinned);
        m.assign_group(0, g);
        m.create_group(0);
        assert_eq!(m.tabs[0].group, None);
        assert_eq!(ids_de_grupos(&m), [g]);
        // Fijar la única de un grupo lo borra.
        m.alternar_fijada(2);
        assert!(m.groups.is_empty());
    }

    #[test]
    fn una_privada_no_se_fija() {
        let mut m = gestor(2);
        m.tabs[1].private = true;
        m.alternar_fijada(1);
        m.alternar_fijada(9);
        assert!(!m.tabs[1].pinned);
        assert_eq!(m.fijadas(), 0);
    }

    #[test]
    fn instantanea_excluye_las_pestanas_de_incognito() {
        let mut m = gestor(3);
        let g = m.create_group(2);
        m.tabs[1].private = true;
        assert_eq!(
            m.snapshot(),
            [
                (
                    "https://0.com".to_owned(),
                    "T0".to_owned(),
                    None,
                    false,
                    None
                ),
                (
                    "https://2.com".to_owned(),
                    "T2".to_owned(),
                    Some(g),
                    false,
                    None
                ),
            ]
        );
    }

    #[test]
    fn un_grupo_solo_de_incognito_no_se_guarda() {
        let mut m = gestor(3);
        m.tabs[0].private = true;
        m.create_group(0);
        let mixto = m.create_group(1);
        m.tabs[2].private = true;
        m.assign_group(2, mixto);
        let ids: Vec<u32> = m.groups_de_sesion().iter().map(|g| g.id).collect();
        assert_eq!(ids, [mixto]);
    }

    #[test]
    fn indice_activo_de_la_instantanea_descuenta_incognito() {
        let mut m = gestor(3);
        m.tabs[0].private = true;
        m.active = 2;
        assert_eq!(m.active_snapshot_index(), 1);
        m.active = 0;
        assert_eq!(m.active_snapshot_index(), 0);
        assert_eq!(TabManager::default().active_snapshot_index(), 0);
    }

    #[test]
    fn restaurar_grupos_ajusta_el_contador_de_ids() {
        let mut origen = gestor(2);
        origen.create_group(0);
        let b = origen.create_group(1);
        origen.toggle_group(b);
        origen.delete_group(0);

        let mut m = gestor(1);
        m.restore_groups(origen.groups_snapshot());
        assert_eq!(ids_de_grupos(&m), [b]);
        assert!(m.group(b).unwrap().collapsed);
        assert_eq!(m.create_group(0), b + 1);
    }

    #[test]
    fn al_cerrar_la_pestana_de_una_descarga_vuelve_la_que_la_abrio() {
        let mut m = gestor(3);
        let (opener, popup) = (m.tabs[0].id, m.tabs[1].id);
        m.tabs[1].opener = Some(opener);
        m.active = 1;
        assert_eq!(m.prepare_self_close(popup), Some(1));
        assert_eq!(m.active, 0);
        // Si no estaba activa, la activa no cambia.
        m.active = 2;
        assert_eq!(m.prepare_self_close(popup), Some(1));
        assert_eq!(m.active, 2);
        assert_eq!(m.prepare_self_close(u64::MAX), None);
    }

    #[test]
    fn window_close_solo_cierra_las_que_abrio_otra_pagina() {
        let mut m = gestor(3);
        let (abridora, emergente) = (m.tabs[1].id, m.tabs[2].id);
        m.tabs[2].opener = Some(abridora);
        m.active = 2;
        assert_eq!(m.prepare_script_close(abridora), None);
        assert_eq!(m.prepare_script_close(u64::MAX), None);
        assert_eq!(m.active, 2);
        assert_eq!(m.prepare_script_close(emergente), Some(2));
        assert_eq!(m.active, 1);
        // Sin la abridora se sigue pudiendo cerrar.
        m.tabs.remove(1);
        assert_eq!(m.prepare_script_close(emergente), Some(1));
    }

    #[test]
    fn el_titulo_de_las_paginas_internas_sigue_al_idioma() {
        let guardada = Tab::restored(motor::NEWTAB_URL, "Nueva pestaña");
        assert_eq!(guardada.titulo_visible(Idioma::En), "New tab");
        let privada = Tab::restored(motor::PRIVATE_NEWTAB_URL, "");
        assert_eq!(privada.titulo_visible(Idioma::Es), "Navegación privada");
        assert_eq!(privada.titulo_visible(Idioma::En), "Private browsing");
        let web = Tab::restored("https://a.es/", "Nueva pestaña");
        assert_eq!(web.titulo_visible(Idioma::En), "Nueva pestaña");
        let sin_titulo = Tab::restored("https://a.es/", " ");
        assert_eq!(sin_titulo.titulo_visible(Idioma::En), "https://a.es/");
        assert_eq!(Tab::restored("", "").titulo_visible(Idioma::En), "New tab");
    }

    #[test]
    fn volver_a_la_nueva_pestana_se_reconoce_por_el_titulo() {
        let casos = [
            (
                "about:blank",
                "Nueva pestaña",
                false,
                Some(motor::NEWTAB_URL),
            ),
            ("about:blank", "New tab", false, Some(motor::NEWTAB_URL)),
            // Lo que da WebView2 al volver atrás.
            ("", "Nueva pestaña", false, Some(motor::NEWTAB_URL)),
            ("", "", false, None),
            (
                "about:blank",
                "Private browsing",
                true,
                Some(motor::PRIVATE_NEWTAB_URL),
            ),
            // Carga sin empezar o página en blanco: se conserva la dirección.
            ("about:blank", "", false, None),
            ("https://a.es/", "Nueva pestaña", false, None),
        ];
        for (fuente, titulo, privada, esperada) in casos {
            assert_eq!(interna_en_blanco(fuente, titulo, privada), esperada);
        }
    }

    #[test]
    fn activar_crea_la_vista_una_vez_y_solo_deja_visible_la_activa() {
        let (motor, ab) = (MotorFalso::default(), Adblock::sin_listas());
        let mut m = gestor(2);
        let (a, b) = (m.tabs[0].id, m.tabs[1].id);
        m.activate(0, &motor, Zona::default(), &ab);
        m.activate(1, &motor, Zona::default(), &ab);
        m.activate(0, &motor, Zona::default(), &ab);
        assert_eq!(m.tabs[0].motor, TipoMotor::Servo);
        assert_eq!(
            *motor.registro.borrow(),
            [
                format!("{a}:crear https://0.com"),
                format!("{a}:ver"),
                format!("{b}:crear https://1.com"),
                format!("{a}:ocultar"),
                format!("{b}:ver"),
                format!("{a}:ver"),
                format!("{b}:ocultar"),
            ]
        );
    }

    #[test]
    fn sin_suspension_la_pestana_no_se_marca_dormida() {
        let ab = Adblock::sin_listas();
        for suspende in [false, true] {
            let motor = MotorFalso {
                suspende,
                ..Default::default()
            };
            let mut m = gestor(2);
            m.load_all(&motor, Zona::default(), &ab);
            m.suspend_tab(1);
            assert_eq!(m.tabs[1].suspended, suspende);
            m.resume_tab(1);
            assert_eq!(m.tick_suspend(Duration::ZERO), usize::from(suspende));
        }
    }

    #[test]
    fn el_altavoz_marca_la_silenciada_aunque_no_suene() {
        let mut m = gestor(1);
        assert_eq!(m.tabs[0].sonido(), Sonido::Ninguno);
        m.tabs[0].sonando.store(true, Ordering::Relaxed);
        assert_eq!(m.tabs[0].sonido(), Sonido::Sonando);
        m.alternar_silencio(0);
        m.alternar_silencio(9);
        assert_eq!(m.tabs[0].sonido(), Sonido::Silenciada);
        m.tabs[0].sonando.store(false, Ordering::Relaxed);
        assert_eq!(m.tabs[0].sonido(), Sonido::Silenciada);
        m.alternar_silencio(0);
        assert_eq!(m.tabs[0].sonido(), Sonido::Ninguno);
    }

    #[test]
    fn el_silencio_se_repone_al_reanudar_y_al_recrear_la_vista() {
        let ab = Adblock::sin_listas();
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = gestor(2);
        let b = m.tabs[1].id;
        // Sin vista todavía: se aplica al crearla.
        m.alternar_silencio(1);
        m.load_all(&motor, Zona::default(), &ab);
        let de_b = || {
            let registro = motor.registro.borrow();
            let propias = registro.iter().filter_map(|r| {
                r.strip_prefix(&format!("{b}:"))
                    .filter(|o| *o != "ocultar" && *o != "ver")
                    .map(str::to_owned)
            });
            propias.collect::<Vec<_>>()
        };
        assert_eq!(de_b(), ["crear https://1.com", "silenciada"]);
        motor.registro.borrow_mut().clear();
        m.suspend_tab(1);
        m.resume_tab(1);
        m.suspend_tab(1);
        m.activate(1, &motor, Zona::default(), &ab);
        let repuesta = ["suspender", "reanudar", "silenciar true"];
        assert_eq!(de_b(), [repuesta, repuesta].concat());
        // Descartada la vista (caída del renderer o del motor) y recreada.
        motor.registro.borrow_mut().clear();
        m.tabs[1].sonando.store(true, Ordering::Relaxed);
        m.drop_webview(1);
        assert!(!m.tabs[1].sonando.load(Ordering::Relaxed));
        m.activate(1, &motor, Zona::default(), &ab);
        assert_eq!(de_b(), ["cerrar", "crear https://1.com", "silenciada"]);
    }

    /// Dos pestañas cargadas, la 1 en segundo plano y sin usar desde hace una hora.
    fn con_una_en_segundo_plano(motor: &MotorFalso) -> TabManager {
        let mut m = gestor(2);
        m.load_all(motor, Zona::default(), &Adblock::sin_listas());
        m.tabs[1].last_active -= Duration::from_secs(3600);
        m
    }

    #[test]
    fn la_suspension_salta_la_que_suena_y_cuenta_el_plazo_desde_que_calla() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = con_una_en_segundo_plano(&motor);
        let plazo = Duration::from_secs(60);
        m.tabs[1].sonando.store(true, Ordering::Relaxed);
        assert_eq!(m.tick_suspend(plazo), 0);
        assert_eq!(m.tick_suspend(Duration::ZERO), 0);
        // Acaba la canción: el plazo empieza ahora, no hace una hora.
        m.tabs[1].sonando.store(false, Ordering::Relaxed);
        assert_eq!(m.tick_suspend(plazo), 0);
        assert_eq!(m.tick_suspend(plazo), 0);
        m.tabs[1].last_active -= plazo;
        assert_eq!(m.tick_suspend(plazo), 1);
    }

    #[test]
    fn una_silenciada_se_suspende_aunque_suene_y_a_mano_cualquiera() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = con_una_en_segundo_plano(&motor);
        m.tabs[1].sonando.store(true, Ordering::Relaxed);
        m.alternar_silencio(1);
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 1);
        let mut m = con_una_en_segundo_plano(&motor);
        m.tabs[1].sonando.store(true, Ordering::Relaxed);
        m.suspend_tab(1);
        assert!(m.tabs[1].suspended);
    }

    #[test]
    fn callar_estando_activa_tambien_reinicia_el_plazo() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = con_una_en_segundo_plano(&motor);
        m.active = 1;
        m.tabs[1].sonando.store(true, Ordering::Relaxed);
        m.tick_suspend(Duration::from_secs(60));
        m.tabs[1].sonando.store(false, Ordering::Relaxed);
        m.tick_suspend(Duration::from_secs(60));
        m.active = 0;
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 0);
    }

    /// Tres pestañas cargadas y sin usar desde hace una hora; la 2 es una
    /// emergente de la 1 y la activa es la 0.
    fn con_una_emergente(motor: &MotorFalso) -> TabManager {
        let mut m = gestor(3);
        m.tabs[2].opener = Some(m.tabs[1].id);
        m.load_all(motor, Zona::default(), &Adblock::sin_listas());
        for tab in &mut m.tabs[1..] {
            tab.last_active -= Duration::from_secs(3600);
        }
        m
    }

    #[test]
    fn ni_la_emergente_ni_su_abridora_se_suspenden_solas() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = con_una_emergente(&motor);
        assert_eq!(m.tick_suspend(Duration::ZERO), 0);
        // Cerrada la emergente, el plazo de la abridora empieza ahora.
        let plazo = Duration::from_secs(60);
        m.close(2, &motor, Zona::default(), "", &Adblock::sin_listas());
        assert_eq!(m.tick_suspend(plazo), 0);
        m.tabs[1].last_active -= plazo;
        assert_eq!(m.tick_suspend(plazo), 1);
    }

    #[test]
    fn sin_window_opener_o_sin_vista_no_hay_nada_que_proteger() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        // Un enlace target=_blank.
        let mut m = con_una_emergente(&motor);
        m.tabs[2].enlazada.store(false, Ordering::Relaxed);
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 2);
        // La emergente se quedó sin vista.
        let mut m = con_una_emergente(&motor);
        m.drop_webview(2);
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 1);
        // Se cerró la abridora.
        let mut m = con_una_emergente(&motor);
        m.close(1, &motor, Zona::default(), "", &Adblock::sin_listas());
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 1);
    }

    #[test]
    fn a_mano_se_suspende_aunque_tenga_una_emergente() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = con_una_emergente(&motor);
        m.suspend_tab(1);
        m.suspend_tab(2);
        assert!(m.tabs[1].suspended && m.tabs[2].suspended);
    }

    #[test]
    fn el_plazo_cuenta_desde_que_se_deja_la_pestana() {
        let ab = Adblock::sin_listas();
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = gestor(2);
        m.load_all(&motor, Zona::default(), &ab);
        let plazo = Duration::from_secs(60);
        // La 0 lleva activa mucho más que el plazo.
        m.tabs[0].last_active -= Duration::from_secs(3600);
        assert_eq!(m.tick_suspend(plazo), 0);
        m.activate(1, &motor, Zona::default(), &ab);
        assert_eq!(m.tick_suspend(plazo), 0);
        assert!(!m.tabs[0].suspended);
        m.tabs[0].last_active -= plazo;
        assert_eq!(m.tick_suspend(plazo), 1);
        assert!(m.tabs[0].suspended);
    }

    #[test]
    fn un_motor_sin_pestanas_privadas_no_crea_la_vista() {
        let (motor, ab) = (MotorFalso::default(), Adblock::sin_listas());
        let mut m = gestor(1);
        m.new_private_tab(&motor, Zona::default(), &ab);
        assert!(m.tabs[1].private);
        assert!(m.tabs[1].live.is_none());
        assert!(motor.registro.borrow().is_empty());
    }

    #[test]
    fn cerrar_una_pestana_cierra_su_vista() {
        let (motor, ab) = (MotorFalso::default(), Adblock::sin_listas());
        let mut m = gestor(2);
        let a = m.tabs[0].id;
        m.load_all(&motor, Zona::default(), &ab);
        motor.registro.borrow_mut().clear();
        m.close(0, &motor, Zona::default(), motor::NEWTAB_URL, &ab);
        assert_eq!(motor.registro.borrow()[0], format!("{a}:cerrar"));
    }

    const CHATGPT: &Asistente = &crate::asistente::ASISTENTES[0];
    const CLAUDE: &Asistente = &crate::asistente::ASISTENTES[1];

    fn abrir_panel(
        m: &mut TabManager,
        motor: &MotorFalso,
        a: &'static Asistente,
        url: Option<&str>,
    ) {
        m.panel_abierto = true;
        let (zona, ab) = (Zona::default(), Adblock::sin_listas());
        m.mostrar_lateral(motor, zona, a, url, a.inicio, &ab);
    }

    fn cerrar_panel(m: &mut TabManager) {
        m.panel_abierto = false;
        m.ocultar_lateral();
    }

    /// Lo que ha recibido la vista del panel, sin las órdenes de visibilidad.
    fn del_panel(m: &TabManager, motor: &MotorFalso) -> Vec<String> {
        let prefijo = format!("{}:", m.lateral.as_ref().unwrap().tab.id);
        let mut registro = motor.registro.borrow_mut();
        let suyas = registro
            .iter()
            .filter_map(|r| r.strip_prefix(&prefijo))
            .filter(|o| *o != "ver" && *o != "ocultar")
            .map(str::to_owned)
            .collect();
        registro.clear();
        suyas
    }

    #[test]
    fn el_panel_no_es_una_pestana_y_conserva_su_pagina() {
        let motor = MotorFalso::default();
        let mut m = gestor(1);
        assert!(m.lateral.is_none());
        abrir_panel(&mut m, &motor, CHATGPT, None);
        assert_eq!(m.tabs.len(), 1);
        assert_eq!(m.snapshot().len(), 1);
        assert_eq!(
            del_panel(&m, &motor),
            ["crear https://chatgpt.com/", "lateral"]
        );
        // Volver a abrirlo no recarga nada; una pregunta sí navega, y otro
        // asistente lleva a su inicio.
        cerrar_panel(&mut m);
        abrir_panel(&mut m, &motor, CHATGPT, None);
        assert!(del_panel(&m, &motor).is_empty());
        abrir_panel(&mut m, &motor, CHATGPT, Some("https://chatgpt.com/?q=a"));
        assert_eq!(del_panel(&m, &motor), ["navegar https://chatgpt.com/?q=a"]);
        abrir_panel(&mut m, &motor, CLAUDE, None);
        assert_eq!(del_panel(&m, &motor), ["navegar https://claude.ai/new"]);
        // Con el motor caído no queda nada.
        m.invalidate_all();
        assert!(m.lateral.is_none() && !m.panel_abierto);
    }

    #[test]
    fn el_panel_cerrado_se_suspende_y_abierto_no() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = gestor(1);
        abrir_panel(&mut m, &motor, CLAUDE, None);
        let dormido = |m: &TabManager| m.lateral.as_ref().unwrap().tab.suspended;
        // Abierto, aunque lo tape Ajustes.
        m.ocultar_lateral();
        assert_eq!(m.tick_suspend(Duration::ZERO), 0);
        cerrar_panel(&mut m);
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 0);
        m.lateral.as_mut().unwrap().tab.last_active -= Duration::from_secs(60);
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 1);
        assert!(dormido(&m));
        motor.registro.borrow_mut().clear();
        abrir_panel(&mut m, &motor, CLAUDE, None);
        assert!(!dormido(&m));
        assert!(del_panel(&m, &motor).contains(&"reanudar".to_owned()));
    }

    #[test]
    fn el_panel_no_impide_que_se_suspendan_las_demas() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let mut m = con_una_en_segundo_plano(&motor);
        abrir_panel(&mut m, &motor, CLAUDE, None);
        assert_eq!(m.tick_suspend(Duration::from_secs(60)), 1);
        assert!(m.tabs[1].suspended);
    }

    #[test]
    fn la_emergente_del_panel_lo_mantiene_despierto_y_vuelve_a_donde_se_estaba() {
        let motor = MotorFalso {
            suspende: true,
            ..Default::default()
        };
        let ab = Adblock::sin_listas();
        let mut m = gestor(3);
        m.load_all(&motor, Zona::default(), &ab);
        m.create_group(0);
        abrir_panel(&mut m, &motor, CLAUDE, None);
        let panel = m.lateral.as_ref().unwrap().tab.id;
        let estaba = m.tabs[0].id;
        let vista = m.new_popup_tab(&motor, Zona::default(), "", &ab, false, panel);
        assert!(vista.is_some());
        // No hereda el grupo de la que se estaba viendo.
        assert_eq!(m.tabs[m.active].group, None);
        let emergente = m.tabs[m.active].id;
        cerrar_panel(&mut m);
        m.activate(0, &motor, Zona::default(), &ab);
        assert_eq!(m.tick_suspend(Duration::ZERO), 2, "solo las otras dos");
        assert!(!m.lateral.as_ref().unwrap().tab.suspended);
        let idx = m.index_of(emergente).unwrap();
        assert!(!m.tabs[idx].suspended);
        m.activate(idx, &motor, Zona::default(), &ab);
        // `window.close()` en la emergente.
        let idx = m.prepare_script_close(emergente).unwrap();
        m.close(idx, &motor, Zona::default(), "", &ab);
        assert_eq!(m.tabs[m.active].id, estaba);
        // La página del panel no puede cerrar pestañas llamándose a sí misma.
        assert_eq!(m.prepare_script_close(panel), None);
    }

    #[test]
    fn restaurar_sin_grupos_empieza_en_cero() {
        let mut m = gestor(1);
        m.create_group(0);
        m.restore_groups(Vec::new());
        assert!(m.groups.is_empty());
        assert_eq!(m.create_group(0), 0);
    }
}
