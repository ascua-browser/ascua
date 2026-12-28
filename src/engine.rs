//! Única frontera con webview2-com/windows (regla de Arquitectura.md):
//! creación de environment/controllers, helpers COM y captura de atajos
//! de teclado dentro del WebView (AcceleratorKeyPressed). Nada de egui ni SQLite.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PERMISSION_KIND,
    COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST, CreateCoreWebView2EnvironmentWithOptions,
    ICoreWebView2, ICoreWebView2_2, ICoreWebView2_3, ICoreWebView2_15, ICoreWebView2Controller,
    ICoreWebView2Controller3, ICoreWebView2Deferral, ICoreWebView2Environment,
    ICoreWebView2Environment10, ICoreWebView2EnvironmentOptions,
    ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2PermissionRequestedEventArgs,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DOMContentLoadedEventHandler,
    ExecuteScriptCompletedHandler, FaviconChangedEventHandler, GetCookiesCompletedHandler,
    GetFaviconCompletedHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler, TrySuspendCompletedHandler,
    WebResourceRequestedEventHandler,
};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::core::{BOOL, Error as WinError, HSTRING, Interface, PCWSTR, PWSTR, w};

/// Ranura compartida con el manejador de favicon: bytes PNG del favicon actual.
pub type FaviconSlot = Arc<Mutex<Option<Vec<u8>>>>;

// ---- Permisos (geolocalización, cámara, micro, notificaciones…) ----
// Los eventos de WebView2 corren en el hilo UI; las COM son !Send, así que la
// cola de permisos pendientes vive en thread-locals (mismo hilo handler↔UI).

struct PendingPermission {
    id: u64,
    kind: i32,
    origin: String,
    args: ICoreWebView2PermissionRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

thread_local! {
    static PERM_PENDING: RefCell<Vec<PendingPermission>> = const { RefCell::new(Vec::new()) };
    static PERM_NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static PERM_REMEMBER: RefCell<HashMap<(String, i32), bool>> = RefCell::new(HashMap::new());
}

/// Info de un permiso pendiente para mostrar el prompt en la UI.
pub struct PermissionRequestInfo {
    pub id: u64,
    pub kind_label: String,
    pub origin: String,
}

/// Etiqueta corta de un tipo de permiso (para el panel de info del sitio).
pub fn permission_short(kind: i32) -> &'static str {
    let k = COREWEBVIEW2_PERMISSION_KIND(kind);
    if k == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
        "Ubicación"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
        "Cámara"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
        "Micrófono"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
        "Notificaciones"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
        "Portapapeles"
    } else {
        "Otro permiso"
    }
}

/// Permisos recordados para un sitio: (kind, permitido).
pub fn remembered_for(origin: &str) -> Vec<(i32, bool)> {
    PERM_REMEMBER.with(|m| {
        m.borrow()
            .iter()
            .filter(|((o, _), _)| o == origin)
            .map(|((_, k), v)| (*k, *v))
            .collect()
    })
}

/// Olvida un permiso recordado (el sitio volverá a preguntar).
pub fn forget_permission(origin: &str, kind: i32) {
    PERM_REMEMBER.with(|m| {
        m.borrow_mut().remove(&(origin.to_owned(), kind));
    });
}

/// Registra una decisión de permiso recordada (para cargar desde storage o UI).
pub fn set_remembered(origin: &str, kind: i32, allow: bool) {
    PERM_REMEMBER.with(|m| {
        m.borrow_mut().insert((origin.to_owned(), kind), allow);
    });
}

fn permission_label(kind: i32) -> String {
    let k = COREWEBVIEW2_PERMISSION_KIND(kind);
    if k == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
        "conocer tu ubicación"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
        "usar tu cámara"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
        "usar tu micrófono"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
        "enviarte notificaciones"
    } else if k == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
        "leer tu portapapeles"
    } else {
        "acceder a una función del dispositivo"
    }
    .to_owned()
}

/// Permisos pendientes de resolver (para la UI).
pub fn pending_permissions() -> Vec<PermissionRequestInfo> {
    PERM_PENDING.with(|p| {
        p.borrow()
            .iter()
            .map(|x| PermissionRequestInfo {
                id: x.id,
                kind_label: permission_label(x.kind),
                origin: x.origin.clone(),
            })
            .collect()
    })
}

