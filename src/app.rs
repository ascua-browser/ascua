use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::adblock::Adblock;
use crate::asistente::Ajuste;
use crate::diagnostico;
use crate::downloads::{self, Descargas, Motivo};
use crate::esquina::{Esquina, Lado};
use crate::i18n::{self, Texto, t};
use crate::instancias;
use crate::memoria;
use crate::motor::{
    self, Atajo, ErrorMotor, EventoMotor, FalloProceso, Motor, PeticionVentana, TipoFallo,
    TipoMotor, Zona,
};
use crate::peticion::Peticion;
use crate::settings::{EnvOverrides, Key, Settings};
use crate::shell;
use crate::storage::Storage;
use crate::tabs::{self, Destino, TabManager};
use crate::ui::arrastre::{Arrastre, Zonas};
use crate::ui::asistente::{Intencion, Panel};
use crate::ui::buscador::Buscador;
use crate::ui::dibujo;
use crate::ui::disposicion::{self, ModoColumna, UMBRAL_OCULTA, UMBRAL_PLEGADA};
use crate::ui::palette::Paleta;
use crate::ui::theme::{BORDE_PAGINA, FONDO};
use crate::unica::{self, Pedido};
use crate::update::{self, Actualizador};
use crate::util::{
    adaptive_threshold, display_url, memory_load, quality_factor, refrescar_barra, url_from_input,
};

const HOME_URL: &str = motor::NEWTAB_URL;
/// Lo que puede tardar en guardarse un cambio que solo afecta a los títulos.
const ESPERA_TITULOS: Duration = Duration::from_secs(30);

/// Interfaz hija que llena un rectángulo de la disposición, sin salirse.
fn region(ui: &mut egui::Ui, rect: egui::Rect) -> egui::Ui {
    let mut hijo = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    hijo.set_clip_rect(rect.intersect(ui.clip_rect()));
    hijo
}

#[derive(Default)]
pub(crate) struct AscuaApp {
    pub(crate) initialized: bool,
    pub(crate) icons_loaded: bool,
    /// Franja superior como barra de título, con botones de ventana propios.
    pub(crate) custom_titlebar: bool,
    pub(crate) motor: Option<Box<dyn Motor>>,
    pub(crate) storage: Option<Storage>,
    pub(crate) adblock: Option<Arc<Adblock>>,
    pub(crate) tabs: TabManager,
    pub(crate) url_input: String,
    pub(crate) bar_has_focus: bool,
    pub(crate) focus_bar_next_frame: bool,
    pub(crate) suggestions: Vec<(String, String)>,
    pub(crate) suggestions_open: bool,
    pub(crate) suggestion_selected: Option<usize>,
    pub(crate) show_history: bool,
    pub(crate) history_query: String,
    /// En el próximo frame: poner el foco en la búsqueda del historial.
    pub(crate) history_focus: bool,
    /// Carpetas de marcadores cerradas en el panel.
    pub(crate) carpetas_plegadas: HashSet<i64>,
    /// Marcador que está eligiendo carpeta de destino.
    pub(crate) moviendo_marcador: Option<i64>,
    /// Sección de ajustes resaltada y la que hay que llevar a la vista.
    pub(crate) seccion_ajustes: usize,
    pub(crate) ir_a_seccion: Option<usize>,
    pub(crate) show_bookmarks: bool,
    pub(crate) adding_folder: bool,
    pub(crate) folder_name_buf: String,
    pub(crate) editing_folder: Option<i64>,
    pub(crate) scroll_to_active: bool,
    pub(crate) editing_group: Option<u32>,
    pub(crate) group_name_buf: String,
    pub(crate) logo_textura: Option<egui::TextureHandle>,
    pub(crate) favicon_seq: u64,
    pub(crate) tab_menu: Option<usize>,
    pub(crate) group_menu: Option<u32>,
    /// Fila de la columna a la que acompaña el menú contextual.
    pub(crate) ancla_menu: Option<egui::Rect>,
    pub(crate) show_menu: bool,
    pub(crate) show_site_info: bool,
    pub(crate) show_settings: bool,
    pub(crate) show_downloads: bool,
    /// Lista de descargas (downloads.rs).
    pub(crate) descargas: Descargas,
    /// Carpeta Descargas del usuario según Windows.
    pub(crate) carpeta_usuario: PathBuf,
    /// `ASCUA_DEBUG_DOWNLOAD_DIR`, leída al arrancar.
    pub(crate) carpeta_depuracion: Option<String>,
    /// El navegador predeterminado es otro: se ofrece abrir la página en él.
    pub(crate) navegador_externo: bool,
    /// Paleta de comandos (ui/palette.rs).
    pub(crate) paleta: Paleta,
    /// Actualizaciones (update.rs).
    pub(crate) actualizador: Actualizador,
    /// `ASCUA_DEBUG_UPDATE`: estado que se pinta en lugar del real.
    pub(crate) actualizacion_fingida: Option<update::Estado>,
    /// Se pidió reiniciar para actualizar con otro Ascua abierto: hasta que
    /// se confirme o se cancele, se pregunta sobre la página.
    pub(crate) confirmar_reinicio: bool,
    /// Ajustes guardados por el usuario.
    pub(crate) settings: Settings,
    /// Variables de entorno que pisan ajustes, leídas al arrancar.
    pub(crate) env: EnvOverrides,
    /// Límite de procesos con el que arrancó (cambiarlo exige reiniciar).
    pub(crate) renderer_limit: String,
    pub(crate) perm_remember: bool,
    pub(crate) hover_hint: String,
    pub(crate) suspend_after: Duration,
    pub(crate) adaptive: bool,
    pub(crate) adaptive_quality: bool,
    pub(crate) last_mem_check: Option<Instant>,
    pub(crate) mem_load: u32,
    /// Última medida de la memoria de Ascua y cuándo se hizo (memoria.rs).
    pub(crate) muestra_memoria: Option<(Instant, Option<u64>)>,
    pub(crate) current_threshold: Duration,
    pub(crate) current_scale: f64,
    pub(crate) last_session_snapshot: String,
    /// Títulos de la última sesión guardada y cuándo se guardó.
    pub(crate) titulos_guardados: String,
    pub(crate) ultimo_guardado: Option<Instant>,
    pub(crate) last_window_title: String,
    pub(crate) init_error: Option<String>,
    pub(crate) hwnd: Option<HWND>,
    /// Aviso transitorio en la barra de direcciones (popup bloqueado, crash, etc.),
    /// con la hora en que se mostró para que se borre solo tras unos segundos.
    pub(crate) notice: Option<(String, Instant)>,
    /// Buscador de pestañas de la columna (ui/buscador.rs).
    pub(crate) filtro: Buscador,
    /// Pestaña que se está arrastrando en la columna (ui/arrastre.rs).
    pub(crate) arrastre: Option<Arrastre>,
    /// Lo pintado en la columna este cuadro, donde se puede soltar.
    pub(crate) zonas: Zonas,
    /// Lista de pestañas de la ventana estrecha, en el área de la página.
    pub(crate) lista_abierta: bool,
    /// `ASCUA_DEBUG_COLUMN`: pisa el ajuste de plegado hasta que se cambie.
    pub(crate) columna_forzada: Option<bool>,
    /// Ancho de la ventana en el último cuadro, en píxeles lógicos.
    pub(crate) ancho_ventana: f32,
    /// Dónde quedó la barra de direcciones (para alinear las sugerencias).
    pub(crate) barra_rect: Option<egui::Rect>,
    /// Máscaras que redondean las esquinas: la izquierda de la página, su
    /// derecha y la del panel del asistente (estas dos, solo con el panel).
    pub(crate) esquinas: [Esquina; 3],
    /// Lo que piden otras instancias con este perfil (unica.rs).
    pub(crate) unica: Option<unica::Primera>,
    /// Dirección que llegó en la línea de órdenes.
    pub(crate) al_arrancar: Option<String>,
    /// Panel del asistente (ui/asistente.rs).
    pub(crate) panel: Panel,
}