/// Resuelve un permiso (Allow/Deny) y opcionalmente lo recuerda para ese sitio+tipo.
pub fn resolve_permission(id: u64, allow: bool, remember: bool) {
    PERM_PENDING.with(|p| {
        let mut v = p.borrow_mut();
        if let Some(pos) = v.iter().position(|x| x.id == id) {
            let pend = v.remove(pos);
            let state = if allow {
                COREWEBVIEW2_PERMISSION_STATE_ALLOW
            } else {
                COREWEBVIEW2_PERMISSION_STATE_DENY
            };
            unsafe {
                let _ = pend.args.SetState(state);
                let _ = pend.deferral.Complete();
            }
            if remember {
                PERM_REMEMBER.with(|m| {
                    m.borrow_mut().insert((pend.origin, pend.kind), allow);
                });
            }
        }
    });
}

/// Registra el evento de permisos en un WebView. Auto-responde si ya hay una
/// decisión recordada; si no, encola el pedido para que la UI pregunte.
fn hook_permissions(core: &ICoreWebView2) -> Result<(), webview2_com::Error> {
    let handler = PermissionRequestedEventHandler::create(Box::new(move |_wv, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            args.PermissionKind(&mut kind)?;
            let mut uri_pw = PWSTR::null();
            args.Uri(&mut uri_pw)?;
            let uri = webview2_com::take_pwstr(uri_pw);
            let origin = host_of(&uri).map(|h| h.to_owned()).unwrap_or(uri);
            let kind_i = kind.0;

            let remembered =
                PERM_REMEMBER.with(|m| m.borrow().get(&(origin.clone(), kind_i)).copied());
            if let Some(allow) = remembered {
                let state = if allow {
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW
                } else {
                    COREWEBVIEW2_PERMISSION_STATE_DENY
                };
                args.SetState(state)?;
                return Ok(());
            }
            let deferral = args.GetDeferral()?;
            let id = PERM_NEXT_ID.with(|c| {
                let v = c.get();
                c.set(v + 1);
                v
            });
            PERM_PENDING.with(|p| {
                p.borrow_mut().push(PendingPermission {
                    id,
                    kind: kind_i,
                    origin,
                    args: args.clone(),
                    deferral,
                });
            });
        }
        Ok(())
    }));
    let mut token: i64 = 0;
    unsafe {
        core.add_PermissionRequested(&handler, &mut token)?;
    }
    Ok(())
}

// ---- Ventanas nuevas (target=_blank / window.open) ----
// Mismo patrón que los permisos: el evento corre en el hilo UI y las COM son
// !Send, así que la cola de popups pendientes vive en un thread-local.

struct PendingNewWindow {
    id: u64,
    uri: String,
    private: bool,
    opener: u64,
    /// Ya entregado a la UI (evita duplicados si un frame reentra).
    delivered: bool,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

/// Log de diagnóstico del engine (%APPDATA%/ascua/logs/engine.log).
pub fn log(msg: &str) {
    crate::adblock::log_to("engine.log", msg);
}

// ---- Watchdog de frames (diagnóstico de congelamientos) ----
// La UI marca en qué fase del frame está; un hilo aparte avisa en el log si
// el frame lleva >5 s sin terminar, con la fase y la profundidad de reentrada.

/// Fase actual del frame de la UI (0 = entre frames). Tabla en main.rs.
pub static FRAME_PHASE: AtomicUsize = AtomicUsize::new(0);
/// Frames anidados en curso (>1 = reentrada desde un bombeo de mensajes).
pub static FRAME_DEPTH: AtomicUsize = AtomicUsize::new(0);
static LAST_FRAME_END_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn phase(p: usize) {
    FRAME_PHASE.store(p, Ordering::Relaxed);
}

/// Marca el fin de un frame completo.
pub fn frame_done() {
    LAST_FRAME_END_MS.store(now_ms(), Ordering::Relaxed);
    FRAME_PHASE.store(0, Ordering::Relaxed);
}

/// Arranca el hilo watchdog (una vez). Loguea un STALL como mucho cada 10 s.
pub fn start_watchdog() {
    std::thread::Builder::new()
        .name("ascua-watchdog".into())
        .spawn(|| {
            let mut last_report = 0u64;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let last = LAST_FRAME_END_MS.load(Ordering::Relaxed);
                let phase = FRAME_PHASE.load(Ordering::Relaxed);
                if last == 0 || phase == 0 {
                    continue;
                }
                let stalled = now_ms().saturating_sub(last);
                if stalled > 5000 && now_ms().saturating_sub(last_report) > 10_000 {
                    last_report = now_ms();
                    log(&format!(
                        "STALL: frame sin terminar desde hace {stalled} ms, fase={phase}, profundidad={}",
                        FRAME_DEPTH.load(Ordering::Relaxed)
                    ));
                }
            }
        })
        .ok();
}

thread_local! {
    static NEWWIN_PENDING: RefCell<Vec<PendingNewWindow>> = const { RefCell::new(Vec::new()) };
    static NEWWIN_NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static PROC_FAILED: RefCell<Vec<ProcessFailedEvent>> = const { RefCell::new(Vec::new()) };
}

/// Datos de una ventana nueva pendiente de resolver (para que la UI la abra
/// como pestaña propia en vez de dejar que WebView2 cree una ventana suelta).
pub struct NewWindowRequest {
    pub id: u64,
    pub uri: String,
    pub private: bool,
    pub opener: u64,
}

/// Motivo de un ProcessFailed (RNF-05): distingue un crash recuperable del
/// renderer (recarga la pestaña) de la muerte del proceso browser completo
/// (hay que recrear el Engine entero).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProcessFailure {
    RendererCrashed,
    RendererUnresponsive,
    BrowserExited,
    Other,
}

pub struct ProcessFailedEvent {
    pub tab: u64,
    pub kind: ProcessFailure,
}

/// Ventanas nuevas pendientes de resolver (para la UI). Cada pedido sale UNA
/// sola vez aunque la UI vuelva a preguntar antes de resolverlo: crear el
/// controller del popup bombea mensajes y puede reentrar un frame; sin esta
/// marca se abriría el mismo popup en bucle. El pedido sigue en la cola hasta
/// `resolve_new_window` para no perder su deferral.
pub fn take_new_windows() -> Vec<NewWindowRequest> {
    NEWWIN_PENDING.with(|p| {
        p.borrow_mut()
            .iter_mut()
            .filter(|x| !x.delivered)
            .map(|x| {
                x.delivered = true;
                NewWindowRequest {
                    id: x.id,
                    uri: x.uri.clone(),
                    private: x.private,
                    opener: x.opener,
                }
            })
            .collect()
    })
}

/// Resuelve una ventana nueva pendiente: si `core` es `Some`, la asocia como
/// el WebView2 destino del popup (SetNewWindow) para que la relación opener
/// siga viva (necesario para popups de OAuth). Con `None` el popup queda
/// bloqueado silenciosamente — preferible a una ventana suelta.
pub fn resolve_new_window(id: u64, core: Option<&ICoreWebView2>) {
    NEWWIN_PENDING.with(|p| {
        let mut v = p.borrow_mut();
        if let Some(pos) = v.iter().position(|x| x.id == id) {
            let pend = v.remove(pos);
            unsafe {
                let mut r1 = Ok(());
                if let Some(core) = core {
                    r1 = pend.args.SetNewWindow(core);
                }
                let r2 = pend.args.SetHandled(true);
                let r3 = pend.deferral.Complete();
                log(&format!(
                    "resolve_new_window id={id} con_core={} SetNewWindow={:?} SetHandled={:?} Complete={:?}",
                    core.is_some(),
                    r1.err(),
                    r2.err(),
                    r3.err()
                ));
            }
        }
    });
}

/// Drena la cola de fallos de proceso (ProcessFailed) para que la UI reaccione.
pub fn take_process_failures() -> Vec<ProcessFailedEvent> {
    PROC_FAILED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

/// Registra NewWindowRequested: target=_blank / window.open. Si no lo inició
/// el usuario (popup no solicitado), se bloquea de inmediato como hace Chrome.
/// Si sí, se encola con un deferral para que la UI decida (abrir como tab).
fn hook_new_window(
    core: &ICoreWebView2,
    private: bool,
    tab_id: u64,
) -> Result<(), webview2_com::Error> {
    let handler = NewWindowRequestedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let mut is_user_initiated = BOOL(0);
            args.IsUserInitiated(&mut is_user_initiated)?;
            let mut uri_pw = PWSTR::null();
            args.Uri(&mut uri_pw)?;
            let uri = webview2_com::take_pwstr(uri_pw);
            if !is_user_initiated.as_bool() {
                log(&format!(
                    "NewWindowRequested BLOQUEADO (no iniciado por usuario) uri={uri}"
                ));
                args.SetHandled(true)?;
                return Ok(());
            }
            let deferral = args.GetDeferral()?;
            let id = NEWWIN_NEXT_ID.with(|c| {
                let v = c.get();
                c.set(v + 1);
                v
            });
            log(&format!(
                "NewWindowRequested id={id} opener={tab_id} private={private} uri={uri}"
            ));
            NEWWIN_PENDING.with(|p| {
                p.borrow_mut().push(PendingNewWindow {
                    id,
                    uri,
                    private,
                    opener: tab_id,
                    delivered: false,
                    args: args.clone(),
                    deferral,
                });
            });
        }
        Ok(())
    }));
    let mut token: i64 = 0;
    unsafe {
        core.add_NewWindowRequested(&handler, &mut token)?;
    }
    Ok(())
}