impl eframe::App for AscuaApp {
    /// Color de fondo opaco (el de la franja y la columna): evita que la ventana se
    /// transparente al escritorio donde no dibuja egui (área del WebView).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [
            FONDO.r() as f32 / 255.0,
            FONDO.g() as f32 / 255.0,
            FONDO.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // El contenido de la página cambia sin producir eventos egui: refrescar solo.
        ui.ctx().request_repaint_after(Duration::from_millis(250));

        // Diagnóstico (watchdog en diagnostico.rs): fases del frame.
        //  1 init · 2 favicons · 3 memoria · 4 tick_suspend · 5 drenar eventos
        //  6 atajos · 7 columna · 8 franja · 9 bandas sobre la página
        //  11 overlay · 12 apply_actions · 13 bounds/visibilidad · 14 sync · 15 persistir
        //  20-23 dentro del motor (crear controller, hooks, navegar, TrySuspend)
        let depth = diagnostico::FRAME_DEPTH.fetch_add(1, Ordering::Relaxed) + 1;
        if depth > 1 {
            diagnostico::log(&format!(
                "REENTRADA de frame: profundidad={depth} fase_previa={}",
                diagnostico::FRAME_PHASE.load(Ordering::Relaxed)
            ));
        }
        self.ui_inner(ui, frame);
        diagnostico::FRAME_DEPTH.fetch_sub(1, Ordering::Relaxed);
        if depth == 1 {
            diagnostico::frame_done();
        }
    }

    /// Cerrar Ascua con descargas en curso las cancela y quedan como
    /// interrumpidas. Es deliberado: el navegador no sigue en segundo plano y
    /// no se pide confirmación al cerrar.
    fn on_exit(&mut self) {
        // Lo que se completó desde el último frame cuenta como completado.
        let mut solo_descarga = Vec::new();
        for evento in self.motor.as_ref().map(|m| m.eventos()).unwrap_or_default() {
            match evento {
                EventoMotor::Descarga(e) => {
                    self.descargas.aplicar(e, self.storage.as_ref());
                }
                EventoMotor::PestanaSoloDescarga(id) => solo_descarga.push(id),
                EventoMotor::VentanaNueva(_)
                | EventoMotor::CierrePedido(_)
                | EventoMotor::FalloProceso(_) => {}
            }
        }
        self.descargas
            .interrumpir_activas(downloads::MOTIVO_CIERRE, self.storage.as_ref());
        // Sin esperar a otro frame: que la sesión no guarde la URL de una
        // descarga como si fuera una pestaña.
        for id in solo_descarga {
            if let Some(i) = self.tabs.prepare_self_close(id) {
                self.tabs.tabs.remove(i);
                if i < self.tabs.active {
                    self.tabs.active -= 1;
                }
            }
        }
        self.guardar_sesion_ya();
        if let Some(motor) = &self.motor {
            motor.cancelar_todas_las_descargas();
        }
        self.esquinas.iter_mut().for_each(Esquina::destruir);
    }
}

impl AscuaApp {
    fn ui_inner(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        diagnostico::phase(1);
        if !self.initialized {
            self.init(frame);
            self.actualizador = Actualizador::iniciar(
                ui.ctx().clone(),
                self.env.auto_update(&self.settings),
                self.env.sin_actualizaciones(),
            );
            // Depuración: ASCUA_DEBUG_SCALE=1.25 pinta la interfaz a esa escala
            // sin tocar la de Windows (la página sigue con la del sistema).
            if let Some(escala) = std::env::var("ASCUA_DEBUG_SCALE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|e| (0.5..=4.0).contains(e))
            {
                ui.ctx().set_pixels_per_point(escala);
            }
            // Depuración: ASCUA_DEBUG_MAXIMIZED=1 maximiza al arrancar, por la
            // misma vía que el botón (pedirlo al crear la ventana la deja con el
            // tamaño inicial).
            if std::env::var("ASCUA_DEBUG_MAXIMIZED").is_ok_and(|v| v == "1") {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }

        diagnostico::phase(2);
        self.decode_favicons(ui.ctx());
        diagnostico::phase(3);
        // Umbral de suspensión adaptativo: se recalcula ~1/s desde la presión de RAM.
        let due = self
            .last_mem_check
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
        if due {
            self.last_mem_check = Some(Instant::now());
            self.mem_load = memory_load();
            self.current_threshold = if self.adaptive {
                adaptive_threshold(self.suspend_after, self.mem_load)
            } else {
                self.suspend_after
            };
            // Escala de rasterización adaptativa (calidad↔RAM de GPU).
            if self.adaptive_quality {
                let ppp = ui.ctx().pixels_per_point() as f64;
                let target = ppp * quality_factor(self.mem_load);
                if (target - self.current_scale).abs() > 0.01 {
                    self.current_scale = target;
                    self.tabs.set_rasterization_scale(target);
                }
            } else if self.current_scale != 0.0 {
                // Se acaba de desactivar: volver a la escala nítida.
                self.current_scale = 0.0;
                self.tabs
                    .set_rasterization_scale(ui.ctx().pixels_per_point() as f64);
            }
        }
        diagnostico::phase(4);
        if self.current_threshold.as_secs() > 0 {
            self.tabs.tick_suspend(self.current_threshold);
        }

        let mut pending: Vec<Action> = Vec::new();
        self.hover_hint.clear();
        diagnostico::phase(5);
        self.drain_accels(&mut pending);
        self.drain_engine_events(&mut pending);
        self.drain_pedidos(&mut pending);
        diagnostico::phase(6);
        self.collect_shortcuts(ui, &mut pending);
        // Geometría con lo que hay abierto al empezar el cuadro.
        let ventana = ui.max_rect().size();
        self.ancho_ventana = ventana.x;
        let plegada = self.columna_plegada();
        let geometria = disposicion::calcular(ventana, plegada, self.estado_disposicion());
        if geometria.columna.is_some() {
            self.lista_abierta = false;
        }
        if std::mem::take(&mut self.panel.abrir_al_medir) {
            // Con `ajustes+asistente`, Ajustes se queda delante del panel.
            let ajustes = self.show_settings;
            self.pedir_asistente(Intencion::Abrir, &mut pending);
            self.show_settings |= ajustes;
        }
        // La columna y el panel antes que la franja: su ayuda se escribe en la
        // barra.
        diagnostico::phase(7);
        if let Some(rect) = geometria.columna {
            let mut hijo = region(ui, rect);
            let plegada = geometria.modo == ModoColumna::Plegada;
            self.draw_column(&mut hijo, plegada, false, &mut pending);
        }
        diagnostico::phase(8);
        self.draw_strip(
            &mut region(ui, geometria.franja),
            geometria.modo,
            geometria.asistente,
            &mut pending,
        );

        diagnostico::phase(9);
        let mut centro = region(ui, geometria.pagina);
        self.draw_permission_prompt(&mut centro);
        self.draw_aviso_reinicio(&mut centro);
        self.draw_suggestions(&mut centro, &mut pending);
        if let Some(err) = &self.init_error {
            centro.colored_label(egui::Color32::RED, err);
        }

        // Lo que se haya pulsado este cuadro puede cambiar lo que se ve.
        let ahora = disposicion::calcular(ventana, plegada, self.estado_disposicion());
        if ahora.modo != geometria.modo {
            ui.ctx().request_repaint();
        }
        let visible = ahora.pagina_visible;
        // Lo que sustituye a la página se dibuja en su área con el WebView
        // oculto: así nada lo tapa y la franja y la columna siguen operativas.
        if self.estado_disposicion().sustituye_pagina {
            diagnostico::phase(11);
            self.draw_overlay(&mut centro, &mut pending);
        }

        // Área restante = ventana hija de la vista, en píxeles físicos.
        let content = centro.available_rect_before_wrap();
        if geometria.columna.is_none() && ahora.columna_en_pagina {
            let mut hijo = region(&mut centro, content);
            self.draw_column(&mut hijo, false, true, &mut pending);
        }
        let ppp = ui.ctx().pixels_per_point();
        let bounds = zona(content, ppp);

        let con_panel = geometria.asistente.is_some();
        if !ahora.columna_en_pagina {
            dibujo::borde_pagina(ui.painter(), bounds, ppp, con_panel);
        }

        diagnostico::phase(12);
        self.apply_actions(pending, bounds);

        diagnostico::phase(13);
        self.tabs.set_bounds_active(bounds);
        self.tabs.set_active_visible(visible);

        // Con lo que han dejado abierto las acciones de este cuadro.
        let final_ = disposicion::calcular(ventana, plegada, self.estado_disposicion());
        if final_.asistente != geometria.asistente {
            ui.ctx().request_repaint();
        }
        self.sincronizar_asistente(final_.asistente, ppp);
        let panel = final_.asistente.map(|r| zona(r, ppp));
        if let Some(panel) = panel {
            dibujo::borde_pagina(ui.painter(), panel, ppp, false);
        }

        // Las máscaras, después de las vistas: así quedan encima.
        if let Some(hwnd) = self.hwnd {
            let con_vista = self.tabs.active_tab().is_some_and(|t| t.live.is_some());
            let pagina = visible && con_vista;
            let lateral = panel.filter(|_| self.tabs.vista_lateral().is_some());
            let puestas = [
                ((bounds.izquierda, bounds.arriba), Lado::Izquierda, pagina),
                (
                    (bounds.derecha, bounds.arriba),
                    Lado::Derecha,
                    pagina && con_panel,
                ),
                (
                    lateral.map_or((0, 0), |z| (z.izquierda, z.arriba)),
                    Lado::Izquierda,
                    lateral.is_some(),
                ),
            ];
            for (esquina, (vertice, lado, visible)) in self.esquinas.iter_mut().zip(puestas) {
                esquina.colocar(hwnd, vertice, lado, ppp, (FONDO, BORDE_PAGINA), visible);
            }
        }

        diagnostico::phase(14);
        self.sync_engine_state(ui.ctx());
        diagnostico::phase(15);
        self.persist_session_if_changed();
    }
}

/// Un rectángulo de egui en píxeles físicos, como lo pide el motor.
pub(crate) fn zona(r: egui::Rect, escala: f32) -> Zona {
    let px = |v: f32| (v * escala).round() as i32;
    Zona {
        izquierda: px(r.left()),
        arriba: px(r.top()),
        derecha: px(r.right()),
        abajo: px(r.bottom().max(r.top())),
    }
}

pub(crate) enum Action {
    NewTab,
    NewPrivateTab,
    OpenInDefaultBrowser,
    CloseTab(usize),
    ActivateTab(usize),
    Navigate,
    NavigateTo(String),
    Back,
    Forward,
    Reload,
    NewGroup(usize),
    AddToGroup(usize, u32),
    UngroupTab(usize),
    ToggleGroup(u32),
    DeleteGroup(u32),
    RecolorGroup(u32, [u8; 3]),
    RenameGroup(u32, String),
    /// Fijar o desfijar.
    TogglePin(usize),
    /// Silenciar o quitar el silencio.
    ToggleMute(usize),
    BeginRenameGroup(u32),
    ToggleBookmark,
    AddFolder(String),
    DeleteFolder(i64),
    RenameFolder(i64, String),
    MoveBookmark(i64, Option<i64>),
    DeleteBookmark(i64),
    SuspendTab(usize),
    ResumeTab(usize),
    OpenTabMenu(usize),
    OpenGroupMenu(u32),
    OpenPopup(PeticionVentana),
    ProcessFailed(FalloProceso),
    /// Pestaña (por id) que solo sirvió para iniciar una descarga.
    CloseDownloadTab(u64),
    /// La página ha llamado a `window.close()`.
    CloseScriptTab(u64),
    /// Devolver el teclado a la página.
    FocusPage,
    /// Soltar en la columna la pestaña (por id) que se arrastraba.
    MoveTab(u64, Destino),
    /// Lo que pidió otra instancia con este perfil.
    Externa(Pedido),
    /// Pestaña nueva con esa dirección y el teclado en ella.
    AbrirPestana(String),
}

impl AscuaApp {
    /// Memoria que usa Ascua, en bytes. Se mide solo cuando alguien la pide
    /// (menú abierto o ayuda del logo) y como mucho cada 2 s.
    pub(crate) fn memoria_usada(&mut self) -> Option<u64> {
        let caducada = self
            .muestra_memoria
            .is_none_or(|(t, _)| t.elapsed() >= Duration::from_secs(2));
        if caducada {
            let bytes = self
                .motor
                .as_ref()
                .and_then(|m| m.ids_de_procesos())
                .and_then(|ids| memoria::usada(&ids));
            self.muestra_memoria = Some((Instant::now(), bytes));
        }
        self.muestra_memoria.and_then(|(_, bytes)| bytes)
    }

    fn init(&mut self, frame: &eframe::Frame) {
        self.initialized = true;
        diagnostico::start_watchdog();
        diagnostico::log("arranque");
        self.hwnd = hwnd_from(frame);
        let Some(hwnd) = self.hwnd else {
            self.init_error = Some(t(Texto::SinHwnd).to_owned());
            return;
        };
        match Storage::new() {
            Ok(s) => self.storage = Some(s),
            Err(e) => {
                self.init_error = Some(i18n::fallo_sqlite(i18n::idioma(), &e.to_string()));
            }
        }
        // Cada ajuste: variable de entorno si está definida, si no lo guardado,
        // si no el valor por defecto (ver settings.rs).
        self.settings = self
            .storage
            .as_ref()
            .map(Settings::load)
            .unwrap_or_default();
        self.env = EnvOverrides::read();
        self.renderer_limit = self.env.renderer_limit(&self.settings);
        let whitelist = self
            .storage
            .as_ref()
            .map(|s| s.load_adblock_whitelist())
            .unwrap_or_default();
        self.adblock = Some(Adblock::new(
            whitelist,
            self.env.update_filter_lists(&self.settings),
        ));
        self.apply_settings();
        if let Some(storage) = &self.storage {
            self.descargas = Descargas::cargar(storage);
        }
        self.carpeta_usuario = shell::carpeta_descargas_usuario();
        self.carpeta_depuracion = std::env::var(downloads::ENV_DEBUG_DOWNLOAD_DIR)
            .ok()
            .filter(|v| !v.is_empty());
        if let Some(dir) = &self.carpeta_depuracion {
            let _ = std::fs::create_dir_all(dir);
        }
        // Depuración: ASCUA_DEBUG_UPDATE=al-dia pinta ese estado en el menú y en
        // Ajustes, para las capturas; el actualizador no se entera.
        self.actualizacion_fingida = std::env::var("ASCUA_DEBUG_UPDATE")
            .ok()
            .and_then(|v| update::estado_de_depuracion(&v));
        self.navegador_externo = !shell::es_ascua_el_predeterminado();
        // Depuración: ASCUA_DEBUG_ASSISTANT=chatgpt|claude|grok|none pisa el
        // ajuste sin guardarlo (vacía: sin elegir), y
        // ASCUA_DEBUG_ASSISTANT_URL carga esa página en lugar de la suya.
        self.panel.forzado = std::env::var_os("ASCUA_DEBUG_ASSISTANT")
            .and_then(|v| v.to_str().and_then(Ajuste::desde_id));
        self.panel.url_depuracion = std::env::var("ASCUA_DEBUG_ASSISTANT_URL")
            .ok()
            .filter(|v| !v.is_empty());

        match self.new_motor(hwnd) {
            Ok(motor) => self.motor = Some(motor),
            Err(e) => {
                self.init_error = Some(i18n::fallo_webview(i18n::idioma(), &e.to_string()));
                return;
            }
        }
        // Antes de crear ninguna vista: la nueva pestaña lo enlaza.
        self.aplicar_asistente();

        let (mut restored, active) = self
            .storage
            .as_ref()
            .and_then(|s| s.load_session().ok())
            .unwrap_or_default();
        if let Some(storage) = &self.storage {
            self.tabs.restore_groups(storage.load_groups());
        }
        // Lo de la línea de órdenes va en una pestaña nueva; sin sesión que
        // restaurar, en la única.
        let mut al_arrancar = self.al_arrancar.take();
        if restored.is_empty() {
            let url = al_arrancar.take().unwrap_or_else(|| HOME_URL.to_owned());
            restored = vec![(url, String::new(), None, false, None)];
        }
        for (url, title, group, pinned, favicon) in &restored {
            let mut tab = tabs::Tab::restored(url, title);
            if let Some(png) = favicon.as_ref().filter(|_| *pinned) {
                tab.restaurar_favicon(Arc::clone(png));
            }
            tab.pinned = *pinned;
            tab.group = group.filter(|_| !pinned);
            self.tabs.tabs.push(tab);
        }
        // Las sesiones antiguas podían guardar un grupo repartido.
        self.tabs.active = active.min(restored.len() - 1);
        self.tabs.compactar();
        let active = self.tabs.active;
        // Depuración: ASCUA_DEBUG_URL es la dirección que abre al arrancar la
        // pestaña que quedaría activa (para probar sin teclado). Con
        // ASCUA_DEBUG_PRIVATE=1 se abre en una pestaña privada nueva.
        let mut inicial = active;
        // Depuración: ASCUA_DEBUG_PIN=0,2 fija esas pestañas de la sesión
        // (contadas desde 0) al arrancar. Queda guardado.
        let activa = self.tabs.tabs.get(active).map(|t| t.id);
        for id in self.pestanas_de_depuracion("ASCUA_DEBUG_PIN") {
            if let Some(i) = self.tabs.index_of(id)
                && !self.tabs.tabs[i].pinned
            {
                self.tabs.alternar_fijada(i);
                inicial = activa
                    .and_then(|a| self.tabs.index_of(a))
                    .unwrap_or(inicial);
            }
        }
        // ASCUA_DEBUG_MUTE, igual, las silencia.
        for id in self.pestanas_de_depuracion("ASCUA_DEBUG_MUTE") {
            if let Some(i) = self.tabs.index_of(id) {
                self.tabs.alternar_silencio(i);
            }
        }
        if let Ok(url) = std::env::var("ASCUA_DEBUG_URL")
            && !url.is_empty()
        {
            if std::env::var("ASCUA_DEBUG_PRIVATE").is_ok_and(|v| v == "1") {
                let mut tab = tabs::Tab::restored(&url, "");
                tab.private = true;
                inicial = self.tabs.tabs.len();
                self.tabs.tabs.push(tab);
            } else if let Some(tab) = self.tabs.tabs.get_mut(inicial) {
                tab.url = url;
            }
        }
        if let Some(url) = al_arrancar {
            inicial = self.tabs.tabs.len();
            self.tabs.tabs.push(tabs::Tab::restored(&url, ""));
        }
        let bounds = Zona {
            izquierda: 0,
            arriba: 80,
            derecha: 1200,
            abajo: 800,
        };
        if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
            self.tabs.activate(inicial, motor.as_ref(), bounds, ab);
            // La activa restaurada puede caer fuera de la fila: llevarla a la vista.
            self.scroll_to_active = true;
            // Modo benchmark: cargar todas las pestañas (medir RAM multi-tab real).
            if std::env::var("ASCUA_LOAD_ALL").is_ok() {
                self.tabs.load_all(motor.as_ref(), bounds, ab);
            }
        }
        if let Some(tab) = self.tabs.active_tab() {
            self.url_input = display_url(&tab.url);
        }
        // Depuración: ASCUA_DEBUG_COLUMN=plegada|desplegada pisa el ajuste sin
        // guardarlo.
        self.columna_forzada = match std::env::var("ASCUA_DEBUG_COLUMN").as_deref() {
            Ok("plegada") => Some(true),
            Ok("desplegada") => Some(false),
            _ => None,
        };
        // Depuración: ASCUA_DEBUG_FILTER arranca con ese texto en el buscador
        // de pestañas.
        if let Ok(texto) = std::env::var("ASCUA_DEBUG_FILTER")
            && !texto.is_empty()
        {
            self.filtro.texto = texto;
            self.filtro.enfocar = true;
        }
        // Depuración: ASCUA_DEBUG_DRAG=2@120,300 pinta la pestaña 2 (desde 0) como
        // si se arrastrara con el ratón en ese punto de la ventana, sin soltarla.
        self.arrastre = std::env::var("ASCUA_DEBUG_DRAG")
            .ok()
            .and_then(|v| self.arrastre_de_depuracion(&v));
        // Depuración: ASCUA_DEBUG_OPEN = menu | historial | marcadores | ajustes |
        // info | comandos | descargas | lista (la de la ventana estrecha) |
        // menu-pestana | menu-grupo | nombre-grupo | asistente (el panel, como
        // con su botón) | elegir-asistente | confirmar-actualizacion (el aviso
        // de que hay otra ventana) abre eso una sola vez al arrancar (para
        // revisarlo sin clics). Cualquier otro valor se ignora.
        // ASCUA_DEBUG_QUERY es el texto inicial de la paleta (`comandos`) o de la
        // búsqueda del historial, y con `menu-pestana` el número de la pestaña
        // (desde 0). Con `+` se abren dos a la vez, como `menu+asistente`.
        if let Ok(paneles) = std::env::var("ASCUA_DEBUG_OPEN") {
            paneles.split('+').for_each(|panel| self.open_panel(panel));
        }
    }

    /// Ids de las pestañas que una variable de depuración señala por su número
    /// (desde 0, separados por comas).
    fn pestanas_de_depuracion(&self, variable: &str) -> Vec<u64> {
        std::env::var(variable)
            .unwrap_or_default()
            .split(',')
            .filter_map(|n| n.trim().parse::<usize>().ok())
            .filter_map(|i| self.tabs.tabs.get(i).map(|t| t.id))
            .collect()
    }

    fn arrastre_de_depuracion(&self, valor: &str) -> Option<Arrastre> {
        let (pestana, punto) = valor.split_once('@')?;
        let (x, y) = punto.split_once(',')?;
        let punto = egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?);
        let id = self
            .tabs
            .tabs
            .get(pestana.trim().parse::<usize>().ok()?)?
            .id;
        Some(Arrastre {
            id,
            desde: punto,
            activo: true,
            fijo: Some(punto),
        })
    }