/// Registra ProcessFailed (RNF-05): mapea el tipo de WebView2 al enum propio
/// y lo encola para que la UI recargue la pestaña o recree el Engine.
fn hook_process_failed(core: &ICoreWebView2, tab_id: u64) -> Result<(), webview2_com::Error> {
    let handler = ProcessFailedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            let mapped = if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                ProcessFailure::BrowserExited
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                ProcessFailure::RendererCrashed
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE {
                ProcessFailure::RendererUnresponsive
            } else {
                ProcessFailure::Other
            };
            PROC_FAILED.with(|p| {
                p.borrow_mut().push(ProcessFailedEvent {
                    tab: tab_id,
                    kind: mapped,
                });
            });
        }
        Ok(())
    }));
    let mut token: i64 = 0;
    unsafe {
        core.add_ProcessFailed(&handler, &mut token)?;
    }
    Ok(())
}

use crate::adblock::{Adblock, host_of};

/// URL interna de la página de nueva pestaña (no sale a la red; se renderiza
/// con NavigateToString desde HTML embebido).
pub const NEWTAB_URL: &str = "ascua://newtab";
/// URL interna de la nueva pestaña privada (incógnito).
pub const PRIVATE_NEWTAB_URL: &str = "ascua://private";

/// Plantilla de búsqueda como literal de JavaScript, apta para ir dentro de un
/// `<script>` (una plantilla personalizada no puede cerrarlo).
fn js_string(text: &str) -> String {
    serde_json::to_string(text)
        .unwrap_or_else(|_| "\"\"".to_owned())
        .replace('<', "\\u003c")
}

/// HTML de la nueva pestaña con el buscador vigente. Logo y fuente se embeben
/// una vez; la plantilla de búsqueda se sustituye en cada petición.
pub fn newtab_html(search_template: &str) -> String {
    static HTML: OnceLock<String> = OnceLock::new();
    HTML.get_or_init(|| {
        include_str!("../assets/newtab.html")
            .replace("__LOGO__", include_str!("../assets/logo.b64").trim())
            .replace(
                "__FONT__",
                include_str!("../assets/spacegrotesk.b64").trim(),
            )
    })
    .replace("__SEARCH__", &js_string(search_template))
}

/// HTML de la nueva pestaña privada (modo incógnito).
pub fn private_html(search_template: &str) -> String {
    static HTML: OnceLock<String> = OnceLock::new();
    HTML.get_or_init(|| {
        include_str!("../assets/private.html").replace(
            "__FONT__",
            include_str!("../assets/spacegrotesk.b64").trim(),
        )
    })
    .replace("__SEARCH__", &js_string(search_template))
}

/// Cambia el buscador de una página interna ya abierta, sin recargarla.
pub fn update_page_search(core: &ICoreWebView2, search_template: &str) {
    let js = HSTRING::from(format!(
        "window.ascuaBuscador={};",
        js_string(search_template)
    ));
    let completed = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = core.ExecuteScript(PCWSTR(js.as_ptr()), &completed);
    }
}

/// Atajo capturado dentro del WebView (el teclado vive en su child HWND;
/// sin esto, Ctrl+T y compañía se los come la página).
#[derive(Clone, Copy, Debug)]
pub enum Accel {
    NewTab,
    NewPrivate,
    CloseTab,
    NextTab,
    PrevTab,
    FocusBar,
    History,
    Bookmark,
    Bookmarks,
    Settings,
    Palette,
    Reload,
    Back,
    Forward,
    GotoTab(usize),
}

pub struct WebView {
    pub controller: ICoreWebView2Controller,
    pub core: ICoreWebView2,
}