    fn open_panel(&mut self, name: &str) {
        match name {
            "menu" => self.show_menu = true,
            "historial" => {
                self.show_history = true;
                self.history_focus = true;
                self.history_query = std::env::var("ASCUA_DEBUG_QUERY").unwrap_or_default();
            }
            "marcadores" => self.show_bookmarks = true,
            "ajustes" => self.show_settings = true,
            "info" => self.show_site_info = true,
            "descargas" => self.show_downloads = true,
            "asistente" => self.panel.abrir_al_medir = true,
            "elegir-asistente" => self.panel.eligiendo = Some(Intencion::Abrir),
            "lista" => self.lista_abierta = true,
            "confirmar-actualizacion" => self.confirmar_reinicio = true,
            // Con la ventana estrecha, los menús van sobre la lista.
            "menu-pestana" => {
                self.lista_abierta = true;
                let pedida = std::env::var("ASCUA_DEBUG_QUERY")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .filter(|i| *i < self.tabs.tabs.len());
                self.tab_menu = Some(pedida.unwrap_or(self.tabs.active));
            }
            "menu-grupo" => {
                self.lista_abierta = true;
                self.group_menu = self.tabs.groups.first().map(|g| g.id);
            }
            "nombre-grupo" => {
                self.lista_abierta = true;
                if let Some(g) = self.tabs.groups.first() {
                    self.editing_group = Some(g.id);
                    self.group_name_buf = g.name.clone();
                }
            }
            "comandos" => {
                self.open_palette();
                self.paleta.consulta = std::env::var("ASCUA_DEBUG_QUERY").unwrap_or_default();
            }
            _ => {}
        }
    }