pub struct Engine {
    environment: ICoreWebView2Environment,
    hwnd: HWND,
    accel_tx: Sender<Accel>,
    accel_rx: Option<Receiver<Accel>>,
    /// Buscador que se inyecta en las páginas internas que se creen.
    search_template: RefCell<String>,
}

impl Engine {
    /// `renderer_limit` es el valor de `--renderer-process-limit`; solo cuenta
    /// al crear el entorno.
    pub fn new(
        hwnd: HWND,
        renderer_limit: &str,
        search_template: &str,
    ) -> Result<Self, webview2_com::Error> {
        let data_dir = format!("{}\\webview2-data", crate::storage::data_dir());
        let data_dir = HSTRING::from(data_dir);

        // Flags de bajo consumo de Chromium (experimento R10): low-end-device-mode
        // recorta memoria de render/tiles; process-per-site reúsa renderers entre
        // pestañas del mismo sitio.
        // Palanca clave de RAM multi-tab: limitar renderers hace que las pestañas
        // compartan pocos procesos (modelo tipo Firefox) en vez del proceso-por-sitio
        // de Chromium. process-per-site refuerza el compartir; low-end-device-mode
        // recorta memoria de tiles/render.
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe {
            options.set_additional_browser_arguments(format!(
                "--enable-low-end-device-mode --process-per-site --renderer-process-limit={renderer_limit}"
            ));
        }
        let options: ICoreWebView2EnvironmentOptions = options.into();

        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(
                    PCWSTR::null(),
                    &data_dir,
                    &options,
                    &handler,
                )
                .map_err(Into::into)
            }),
            Box::new(move |error_code, environment| {
                error_code?;
                tx.send(environment.ok_or_else(|| WinError::from(E_POINTER)))
                    .expect("send environment");
                Ok(())
            }),
        )?;
        let environment: ICoreWebView2Environment = rx.recv().expect("recv environment")?;

        let (accel_tx, accel_rx) = mpsc::channel();
        Ok(Self {
            environment,
            hwnd,
            accel_tx,
            accel_rx: Some(accel_rx),
            search_template: RefCell::new(search_template.to_owned()),
        })
    }

    pub fn set_search_template(&self, template: &str) {
        template.clone_into(&mut self.search_template.borrow_mut());
    }

    /// El app se lleva el receptor una sola vez y lo drena cada frame.
    pub fn take_accel_rx(&mut self) -> Option<Receiver<Accel>> {
        self.accel_rx.take()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_webview(
        &self,
        bounds: RECT,
        url: &str,
        adblock: Arc<Adblock>,
        blocked_counter: Arc<AtomicU32>,
        favicon_slot: FaviconSlot,
        private: bool,
        tab_id: u64,
    ) -> Result<WebView, webview2_com::Error> {
        self.create_webview_inner(
            bounds,
            adblock,
            blocked_counter,
            favicon_slot,
            private,
            tab_id,
            Some(url),
        )
    }

    /// Crea un WebView para un popup (NewWindowRequested) sin navegar: WebView2
    /// navegará él solo tras `SetNewWindow` en el deferral del opener.
    pub fn create_popup_webview(
        &self,
        bounds: RECT,
        adblock: Arc<Adblock>,
        blocked_counter: Arc<AtomicU32>,
        favicon_slot: FaviconSlot,
        private: bool,
        tab_id: u64,
    ) -> Result<WebView, webview2_com::Error> {
        self.create_webview_inner(
            bounds,
            adblock,
            blocked_counter,
            favicon_slot,
            private,
            tab_id,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_webview_inner(
        &self,
        bounds: RECT,
        adblock: Arc<Adblock>,
        blocked_counter: Arc<AtomicU32>,
        favicon_slot: FaviconSlot,
        private: bool,
        tab_id: u64,
        navigate_to: Option<&str>,
    ) -> Result<WebView, webview2_com::Error> {
        phase(20); // creando controller (bombeo de mensajes anidado)
        let (tx, rx) = mpsc::channel();
        let env = self.environment.clone();
        let hwnd = self.hwnd;
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                if private {
                    // Incógnito real: controller en modo InPrivate (WebView2 no
                    // persiste cookies/historial/caché). Requiere Environment10.
                    let env10: ICoreWebView2Environment10 =
                        env.cast().map_err(webview2_com::Error::WindowsError)?;
                    let options = env10.CreateCoreWebView2ControllerOptions()?;
                    options.SetIsInPrivateModeEnabled(true)?;
                    env10
                        .CreateCoreWebView2ControllerWithOptions(hwnd, &options, &handler)
                        .map_err(Into::into)
                } else {
                    env.CreateCoreWebView2Controller(hwnd, &handler)
                        .map_err(Into::into)
                }
            }),
            Box::new(move |error_code, controller| {
                error_code?;
                tx.send(controller.ok_or_else(|| WinError::from(E_POINTER)))
                    .expect("send controller");
                Ok(())
            }),
        )?;
        let controller: ICoreWebView2Controller = rx.recv().expect("recv controller")?;
        phase(21); // controller creado; registrando hooks

        self.hook_accelerators(&controller);

        let core = unsafe {
            controller.SetBounds(bounds)?;
            controller.SetIsVisible(true)?;
            controller.CoreWebView2()?
        };
        self.hook_adblock(&core, Arc::clone(&adblock), blocked_counter)?;
        self.hook_cosmetics(&core, adblock)?;
        let _ = hook_favicon(&core, favicon_slot);
        let _ = hook_permissions(&core);
        let _ = hook_new_window(&core, private, tab_id);
        let _ = hook_process_failed(&core, tab_id);
        phase(22); // navegación inicial
        if let Some(url) = navigate_to {
            if url == NEWTAB_URL {
                navigate_to_string(&core, &newtab_html(&self.search_template.borrow()));
            } else if url == PRIVATE_NEWTAB_URL {
                navigate_to_string(&core, &private_html(&self.search_template.borrow()));
            } else {
                navigate(&core, url);
            }
        }
        Ok(WebView { controller, core })
    }

    /// Filtrado cosmético + scriptlets (los dos niveles que Brave añade sobre
    /// el bloqueo de red):
    /// - NavigationStarting: scriptlets de la URL destino inyectados a
    ///   document-start vía AddScriptToExecuteOnDocumentCreated (YouTube,
    ///   anti-adblock). Se reemplaza el script de la navegación anterior.
    /// - DOMContentLoaded: CSS con los hide_selectors de las listas (##)
    ///   para ocultar contenedores/restos que el bloqueo de red no toca.
    fn hook_cosmetics(
        &self,
        core: &ICoreWebView2,
        adblock: Arc<Adblock>,
    ) -> Result<(), webview2_com::Error> {
        let script_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        {
            let adblock = Arc::clone(&adblock);
            let script_id = Rc::clone(&script_id);
            let handler = NavigationStartingEventHandler::create(Box::new(move |webview, args| {
                let (Some(webview), Some(args)) = (webview, args) else {
                    return Ok(());
                };
                unsafe {
                    let mut uri_pw = PWSTR::null();
                    args.Uri(&mut uri_pw)?;
                    let uri = webview2_com::take_pwstr(uri_pw);

                    if let Some(prev) = script_id.borrow_mut().take() {
                        let prev = HSTRING::from(prev);
                        let _ =
                            webview.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(prev.as_ptr()));
                    }
                    let js = adblock.scriptlets_for(&uri);
                    if !js.is_empty() {
                        let slot = Rc::clone(&script_id);
                        let completed = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                            Box::new(move |error_code, id| {
                                error_code?;
                                *slot.borrow_mut() = Some(id);
                                Ok(())
                            }),
                        );
                        let js = HSTRING::from(js);
                        webview
                            .AddScriptToExecuteOnDocumentCreated(PCWSTR(js.as_ptr()), &completed)?;
                    }
                }
                Ok(())
            }));
            let mut token: i64 = 0;
            unsafe {
                core.add_NavigationStarting(&handler, &mut token)?;
            }
        }

        let core2: ICoreWebView2_2 = core.cast().map_err(webview2_com::Error::WindowsError)?;
        let handler = DOMContentLoadedEventHandler::create(Box::new(move |webview, _args| {
            let Some(webview) = webview else {
                return Ok(());
            };
            unsafe {
                let src = source_url(&webview);
                let css = adblock.cosmetic_css_for(&src);
                if !css.is_empty() {
                    let js = format!(
                        "(function(){{var s=document.createElement('style');s.textContent={};document.documentElement.appendChild(s);}})();",
                        serde_json::to_string(&css).unwrap_or_default()
                    );
                    let js = HSTRING::from(js);
                    let completed = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
                    webview.ExecuteScript(PCWSTR(js.as_ptr()), &completed)?;
                }
            }
            Ok(())
        }));
        let mut token: i64 = 0;
        unsafe {
            core2.add_DOMContentLoaded(&handler, &mut token)?;
        }
        Ok(())
    }

    /// Plan A del vault: WebResourceRequested intercepta cada request de red;
    /// adblock.rs decide; bloquear = responder 403 vacío sin salir a la red.
    fn hook_adblock(
        &self,
        core: &ICoreWebView2,
        adblock: Arc<Adblock>,
        counter: Arc<AtomicU32>,
    ) -> Result<(), webview2_com::Error> {
        unsafe {
            core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        }
        let env = self.environment.clone();
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |webview, args| {
            let (Some(webview), Some(args)) = (webview, args) else {
                return Ok(());
            };
            unsafe {
                let request = args.Request()?;
                let mut uri_pw = PWSTR::null();
                request.Uri(&mut uri_pw)?;
                let uri = webview2_com::take_pwstr(uri_pw);
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                args.ResourceContext(&mut ctx)?;
                let source = source_url(&webview);
                if adblock.should_block(&uri, &source, context_type(ctx)) {
                    let response =
                        env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                    args.SetResponse(&response)?;
                    counter.fetch_add(1, Ordering::Relaxed);
                }
            }
            Ok(())
        }));
        let mut token: i64 = 0;
        unsafe {
            core.add_WebResourceRequested(&handler, &mut token)?;
        }
        Ok(())
    }

    fn hook_accelerators(&self, controller: &ICoreWebView2Controller) {
        let tx = self.accel_tx.clone();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_ctrl, args| {
            let Some(args) = args else { return Ok(()) };
            unsafe {
                let mut kind = Default::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

                let accel = match (ctrl, alt, vk) {
                    (true, false, 0x4E) if shift => Some(Accel::NewPrivate), // Ctrl+Shift+N
                    (true, false, 0x54) => Some(Accel::NewTab),              // Ctrl+T
                    (true, false, 0x57) => Some(Accel::CloseTab),            // Ctrl+W
                    (true, false, 0x09) if shift => Some(Accel::PrevTab),    // Ctrl+Shift+Tab
                    (true, false, 0x09) => Some(Accel::NextTab),             // Ctrl+Tab
                    (true, false, 0x4C) => Some(Accel::FocusBar),            // Ctrl+L
                    (true, false, 0x48) => Some(Accel::History),             // Ctrl+H
                    (true, false, 0x44) => Some(Accel::Bookmark),            // Ctrl+D
                    (true, false, 0x42) if shift => Some(Accel::Bookmarks),  // Ctrl+Shift+B
                    (true, false, 0x52) => Some(Accel::Reload),              // Ctrl+R
                    (true, false, 0xBC) => Some(Accel::Settings),            // Ctrl+,
                    (true, false, 0x4B) if !shift => Some(Accel::Palette),   // Ctrl+K
                    (true, false, 0x50) if shift => Some(Accel::Palette),    // Ctrl+Shift+P
                    (false, false, 0x74) => Some(Accel::Reload),             // F5
                    (false, true, 0x25) => Some(Accel::Back),                // Alt+←
                    (false, true, 0x27) => Some(Accel::Forward),             // Alt+→
                    (true, false, n @ 0x31..=0x39) => {
                        Some(Accel::GotoTab((n - 0x31) as usize)) // Ctrl+1..9
                    }
                    _ => None,
                };
                if let Some(accel) = accel {
                    args.SetHandled(true)?;
                    let _ = tx.send(accel);
                }
            }
            Ok(())
        }));
        let mut token: i64 = 0;
        unsafe {
            let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
        }
    }
}