    fn new_motor(&self, hwnd: HWND) -> Result<Box<dyn Motor>, ErrorMotor> {
        let template = self.settings.search_template();
        diagnostico::log(&format!("buscador: {template}"));
        let opciones = motor::OpcionesMotor {
            limite_renderizadores: &self.renderer_limit,
            plantilla_busqueda: template,
        };
        let motor = motor::crear(TipoMotor::default(), hwnd, &opciones)?;
        motor.poner_carpeta_descargas(self.carpeta_descargas());
        Ok(motor)
    }

    /// Carpeta en la que se guarda lo que se descargue ahora.
    fn carpeta_descargas(&self) -> PathBuf {
        downloads::carpeta_destino(
            self.carpeta_depuracion.as_deref(),
            &self.settings.download_dir,
            &self.carpeta_usuario,
        )
    }

    /// Aplica en caliente los ajustes vigentes.
    fn apply_settings(&mut self) {
        i18n::fijar(self.env.idioma(&self.settings, &shell::idioma_windows()));
        self.suspend_after = Duration::from_secs(self.env.suspend_secs(&self.settings));
        self.adaptive = self.env.adaptive_suspend(&self.settings);
        self.adaptive_quality = self.env.adaptive_quality(&self.settings);
        // Recalcular el umbral y la escala en el próximo frame.
        self.last_mem_check = None;
        if let Some(ab) = &self.adblock {
            ab.set_youtube_adblock(self.settings.youtube_adblock);
            ab.set_update_lists(self.env.update_filter_lists(&self.settings));
        }
        self.actualizador
            .activar(self.env.auto_update(&self.settings));
        self.aplicar_asistente();
    }

    /// Guarda los ajustes que han cambiado y los aplica.
    pub(crate) fn commit_settings(&mut self, new: Settings, changed: &[Key]) {
        let template_changed = new.search_template() != self.settings.search_template();
        let idioma_anterior = i18n::idioma();
        let asistente_anterior = self.asistente();
        self.settings = new;
        if let Some(storage) = &self.storage {
            let failed = changed
                .iter()
                .filter(|&&key| self.settings.save(storage, key).is_err())
                .count();
            self.apply_settings();
            // El aviso, ya en el idioma que haya quedado.
            if failed > 0 {
                self.set_notice(t(Texto::NoSeGuardoAjuste));
            }
        } else {
            self.apply_settings();
        }
        if changed.contains(&Key::DownloadDir) {
            let carpeta = self.carpeta_descargas();
            if let Some(motor) = &self.motor {
                motor.poner_carpeta_descargas(carpeta.clone());
            }
            self.tabs.update_download_dir(&carpeta);
        }
        if template_changed {
            let template = self.settings.search_template();
            diagnostico::log(&format!("buscador: {template}"));
            if let Some(motor) = &self.motor {
                motor.poner_plantilla_busqueda(template);
            }
        }
        if self.asistente() != asistente_anterior {
            self.tabs.update_assistant_link(self.asistente().elegido());
        }
        let idioma_cambiado = i18n::idioma() != idioma_anterior;
        if template_changed || idioma_cambiado {
            self.tabs
                .update_internal_pages(self.settings.search_template(), i18n::idioma());
        }
    }

    pub(crate) fn toggle_settings(&mut self) {
        let open = !self.show_settings;
        self.close_overlays();
        self.show_settings = open;
        if open {
            self.seccion_ajustes = 0;
            self.foco_propio();
        }
    }

    /// Instala la versión descargada y vuelve a abrir Ascua. El actualizador
    /// cierra todos los Ascua de la instalación, así que con otro abierto antes
    /// se pide confirmación.
    pub(crate) fn reiniciar_para_actualizar(&mut self, ctx: &egui::Context) {
        self.pedir_reinicio(ctx, instancias::hay_otra());
    }

    fn pedir_reinicio(&mut self, ctx: &egui::Context, hay_otra: bool) {
        if hay_otra {
            self.confirmar_reinicio = true;
        } else {
            self.aplicar_actualizacion(ctx);
        }
    }

    /// Se cierra por la vía normal: `on_exit` guarda la sesión e interrumpe las
    /// descargas.
    pub(crate) fn aplicar_actualizacion(&mut self, ctx: &egui::Context) {
        self.confirmar_reinicio = false;
        // Antes de lanzar el instalador, por si el cierre se torciera.
        self.guardar_sesion_ya();
        match self.actualizador.preparar_reinicio() {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                diagnostico::log(&format!("actualizador: {e}"));
                self.set_notice(t(Texto::NoSeActualizo));
            }
        }
    }

    /// Atajos que llegaron desde dentro de la vista.
    fn drain_accels(&mut self, pending: &mut Vec<Action>) {
        let Some(motor) = &self.motor else { return };
        let accels = motor.atajos();
        for accel in accels {
            match accel {
                Atajo::NewTab => pending.push(Action::NewTab),
                Atajo::NewPrivate => pending.push(Action::NewPrivateTab),
                Atajo::CloseTab => pending.push(Action::CloseTab(self.tabs.active)),
                Atajo::NextTab => pending.extend(self.tabs.vecina(true).map(Action::ActivateTab)),
                Atajo::PrevTab => pending.extend(self.tabs.vecina(false).map(Action::ActivateTab)),
                Atajo::FocusBar => self.request_bar_focus(),
                Atajo::History => self.toggle_history(),
                Atajo::Bookmark => pending.push(Action::ToggleBookmark),
                Atajo::Bookmarks => self.toggle_bookmarks(),
                Atajo::Settings => self.toggle_settings(),
                Atajo::Palette => self.toggle_palette(),
                Atajo::Downloads => self.toggle_downloads(),
                Atajo::ToggleColumn => self.alternar_columna(),
                Atajo::ToggleMute => pending.push(Action::ToggleMute(self.tabs.active)),
                Atajo::SearchTabs => self.buscar_pestanas(),
                Atajo::Reload => pending.push(Action::Reload),
                Atajo::Back => pending.push(Action::Back),
                Atajo::Forward => pending.push(Action::Forward),
                Atajo::GotoTab(n) => {
                    pending.extend(self.tabs.en_posicion(n).map(Action::ActivateTab));
                }
                Atajo::Assistant => self.alternar_asistente(pending),
                Atajo::LeavePanel => pending.push(Action::FocusPage),
            }
        }
    }

    /// Eventos del motor que no vienen del teclado: popups pendientes de abrir
    /// como tab, descargas y fallos de proceso (RNF-05).
    fn drain_engine_events(&mut self, pending: &mut Vec<Action>) {
        let Some(motor) = &self.motor else { return };
        // Si muere el motor entero, CADA vista viva avisa por su cuenta; con un
        // aviso basta para recrearlo.
        let mut motor_caido = false;
        for evento in motor.eventos() {
            match evento {
                EventoMotor::VentanaNueva(r) => pending.push(Action::OpenPopup(r)),
                EventoMotor::CierrePedido(tab) => pending.push(Action::CloseScriptTab(tab)),
                EventoMotor::Descarga(e) => {
                    if let Some(aviso) = self.descargas.aplicar(e, self.storage.as_ref()) {
                        self.set_notice(aviso.texto(i18n::idioma()));
                    }
                }
                EventoMotor::PestanaSoloDescarga(tab) => {
                    pending.push(Action::CloseDownloadTab(tab));
                }
                EventoMotor::FalloProceso(e) => {
                    if e.tipo == TipoFallo::MotorCaido {
                        if motor_caido {
                            continue;
                        }
                        motor_caido = true;
                    }
                    pending.push(Action::ProcessFailed(e));
                }
            }
        }
    }

    /// Lo que han mandado otras instancias (unica.rs).
    fn drain_pedidos(&mut self, pending: &mut Vec<Action>) {
        let Some(unica) = &self.unica else { return };
        pending.extend(std::iter::from_fn(|| unica.pedido()).map(Action::Externa));
    }

    /// Abre en una pestaña nueva lo que pidió otra instancia, deja la ventana a
    /// la vista y contesta.
    fn abrir_pedido(&mut self, pedido: Pedido, bounds: Zona) {
        let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) else {
            return;
        };
        let url = match &pedido.peticion {
            Peticion::Nueva => HOME_URL,
            Peticion::Abrir(url) => url,
        };
        self.tabs.nueva_suelta(motor.as_ref(), bounds, url, ab);
        self.filtro.terminar();
        self.scroll_to_active = true;
        self.close_overlays();
        if let Some(hwnd) = self.hwnd {
            unica::traer_al_frente(hwnd);
        }
        if pedido.peticion == Peticion::Nueva {
            self.request_bar_focus();
        }
        let _ = pedido.hecho.send(());
    }

    pub(crate) fn columna_plegada(&self) -> bool {
        self.columna_forzada
            .unwrap_or(self.settings.column_collapsed)
    }

    /// Pliega o despliega la columna y lo recuerda. En una ventana estrecha se
    /// pliega sola, así que no se cambia el ajuste sin que se vea.
    pub(crate) fn alternar_columna(&mut self) {
        if self.ancho_ventana > 0.0 && self.ancho_ventana < UMBRAL_PLEGADA {
            self.set_notice(t(Texto::ColumnaAutomatica));
            return;
        }
        let mut ajustes = self.settings.clone();
        ajustes.column_collapsed = !self.columna_plegada();
        self.columna_forzada = None;
        self.commit_settings(ajustes, &[Key::ColumnCollapsed]);
    }

    /// Muestra un aviso transitorio en la barra de direcciones.
    pub(crate) fn set_notice(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now()));
    }

    /// Devuelve el foco Win32 a nuestra ventana (la vista lo retiene) y
    /// pide foco egui para la barra.
    pub(crate) fn request_bar_focus(&mut self) {
        self.focus_bar_next_frame = true;
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    pub(crate) fn toggle_history(&mut self) {
        let open = !self.show_history;
        self.close_overlays();
        self.show_history = open;
        if open {
            self.history_focus = true;
            self.foco_propio();
        }
    }

    pub(crate) fn toggle_bookmarks(&mut self) {
        let open = !self.show_bookmarks;
        self.close_overlays();
        self.show_bookmarks = open;
        if open {
            self.foco_propio();
        }
    }

    /// Añade o quita el marcador de la página activa.
    fn toggle_current_bookmark(&mut self) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        let (url, title) = (tab.url.clone(), tab.title.clone());
        if url == motor::NEWTAB_URL || !url.starts_with("http") {
            return;
        }
        if let Some(storage) = &self.storage {
            if storage.bookmark_id(&url).is_some() {
                let _ = storage.remove_bookmark_by_url(&url);
            } else {
                let _ = storage.add_bookmark(&url, &title, None);
            }
        }
    }

    fn apply_actions(&mut self, pending: Vec<Action>, bounds: Zona) {
        if self.motor.is_none() {
            return;
        }
        for action in pending {
            match action {
                Action::Externa(pedido) => self.abrir_pedido(pedido, bounds),
                Action::AbrirPestana(url) => {
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
                        self.tabs.new_tab(motor.as_ref(), bounds, &url, ab);
                    }
                    if let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        vista.enfocar();
                    }
                    self.filtro.terminar();
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::NewTab => {
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
                        self.tabs.new_tab(motor.as_ref(), bounds, HOME_URL, ab);
                    }
                    // La recién abierta tiene que verse.
                    self.filtro.terminar();
                    self.focus_bar_next_frame = true;
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::NewPrivateTab => {
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
                        self.tabs.new_private_tab(motor.as_ref(), bounds, ab);
                    }
                    // La recién abierta tiene que verse.
                    self.filtro.terminar();
                    self.focus_bar_next_frame = true;
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::OpenInDefaultBrowser => {
                    if let Some(url) = self.tabs.active_tab().map(|t| t.url.clone())
                        && shell::es_url_web(&url)
                        && self.navegador_externo
                        && !shell::abrir_en_navegador(&url)
                    {
                        self.set_notice(t(Texto::NoSeAbrioNavegador));
                    }
                }
                Action::CloseTab(i) => {
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
                        self.tabs.close(i, motor.as_ref(), bounds, HOME_URL, ab);
                    }
                    self.scroll_to_active = true;
                }
                Action::ActivateTab(i) => {
                    self.tabs.mostrar(i);
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
                        self.tabs.activate(i, motor.as_ref(), bounds, ab);
                    }
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::Navigate => {
                    self.navigate_from_input();
                    self.close_suggestions();
                    self.mostrar_pagina();
                }
                Action::NavigateTo(url) => {
                    if let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        vista.navegar(&url);
                    }
                    self.url_input = url;
                    self.close_suggestions();
                    self.mostrar_pagina();
                }
                Action::Back => {
                    if let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        vista.atras();
                    }
                }
                Action::Forward => {
                    if let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        vista.adelante();
                    }
                }
                Action::Reload => {
                    if let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        vista.recargar();
                    }
                }
                Action::NewGroup(i) => {
                    let gid = self.tabs.create_group(i);
                    self.editing_group = Some(gid);
                    self.group_name_buf = self
                        .tabs
                        .group(gid)
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                }
                Action::AddToGroup(i, gid) => self.tabs.assign_group(i, gid),
                Action::UngroupTab(i) => self.tabs.ungroup(i),
                Action::ToggleMute(i) => self.tabs.alternar_silencio(i),
                Action::TogglePin(i) => {
                    self.tabs.alternar_fijada(i);
                    self.scroll_to_active = true;
                }
                Action::ToggleGroup(gid) => self.tabs.toggle_group(gid),
                Action::DeleteGroup(gid) => {
                    self.tabs.delete_group(gid);
                    if self.editing_group == Some(gid) {
                        self.editing_group = None;
                    }
                }
                Action::RecolorGroup(gid, color) => {
                    if let Some(g) = self.tabs.group_mut(gid) {
                        g.color = color;
                    }
                }
                Action::RenameGroup(gid, name) => {
                    if let Some(g) = self.tabs.group_mut(gid) {
                        g.name = if name.trim().is_empty() {
                            g.name.clone()
                        } else {
                            name
                        };
                    }
                }
                Action::BeginRenameGroup(gid) => {
                    self.group_name_buf = self
                        .tabs
                        .group(gid)
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                    self.editing_group = Some(gid);
                }
                Action::ToggleBookmark => self.toggle_current_bookmark(),
                Action::AddFolder(name) => {
                    if let Some(s) = &self.storage {
                        let _ = s.add_folder(&name);
                    }
                }
                Action::DeleteFolder(id) => {
                    if let Some(s) = &self.storage {
                        let _ = s.remove_folder(id);
                    }
                    if self.editing_folder == Some(id) {
                        self.editing_folder = None;
                    }
                }
                Action::RenameFolder(id, name) => {
                    if !name.trim().is_empty()
                        && let Some(s) = &self.storage
                    {
                        let _ = s.rename_folder(id, name.trim());
                    }
                }
                Action::MoveBookmark(id, folder) => {
                    if let Some(s) = &self.storage {
                        let _ = s.move_bookmark(id, folder);
                    }
                }
                Action::DeleteBookmark(id) => {
                    if let Some(s) = &self.storage {
                        let _ = s.remove_bookmark(id);
                    }
                }
                Action::MoveTab(id, destino) => {
                    if let Some(i) = self.tabs.index_of(id) {
                        self.tabs.mover(i, destino);
                    }
                }
                Action::FocusPage => {
                    if let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) {
                        vista.enfocar();
                    }
                }
                Action::SuspendTab(i) => self.tabs.suspend_tab(i),
                Action::ResumeTab(i) => self.tabs.resume_tab(i),
                // El menú sale encima de la lista estrecha: no la cierra.
                Action::OpenTabMenu(i) => {
                    let abrir = self.tab_menu != Some(i);
                    let lista = self.lista_abierta;
                    self.close_overlays();
                    self.lista_abierta = lista;
                    self.tab_menu = abrir.then_some(i);
                }
                Action::OpenGroupMenu(gid) => {
                    let abrir = self.group_menu != Some(gid);
                    let lista = self.lista_abierta;
                    self.close_overlays();
                    self.lista_abierta = lista;
                    self.group_menu = abrir.then_some(gid);
                }
                Action::CloseDownloadTab(id) => {
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock)
                        && let Some(i) = self.tabs.prepare_self_close(id)
                    {
                        self.tabs.close(i, motor.as_ref(), bounds, HOME_URL, ab);
                    }
                }
                Action::CloseScriptTab(id) => {
                    let era_activa = self.tabs.active_tab().is_some_and(|t| t.id == id);
                    if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock)
                        && let Some(i) = self.tabs.prepare_script_close(id)
                    {
                        self.tabs.close(i, motor.as_ref(), bounds, HOME_URL, ab);
                        // El menú iba por posición, que acaba de correrse.
                        self.tab_menu = None;
                        if era_activa {
                            self.tabs.mostrar(self.tabs.active);
                            self.scroll_to_active = true;
                        }
                    }
                }
                Action::OpenPopup(req) => {
                    diagnostico::log(&format!("OpenPopup id={} creando tab...", req.id));
                    let vista = if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
                        self.tabs.new_popup_tab(
                            motor.as_ref(),
                            bounds,
                            &req.url,
                            ab,
                            req.privada,
                            req.abridora,
                        )
                    } else {
                        None
                    };
                    let creada = vista.is_some();
                    diagnostico::log(&format!("OpenPopup id={} tab creada={creada}", req.id));
                    if let Some(vista) = vista {
                        vista.adoptar_ventana_nueva(req.id);
                    } else if let Some(motor) = &self.motor {
                        motor.rechazar_ventana_nueva(req.id);
                    }
                    if !creada {
                        self.set_notice(t(Texto::NoSeAbrioEmergente));
                    }
                    self.scroll_to_active = true;
                    self.close_overlays();
                }
                Action::ProcessFailed(ev) => match ev.tipo {
                    TipoFallo::RenderizadorCaido => {
                        let panel = self.tabs.lateral.as_ref().map(|l| l.tab.id);
                        if panel == Some(ev.pestana) {
                            // Se creará otra al volver a abrirlo.
                            self.tabs.destruir_lateral();
                        }
                        if let Some(i) = self.tabs.index_of(ev.pestana) {
                            if i == self.tabs.active {
                                // La visible se recarga ya.
                                self.tabs.reload_tab(i);
                                self.set_notice(t(Texto::PestanaReiniciada));
                            } else {
                                // Una inactiva vuelve a lazy: se recrea al activarla
                                // (recargarla ahora resucitaría su renderer sin que
                                // nadie la mire).
                                self.tabs.drop_webview(i);
                            }
                        }
                    }
                    TipoFallo::RenderizadorColgado => {
                        self.set_notice(t(Texto::PaginaNoResponde));
                    }
                    TipoFallo::MotorCaido => {
                        self.recreate_motor(bounds);
                    }
                    TipoFallo::Otro => {}
                },
            }
        }
    }

    /// RNF-05: el motor murió (el proceso browser de WebView2). Invalida todas
    /// las vistas y lo recrea entero; las pestañas recargan la suya de forma
    /// lazy la próxima vez que se activen.
    fn recreate_motor(&mut self, bounds: Zona) {
        // Antes de invalidar: así ninguna vista queda retenida.
        if let Some(motor) = &self.motor {
            motor.cancelar_todas_las_descargas();
        }
        self.tabs.invalidate_all();
        self.descargas
            .interrumpir_activas(Motivo::MotorReiniciado.guardado(), self.storage.as_ref());
        self.motor = None;
        let Some(hwnd) = self.hwnd else {
            self.init_error = Some(t(Texto::SinHwnd).to_owned());
            return;
        };
        match self.new_motor(hwnd) {
            Ok(motor) => self.motor = Some(motor),
            Err(e) => {
                self.init_error = Some(i18n::fallo_webview(i18n::idioma(), &e.to_string()));
                return;
            }
        }
        self.aplicar_asistente();
        if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
            self.tabs
                .activate(self.tabs.active, motor.as_ref(), bounds, ab);
        }
        self.set_notice(t(Texto::MotorReiniciado));
    }

    /// Al navegar, que se vea la página: se cierra Ajustes y, en una ventana
    /// estrecha (donde los paneles la tapan), todo lo abierto.
    fn mostrar_pagina(&mut self) {
        self.show_settings = false;
        if self.ancho_ventana < UMBRAL_OCULTA {
            self.close_overlays();
        }
    }

    fn navigate_from_input(&self) {
        let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref()) else {
            return;
        };
        let Some(url) = url_from_input(&self.url_input, self.settings.search_template()) else {
            return;
        };
        vista.navegar(&url);
    }

    /// Post-frame: sincroniza url/título desde la vista, registra historial,
    /// refleja la URL en la barra y el título en la ventana.
    fn sync_engine_state(&mut self, ctx: &egui::Context) {
        let anterior = self
            .tabs
            .active_tab()
            .map(|t| t.url.clone())
            .unwrap_or_default();
        let outcome = self.tabs.sync_active();
        let (url, title, visible) = match self.tabs.active_tab() {
            Some(tab) => {
                // La ventana sin título de página se queda en "Ascua".
                let interna = tab.url == motor::NEWTAB_URL || tab.url == motor::PRIVATE_NEWTAB_URL;
                let visible = if interna {
                    tab.titulo_visible(i18n::idioma())
                } else {
                    &tab.title
                };
                (tab.url.clone(), tab.title.clone(), visible.to_owned())
            }
            None => return,
        };

        if outcome.url_changed {
            // Navegación nueva: el contador del badge arranca de cero.
            if let Some(tab) = self.tabs.active_tab() {
                tab.blocked.store(0, Ordering::Relaxed);
            }
        }
        // Las pestañas privadas NO se registran en el historial.
        let private = self.tabs.active_tab().map(|t| t.private).unwrap_or(false);
        if let Some(storage) = &self.storage {
            if !private && outcome.url_changed && url.starts_with("http") {
                let _ = storage.record_visit(&url, &title);
            } else if !private && outcome.title_changed && url.starts_with("http") {
                let _ = storage.update_title(&url, &title);
            }
        }

        if refrescar_barra(
            self.bar_has_focus,
            &self.url_input,
            &anterior,
            outcome.url_changed,
        ) {
            self.url_input = display_url(&url);
        }

        let window_title = if visible.trim().is_empty() {
            "Ascua".to_owned()
        } else {
            format!("{visible} — Ascua")
        };
        if window_title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title.clone()));
            self.last_window_title = window_title;
        }
    }

    /// Guarda la sesión si ha cambiado: al momento, salvo que solo hayan
    /// cambiado títulos, que como mucho esperan `ESPERA_TITULOS` (hay páginas
    /// que lo cambian sin parar).
    fn persist_session_if_changed(&mut self) {
        self.persist_session(ESPERA_TITULOS);
    }

    /// Antes de cerrar: los títulos pendientes no pueden esperar.
    fn guardar_sesion_ya(&mut self) {
        self.persist_session(Duration::ZERO);
    }

    fn persist_session(&mut self, espera_titulos: Duration) {
        let snapshot_tabs = self.tabs.snapshot();
        let active_idx = self.tabs.active_snapshot_index();
        let groups = self.tabs.groups_de_sesion();
        // La clave incluye urls, grupo por tab, y estado de grupos: cualquier
        // cambio (mover a grupo, colapsar, renombrar) dispara el guardado.
        let key = format!(
            "{}|{}|{}",
            active_idx,
            snapshot_tabs
                .iter()
                .map(|(u, _, g, p, _)| format!("{u}#{g:?}#{p}"))
                .collect::<Vec<_>>()
                .join("\n"),
            groups
                .iter()
                .map(|g| format!("{}:{}:{}", g.id, g.name, g.collapsed))
                .collect::<Vec<_>>()
                .join(",")
        );
        // Los favicons, como los títulos: hay páginas que los cambian sin parar.
        let titulos = snapshot_tabs
            .iter()
            .map(|(_, titulo, _, _, favicon)| format!("{titulo}#{}", huella(favicon.as_deref())))
            .collect::<Vec<_>>()
            .join("\n");
        let titulos_vencidos = titulos != self.titulos_guardados
            && self
                .ultimo_guardado
                .is_none_or(|t| t.elapsed() >= espera_titulos);
        if (key != self.last_session_snapshot || titulos_vencidos)
            && let Some(storage) = &mut self.storage
            && storage
                .save_session(&snapshot_tabs, active_idx, &groups)
                .is_ok()
        {
            self.last_session_snapshot = key;
            self.titulos_guardados = titulos;
            self.ultimo_guardado = Some(Instant::now());
        }
    }
}