/// Mapea el contexto de recurso de WebView2 al tipo que entiende adblock-rust.
fn context_type(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match ctx {
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xhr",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xhr",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        _ => "other",
    }
}

/// Favicon vía la API nativa de WebView2 (sin llamadas a terceros): al cambiar,
/// se pide el PNG y se deja en la ranura para que la UI lo decodifique.
fn hook_favicon(core: &ICoreWebView2, slot: FaviconSlot) -> Result<(), webview2_com::Error> {
    let wv15: ICoreWebView2_15 = core.cast().map_err(webview2_com::Error::WindowsError)?;
    let wv_for_get = wv15.clone();
    let handler = FaviconChangedEventHandler::create(Box::new(move |_sender, _args| {
        let slot = Arc::clone(&slot);
        let completed = GetFaviconCompletedHandler::create(Box::new(move |_hr, stream| {
            if let Some(stream) = stream {
                let bytes = read_stream(&stream);
                if !bytes.is_empty() {
                    *slot.lock().unwrap() = Some(bytes);
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = wv_for_get.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &completed);
        }
        Ok(())
    }));
    let mut token: i64 = 0;
    unsafe {
        wv15.add_FaviconChanged(&handler, &mut token)?;
    }
    Ok(())
}

/// Lee un IStream COM completo a un vector de bytes.
fn read_stream(stream: &IStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let mut read: u32 = 0;
        unsafe {
            let _ = stream.Read(
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                buf.len() as u32,
                Some(&mut read),
            );
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&buf[..read as usize]);
    }
    out
}

/// Borra las cookies del sitio (host de `uri`). Best-effort: enumera y borra.
pub fn clear_site_cookies(core: &ICoreWebView2, uri: &str) {
    let Ok(c2) = core.cast::<ICoreWebView2_2>() else {
        return;
    };
    let cm = match unsafe { c2.CookieManager() } {
        Ok(cm) => cm,
        Err(_) => return,
    };
    let cm2 = cm.clone();
    let uri_owned = uri.to_owned();
    let handler = GetCookiesCompletedHandler::create(Box::new(move |_hr, list| {
        if let Some(list) = list {
            unsafe {
                let mut count = 0u32;
                let _ = list.Count(&mut count);
                for i in 0..count {
                    if let Ok(cookie) = list.GetValueAtIndex(i) {
                        let mut name_pw = PWSTR::null();
                        if cookie.Name(&mut name_pw).is_ok() {
                            let name = webview2_com::take_pwstr(name_pw);
                            let nh = HSTRING::from(name);
                            let uh = HSTRING::from(uri_owned.clone());
                            let _ = cm2.DeleteCookies(PCWSTR(nh.as_ptr()), PCWSTR(uh.as_ptr()));
                        }
                    }
                }
            }
        }
        Ok(())
    }));
    let uri_h = HSTRING::from(uri);
    unsafe {
        let _ = cm.GetCookies(PCWSTR(uri_h.as_ptr()), &handler);
    }
}

pub fn navigate(core: &ICoreWebView2, url: &str) {
    let h = HSTRING::from(url);
    unsafe {
        let _ = core.Navigate(PCWSTR(h.as_ptr()));
    }
}

/// Suspende la WebView (TrySuspend de ICoreWebView2_3): libera memoria del
/// renderer preservando el estado (scroll, formularios). Solo funciona si la
/// vista NO es visible — por eso se aplica a pestañas inactivas.
pub fn suspend(core: &ICoreWebView2) {
    let Ok(c3) = core.cast::<ICoreWebView2_3>() else {
        return;
    };
    let handler = TrySuspendCompletedHandler::create(Box::new(|_hr, _ok| Ok(())));
    phase(23); // TrySuspend
    unsafe {
        let _ = c3.TrySuspend(&handler);
    }
    phase(4);
}

/// Escala de rasterización del controller (ICoreWebView2Controller3): baja la
/// resolución de render bajo presión de RAM (menos memoria de GPU/composición,
/// contenido algo más borroso). API confirmada por el doc del IDE (P3).
pub fn set_rasterization_scale(controller: &ICoreWebView2Controller, scale: f64) {
    if let Ok(c3) = controller.cast::<ICoreWebView2Controller3>() {
        unsafe {
            let _ = c3.SetRasterizationScale(scale);
        }
    }
}

/// Reanuda una WebView suspendida (Resume). Instantáneo, conserva el estado.
pub fn resume(core: &ICoreWebView2) {
    let Ok(c3) = core.cast::<ICoreWebView2_3>() else {
        return;
    };
    unsafe {
        let _ = c3.Resume();
    }
}

pub fn navigate_to_string(core: &ICoreWebView2, html: &str) {
    let h = HSTRING::from(html);
    unsafe {
        let _ = core.NavigateToString(PCWSTR(h.as_ptr()));
    }
}

pub fn source_url(core: &ICoreWebView2) -> String {
    unsafe {
        let mut s = PWSTR::null();
        if core.Source(&mut s).is_ok() {
            webview2_com::take_pwstr(s)
        } else {
            String::new()
        }
    }
}

pub fn document_title(core: &ICoreWebView2) -> String {
    unsafe {
        let mut s = PWSTR::null();
        if core.DocumentTitle(&mut s).is_ok() {
            webview2_com::take_pwstr(s)
        } else {
            String::new()
        }
    }
}