/// Resumen de un favicon, para saber si ha cambiado sin guardar una copia.
fn huella(favicon: Option<&[u8]>) -> u64 {
    let mut hasher = DefaultHasher::new();
    favicon.hash(&mut hasher);
    hasher.finish()
}

pub(crate) fn hwnd_from(window: &impl HasWindowHandle) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut core::ffi::c_void)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titulo_guardado(app: &AscuaApp) -> String {
        let storage = app.storage.as_ref().unwrap();
        storage.load_session().unwrap().0[0].1.clone()
    }

    #[test]
    fn mover_una_pestana_se_guarda_al_momento_con_su_grupo_y_su_fijada() {
        let mut app = AscuaApp {
            storage: Some(Storage::in_memory().unwrap()),
            ..Default::default()
        };
        for url in ["https://a.es/", "https://b.es/", "https://c.es/"] {
            app.tabs.tabs.push(tabs::Tab::restored(url, ""));
        }
        let g = app.tabs.create_group(1);
        app.persist_session_if_changed();
        let guardada = |app: &AscuaApp| {
            let storage = app.storage.as_ref().unwrap();
            let tabs = storage.load_session().unwrap().0;
            tabs.into_iter()
                .map(|(url, _, grupo, fijada, _)| (url, grupo, fijada))
                .collect::<Vec<_>>()
        };
        let fila = |url: &str, grupo, fijada| (url.to_owned(), grupo, fijada);

        let destino = Destino {
            indice: 2,
            grupo: Some(g),
            fijada: false,
        };
        app.tabs.mover(2, destino);
        app.persist_session_if_changed();
        assert_eq!(
            guardada(&app),
            [
                fila("https://a.es/", None, false),
                fila("https://b.es/", Some(g), false),
                fila("https://c.es/", Some(g), false),
            ]
        );

        let destino = Destino {
            indice: 0,
            grupo: None,
            fijada: true,
        };
        app.tabs.mover(2, destino);
        app.persist_session_if_changed();
        assert_eq!(guardada(&app)[0], fila("https://c.es/", None, true));
    }

    #[test]
    fn con_otro_ascua_abierto_se_pregunta_antes_de_actualizar() {
        let ctx = egui::Context::default();
        let mut app = AscuaApp::default();
        app.pedir_reinicio(&ctx, true);
        assert!(app.confirmar_reinicio);
        // Todavía no se ha intentado aplicar nada (sin actualizador fallaría).
        assert!(app.notice.is_none());

        app.aplicar_actualizacion(&ctx);
        assert!(!app.confirmar_reinicio);
        assert!(app.notice.is_some());

        let mut sola = AscuaApp::default();
        sola.pedir_reinicio(&ctx, false);
        assert!(!sola.confirmar_reinicio);
        assert!(sola.notice.is_some());
    }

    #[test]
    fn un_cambio_de_titulo_se_guarda_pasada_la_espera_o_al_cerrar() {
        let mut app = AscuaApp {
            storage: Some(Storage::in_memory().unwrap()),
            ..Default::default()
        };
        let tab = tabs::Tab::restored("https://a.es/", "Antes");
        app.tabs.tabs.push(tab);
        app.persist_session_if_changed();
        assert_eq!(titulo_guardado(&app), "Antes");

        // Recién guardada: el título solo no escribe en disco.
        app.tabs.tabs[0].title = "Después".to_owned();
        app.persist_session_if_changed();
        assert_eq!(titulo_guardado(&app), "Antes");
        app.ultimo_guardado = Instant::now().checked_sub(ESPERA_TITULOS);
        app.persist_session_if_changed();
        assert_eq!(titulo_guardado(&app), "Después");

        app.tabs.tabs[0].title = "Al cerrar".to_owned();
        app.guardar_sesion_ya();
        assert_eq!(titulo_guardado(&app), "Al cerrar");

        // Un cambio de otra cosa no espera y se lleva el título.
        app.tabs.tabs[0].title = "Con la fijada".to_owned();
        app.tabs.alternar_fijada(0);
        app.persist_session_if_changed();
        assert_eq!(titulo_guardado(&app), "Con la fijada");
    }
}
