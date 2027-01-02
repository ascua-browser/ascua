//! Motor WebView2: única frontera con webview2-com (regla de Arquitectura.md):
//! creación de environment/controllers, helpers COM y captura de atajos
//! de teclado dentro del WebView (AcceleratorKeyPressed). Nada de egui ni SQLite.
//!
//! La aplicación lo usa solo a través de `Motor` y `Vista` (mod.rs).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COLOR, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON, COREWEBVIEW2_DOWNLOAD_STATE,
    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DENY,
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST, CreateCoreWebView2EnvironmentWithOptions,
    ICoreWebView2, ICoreWebView2_2, ICoreWebView2_3, ICoreWebView2_4, ICoreWebView2_8,
    ICoreWebView2_9, ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2Controller,
    ICoreWebView2Controller2, ICoreWebView2Controller3, ICoreWebView2Deferral,
    ICoreWebView2DownloadOperation, ICoreWebView2Environment, ICoreWebView2Environment8,
    ICoreWebView2Environment10, ICoreWebView2EnvironmentOptions,
    ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2PermissionRequestedEventArgs,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    BytesReceivedChangedEventHandler, CallDevToolsProtocolMethodCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, ContentLoadingEventHandler,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DOMContentLoadedEventHandler,
    DownloadStartingEventHandler, ExecuteScriptCompletedHandler, FaviconChangedEventHandler,
    GetCookiesCompletedHandler, GetFaviconCompletedHandler,
    IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler, StateChangedEventHandler,
    TrySuspendCompletedHandler, WebResourceRequestedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::System::Com::IStream;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::core::{BOOL, Error as WinError, HSTRING, Interface, PCWSTR, PWSTR, w};

use super::paginas::{self, NEWTAB_URL, PRIVATE_NEWTAB_URL, newtab_html, private_html};
use super::{
    Atajo, AvisoSeguridad, Capacidades, ClavePermiso, ErrorMotor, EventoMotor, FalloProceso,
    FaviconSlot, Motor, NuevaVista, PermisoPendiente, PermisoRecordado, PeticionVentana, TemaVista,
    TipoFallo, TipoMotor, Vista, Zona,
};
use crate::adblock::{Adblock, host_of};
use crate::asistente::Asistente;
use crate::diagnostico::{log, now_ms, phase};
use crate::downloads::{self, Estado, EventoDescarga, Motivo};
use crate::i18n::{self, Idioma, Permiso};
use crate::registro;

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

/// Tipo de permiso de WebView2 como lo entiende la interfaz.
fn permiso_de(kind: i32) -> Permiso {
    let k = COREWEBVIEW2_PERMISSION_KIND(kind);
    if k == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
        Permiso::Ubicacion
    } else if k == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
        Permiso::Camara
    } else if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
        Permiso::Microfono
    } else if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
        Permiso::Notificaciones
    } else if k == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
        Permiso::Portapapeles
    } else {
        Permiso::Otro
    }
}

/// Permisos recordados para un sitio.
fn remembered_for(origin: &str) -> Vec<PermisoRecordado> {
    PERM_REMEMBER.with(|m| {
        m.borrow()
            .iter()
            .filter(|((o, _), _)| o == origin)
            .map(|((_, k), v)| PermisoRecordado {
                clave: ClavePermiso(*k),
                permiso: permiso_de(*k),
                permitido: *v,
            })
            .collect()
    })
}

/// Olvida un permiso recordado (el sitio volverá a preguntar).
fn forget_permission(origin: &str, kind: i32) {
    PERM_REMEMBER.with(|m| {
        m.borrow_mut().remove(&(origin.to_owned(), kind));
    });
}

/// Registra una decisión de permiso recordada (para cargar desde storage o UI).
fn set_remembered(origin: &str, kind: i32, allow: bool) {
    PERM_REMEMBER.with(|m| {
        m.borrow_mut().insert((origin.to_owned(), kind), allow);
    });
}

/// Permisos pendientes de resolver (para la UI).
fn pending_permissions() -> Vec<PermisoPendiente> {
    PERM_PENDING.with(|p| {
        p.borrow()
            .iter()
            .map(|x| PermisoPendiente {
                id: x.id,
                permiso: permiso_de(x.kind),
                origen: x.origin.clone(),
            })
            .collect()
    })
}

/// Resuelve un permiso (Allow/Deny) y opcionalmente lo recuerda para ese sitio+tipo.
fn resolve_permission(id: u64, allow: bool, remember: bool) {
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

thread_local! {
    static NEWWIN_PENDING: RefCell<Vec<PendingNewWindow>> = const { RefCell::new(Vec::new()) };
    static NEWWIN_NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static PROC_FAILED: RefCell<Vec<FalloProceso>> = const { RefCell::new(Vec::new()) };
    /// Pestañas cuya página ha pedido cerrarse.
    static CIERRES: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Ventanas nuevas pendientes de resolver (para la UI). Cada pedido sale UNA
/// sola vez aunque la UI vuelva a preguntar antes de resolverlo: crear el
/// controller del popup bombea mensajes y puede reentrar un frame; sin esta
/// marca se abriría el mismo popup en bucle. El pedido sigue en la cola hasta
/// `resolve_new_window` para no perder su deferral.
fn take_new_windows() -> Vec<PeticionVentana> {
    NEWWIN_PENDING.with(|p| {
        p.borrow_mut()
            .iter_mut()
            .filter(|x| !x.delivered)
            .map(|x| {
                x.delivered = true;
                PeticionVentana {
                    id: x.id,
                    url: x.uri.clone(),
                    privada: x.private,
                    abridora: x.opener,
                }
            })
            .collect()
    })
}

/// Resuelve una ventana nueva pendiente: si `core` es `Some`, la asocia como
/// el WebView2 destino del popup (SetNewWindow) para que la relación opener
/// siga viva (necesario para popups de OAuth). Con `None` el popup queda
/// bloqueado silenciosamente — preferible a una ventana suelta.
fn resolve_new_window(id: u64, core: Option<&ICoreWebView2>) {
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
fn take_process_failures() -> Vec<FalloProceso> {
    PROC_FAILED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

/// Si una ventana nueva con esa dirección puede llegar a tener contenido.
/// Chromium no deja que una página lleve una ventana a `data:`: abrirla dejaría
/// una pestaña en blanco, y al restaurar la sesión la cargaría Ascua.
fn admite_ventana_nueva(uri: &str) -> bool {
    !uri.trim_start()
        .get(..5)
        .is_some_and(|esquema| esquema.eq_ignore_ascii_case("data:"))
}

/// Registra NewWindowRequested: target=_blank / window.open. Si no lo inició
/// el usuario (popup no solicitado) o va a `data:`, se bloquea de inmediato como
/// hace Chrome. Si no, se encola con un deferral para que la UI decida (abrir
/// como tab).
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
                    "NewWindowRequested BLOQUEADO (no iniciado por usuario) uri={}",
                    registro::direccion(&uri, private)
                ));
                args.SetHandled(true)?;
                return Ok(());
            }
            if !admite_ventana_nueva(&uri) {
                log("NewWindowRequested BLOQUEADO (data:)");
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
                "NewWindowRequested id={id} opener={tab_id} private={private} uri={}",
                registro::direccion(&uri, private)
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

/// Tras cada carga de una ventana emergente, apunta en `enlazada` si la página
/// conserva `window.opener`.
fn hook_enlace(core: &ICoreWebView2, enlazada: Arc<AtomicBool>) -> Result<(), webview2_com::Error> {
    let fuente = core.clone();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut bien = BOOL(0);
        // SAFETY: argumentos vivos durante el evento; `bien` es local.
        unsafe { args.IsSuccess(&mut bien)? };
        // Una página de error no dice nada de la relación.
        if !bien.as_bool() {
            return Ok(());
        }
        let enlazada = Arc::clone(&enlazada);
        let apunta = ExecuteScriptCompletedHandler::create(Box::new(move |hr, respuesta| {
            if hr.is_ok() {
                enlazada.store(respuesta != "false", Ordering::Relaxed);
            }
            Ok(())
        }));
        // SAFETY: vista viva durante su propio evento.
        unsafe { fuente.ExecuteScript(w!("window.opener !== null"), &apunta) }?;
        Ok(())
    }));
    let mut token: i64 = 0;
    // SAFETY: registro sobre una vista viva, en su hilo.
    unsafe {
        core.add_NavigationCompleted(&handler, &mut token)?;
    }
    Ok(())
}

/// Registra WindowCloseRequested (`window.close()`). La vista no se cierra aquí,
/// dentro de su propio evento: se encola para que lo haga la interfaz.
fn hook_window_close(core: &ICoreWebView2, tab_id: u64) -> Result<(), webview2_com::Error> {
    let handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        log(&format!("WindowCloseRequested pestaña={tab_id}"));
        CIERRES.with(|c| c.borrow_mut().push(tab_id));
        Ok(())
    }));
    let mut token: i64 = 0;
    // SAFETY: registro sobre una vista viva, en su hilo.
    unsafe {
        core.add_WindowCloseRequested(&handler, &mut token)?;
    }
    Ok(())
}

/// Registra ProcessFailed (RNF-05): mapea el tipo de WebView2 al enum propio
/// y lo encola para que la UI recargue la pestaña o recree el motor.
fn hook_process_failed(core: &ICoreWebView2, tab_id: u64) -> Result<(), webview2_com::Error> {
    let handler = ProcessFailedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            let mapped = if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                TipoFallo::MotorCaido
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                TipoFallo::RenderizadorCaido
            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE {
                TipoFallo::RenderizadorColgado
            } else {
                TipoFallo::Otro
            };
            PROC_FAILED.with(|p| {
                p.borrow_mut().push(FalloProceso {
                    pestana: tab_id,
                    tipo: mapped,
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

// ---- Descargas ----
// Mismo patrón que permisos y popups: las COM son !Send y sus eventos llegan al
// hilo UI, así que las operaciones vivas y la cola de eventos son thread-locals.

struct DescargaActiva {
    op: ICoreWebView2DownloadOperation,
    /// WebView que la inició: cerrarlo antes de que acabe la mataría.
    origen: Option<ICoreWebView2>,
    url: String,
    /// Máximo de bytes que ha dado la operación, para reconocer un reinicio.
    recibidos: u64,
    ruta: PathBuf,
    /// Operaciones de antes de un reinicio. No se sueltan mientras la descarga
    /// viva: hacerlo dejaría muda también a la nueva.
    anteriores: Vec<ICoreWebView2DownloadOperation>,
    /// Desde cuándo tiene todos los bytes sin darse por terminada.
    completa_desde: Option<u64>,
    /// Ya se ha avisado de que está retenida.
    retenida: bool,
    /// Se le ocultó el diálogo de WebView2, así que no sale en él.
    oculta: bool,
}

/// Descarga que ha reiniciado: id, ruta y operaciones previas.
type Reinicio = (u64, PathBuf, Vec<ICoreWebView2DownloadOperation>);

thread_local! {
    static DESCARGAS: RefCell<HashMap<u64, DescargaActiva>> = RefCell::new(HashMap::new());
    static DESCARGA_EVENTOS: RefCell<Vec<EventoDescarga>> = const { RefCell::new(Vec::new()) };
    static DESCARGA_NEXT_ID: Cell<u64> = const { Cell::new(1) };
    /// WebViews de pestañas ya cerradas que aún tienen descargas vivas.
    static RETENIDOS: RefCell<Vec<VistaWebView2>> = const { RefCell::new(Vec::new()) };
    /// Pestañas (por id) en las que ha llegado a cargarse algún documento.
    static CON_PAGINA: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    /// Pestañas abiertas solo para una navegación que acabó en descarga.
    static SOLO_DESCARGA: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    /// Direcciones que la próxima vez se descargan con el diálogo a la vista.
    static CON_AVISO: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Mantiene `cargando` mientras dura la navegación de la página.
fn hook_carga(core: &ICoreWebView2, cargando: Arc<AtomicBool>) -> Result<(), webview2_com::Error> {
    // La navegación en curso: el final de una que otra ha interrumpido no
    // apaga el indicador.
    let actual = Rc::new(Cell::new(0u64));
    let mut token: i64 = 0;
    let (en_curso, indicador) = (Rc::clone(&actual), Arc::clone(&cargando));
    let empieza = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut id = 0u64;
            // SAFETY: argumentos vivos durante el evento; `id` es local.
            unsafe { args.NavigationId(&mut id)? };
            en_curso.set(id);
            indicador.store(true, Ordering::Relaxed);
        }
        Ok(())
    }));
    let termina = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut id = 0u64;
            // SAFETY: como arriba.
            unsafe { args.NavigationId(&mut id)? };
            if id == actual.get() {
                cargando.store(false, Ordering::Relaxed);
            }
        }
        Ok(())
    }));
    // SAFETY: registro sobre una vista viva, en su hilo.
    unsafe {
        core.add_NavigationStarting(&empieza, &mut token)?;
        core.add_NavigationCompleted(&termina, &mut token)?;
    }
    Ok(())
}

/// Mantiene `sonando` mientras el documento emite audio. Un runtime sin
/// ICoreWebView2_8 devuelve error y la pestaña nunca figura como sonando.
fn hook_audio(core: &ICoreWebView2, sonando: Arc<AtomicBool>) -> Result<(), webview2_com::Error> {
    let c8: ICoreWebView2_8 = core.cast().map_err(webview2_com::Error::WindowsError)?;
    let fuente = c8.clone();
    let handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
        let mut suena = BOOL(0);
        // SAFETY: vista viva durante su propio evento; `suena` es local.
        unsafe { fuente.IsDocumentPlayingAudio(&mut suena)? };
        sonando.store(suena.as_bool(), Ordering::Relaxed);
        Ok(())
    }));
    let mut token: i64 = 0;
    // SAFETY: registro sobre una vista viva, en su hilo.
    unsafe {
        c8.add_IsDocumentPlayingAudioChanged(&handler, &mut token)?;
    }
    Ok(())
}

/// Mantiene `completa` mientras un elemento de la página pide pantalla completa.
fn hook_pantalla_completa(
    core: &ICoreWebView2,
    completa: Arc<AtomicBool>,
) -> Result<(), webview2_com::Error> {
    let fuente = core.clone();
    let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |_, _| {
        let mut hay = BOOL(0);
        // SAFETY: vista viva durante su propio evento; `hay` es local.
        unsafe { fuente.ContainsFullScreenElement(&mut hay)? };
        completa.store(hay.as_bool(), Ordering::Relaxed);
        Ok(())
    }));
    let mut token: i64 = 0;
    // SAFETY: registro sobre una vista viva, en su hilo.
    unsafe {
        core.add_ContainsFullScreenElementChanged(&handler, &mut token)?;
    }
    Ok(())
}

fn set_muted(core: &ICoreWebView2, silenciada: bool) {
    if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
        // SAFETY: llamada COM sobre una vista viva, en su hilo.
        unsafe {
            let _ = c8.SetIsMuted(silenciada);
        }
    }
}

/// Apunta que la pestaña llega a mostrar una página. Una navegación que acaba en
/// descarga no lanza ContentLoading: solo NavigationCompleted sin éxito.
fn hook_pagina(core: &ICoreWebView2, tab_id: u64) -> Result<(), webview2_com::Error> {
    let handler = ContentLoadingEventHandler::create(Box::new(move |_, _| {
        CON_PAGINA.with(|p| p.borrow_mut().insert(tab_id));
        Ok(())
    }));
    let mut token: i64 = 0;
    unsafe {
        core.add_ContentLoading(&handler, &mut token)?;
    }
    Ok(())
}

/// Pestañas sin página que hay que cerrar porque su navegación era una descarga.
fn take_download_only_tabs() -> Vec<u64> {
    SOLO_DESCARGA.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

fn tiene_descargas(core: &ICoreWebView2) -> bool {
    DESCARGAS.with(|d| d.borrow().values().any(|a| a.origen.as_ref() == Some(core)))
}

/// Cierra el WebView de una pestaña. Si tiene descargas sin terminar, WebView2
/// las cortaría sin avisar: se deja oculto y en blanco hasta que acaben.
fn close_webview(wv: VistaWebView2) {
    if tiene_descargas(&wv.core) {
        unsafe {
            let _ = wv.controller.SetIsVisible(false);
        }
        // En blanco para que la página cerrada no siga haciendo nada (audio…).
        navigate(&wv.core, "about:blank");
        RETENIDOS.with(|r| r.borrow_mut().push(wv));
    } else {
        unsafe {
            let _ = wv.controller.Close();
        }
    }
}

/// Cierra los WebViews retenidos que ya no esperan ninguna descarga.
fn soltar_retenidos() {
    let libres: Vec<VistaWebView2> = RETENIDOS.with(|r| {
        r.borrow_mut()
            .extract_if(.., |wv| !tiene_descargas(&wv.core))
            .collect()
    });
    for wv in libres {
        unsafe {
            let _ = wv.controller.Close();
        }
    }
}

/// Novedades de las descargas desde la última llamada.
fn take_download_events() -> Vec<EventoDescarga> {
    // Fuera de los callbacks de WebView2, que es donde se puede cerrar.
    soltar_retenidos();
    vigilar_retenidas();
    DESCARGA_EVENTOS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

/// SmartScreen retiene archivos sin decirlo: la operación sigue "en curso" con
/// todos los bytes recibidos y la API no ofrece otra señal. Se pregunta a la
/// propia operación porque el último aviso de progreso puede no haber llegado.
fn vigilar_retenidas() {
    let ahora = now_ms();
    let vivas: Vec<(u64, ICoreWebView2DownloadOperation)> = DESCARGAS.with(|d| {
        d.borrow()
            .iter()
            .filter(|(_, a)| !a.retenida)
            .map(|(id, a)| (*id, a.op.clone()))
            .collect()
    });
    for (id, op) in vivas {
        let en_curso = estado_de(&op) == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
        let (recibidos, total) = avance(&op);
        let completa = en_curso && total == Some(recibidos);
        let retenida = DESCARGAS.with(|d| {
            let mut d = d.borrow_mut();
            let Some(a) = d.get_mut(&id) else {
                return false;
            };
            a.completa_desde = completa.then(|| a.completa_desde.unwrap_or(ahora));
            a.retenida = downloads::esta_retenida(a.completa_desde, ahora);
            a.retenida
        });
        if retenida {
            avisar_descarga(EventoDescarga::Retenida { id, recibidos });
        }
    }
}

fn avisar_descarga(evento: EventoDescarga) {
    DESCARGA_EVENTOS.with(|e| e.borrow_mut().push(evento));
}

/// Chromium reinicia una descarga cortada (servidor que no admite continuar) y
/// vuelve a lanzar DownloadStarting con otra operación; la anterior se queda muda
/// y a cero. Si la hay, se saca del mapa y la nueva hereda su id y su ruta.
fn reinicio_de(url: &str, origen: Option<&ICoreWebView2>) -> Option<Reinicio> {
    let candidatas: Vec<(u64, ICoreWebView2DownloadOperation)> = DESCARGAS.with(|d| {
        d.borrow()
            .iter()
            .filter(|(_, a)| a.recibidos > 0 && a.url == url && a.origen.as_ref() == origen)
            .map(|(id, a)| (*id, a.op.clone()))
            .collect()
    });
    let (id, _) = candidatas.into_iter().find(|(_, op)| avance(op).0 == 0)?;
    let mut previa = DESCARGAS.with(|d| d.borrow_mut().remove(&id))?;
    previa.anteriores.push(previa.op);
    Some((id, previa.ruta, previa.anteriores))
}

/// Lleva al usuario al aviso de seguridad de la descarga `id` usando el WebView
/// visible. Las descargas con el diálogo oculto no salen en él (comprobado), así
/// que hay que volver a pedirlas sin ocultarlo; una navegación que acaba en
/// descarga no cambia la página.
fn show_security_prompt(core: &ICoreWebView2, id: u64) -> Option<AvisoSeguridad> {
    let (url, oculta) =
        DESCARGAS.with(|d| d.borrow().get(&id).map(|a| (a.url.clone(), a.oculta)))?;
    if !oculta {
        let c9 = core.cast::<ICoreWebView2_9>().ok()?;
        return unsafe { c9.OpenDefaultDownloadDialog() }
            .is_ok()
            .then_some(AvisoSeguridad::Abierto);
    }
    // Solo lo que se puede volver a pedir por su dirección.
    if !url.starts_with("http") || !cancel_download(id) {
        return None;
    }
    CON_AVISO.with(|c| c.borrow_mut().insert(url.clone()));
    navigate(core, &url);
    Some(AvisoSeguridad::Repetida)
}

/// Copia de la operación, para no tener el mapa prestado durante la llamada COM.
fn operacion(id: u64) -> Option<ICoreWebView2DownloadOperation> {
    DESCARGAS.with(|d| d.borrow().get(&id).map(|a| a.op.clone()))
}

fn estado_de(op: &ICoreWebView2DownloadOperation) -> COREWEBVIEW2_DOWNLOAD_STATE {
    let mut estado = COREWEBVIEW2_DOWNLOAD_STATE::default();
    unsafe {
        let _ = op.State(&mut estado);
    }
    estado
}

fn pause_download(id: u64) -> bool {
    operacion(id).is_some_and(|op| {
        estado_de(&op) == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && unsafe { op.Pause() }.is_ok()
    })
}

fn resume_download(id: u64) -> bool {
    operacion(id).is_some_and(|op| {
        let mut puede = BOOL(0);
        unsafe { op.CanResume(&mut puede).is_ok() && puede.as_bool() && op.Resume().is_ok() }
    })
}

/// False si ya había terminado o no se pudo cancelar.
fn cancel_download(id: u64) -> bool {
    let cancelada = operacion(id).is_some_and(|op| {
        estado_de(&op) != COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED && unsafe { op.Cancel() }.is_ok()
    });
    if cancelada {
        DESCARGAS.with(|d| d.borrow_mut().remove(&id));
    }
    cancelada
}

/// Cancela todo lo que siga vivo (al cerrar, o si el motor web ha muerto).
fn cancel_all_downloads() {
    let vivas: Vec<DescargaActiva> =
        DESCARGAS.with(|d| d.borrow_mut().drain().map(|(_, a)| a).collect());
    for activa in vivas {
        unsafe {
            let _ = activa.op.Cancel();
        }
    }
    soltar_retenidos();
}

/// Carpeta que WebView2 usa para proponer nombres; se comparte por perfil.
fn set_profile_download_dir(core: &ICoreWebView2, carpeta: &Path) {
    let Ok(c13) = core.cast::<ICoreWebView2_13>() else {
        return;
    };
    let carpeta = HSTRING::from(carpeta.as_os_str());
    unsafe {
        if let Ok(perfil) = c13.Profile() {
            let _ = perfil.SetDefaultDownloadFolderPath(&carpeta);
        }
    }
}

/// Bytes recibidos y total (si el servidor lo dice).
fn avance(op: &ICoreWebView2DownloadOperation) -> (u64, Option<u64>) {
    let (mut recibidos, mut total) = (0i64, 0i64);
    unsafe {
        let _ = op.BytesReceived(&mut recibidos);
        let _ = op.TotalBytesToReceive(&mut total);
    }
    (recibidos.max(0) as u64, (total > 0).then_some(total as u64))
}

/// Traduce el motivo de interrupción de WebView2.
fn motivo_interrupcion(motivo: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> Motivo {
    use webview2_com::Microsoft::Web::WebView2::Win32 as wv;
    match motivo {
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => Motivo::AccesoDenegado,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => Motivo::DiscoLleno,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG => Motivo::NombreLargo,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE => Motivo::ArchivoGrande,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS => Motivo::ArchivoMalicioso,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => {
            Motivo::Bloqueada
        }
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED => Motivo::SinConexion,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT => Motivo::TiempoAgotado,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_INVALID_REQUEST => Motivo::Red,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED => {
            Motivo::ServidorNoPermite
        }
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM => {
            Motivo::Certificado
        }
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_SHORT => Motivo::Incompleto,
        wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE
        | wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CROSS_ORIGIN_REDIRECT => {
            Motivo::Servidor
        }
        _ => Motivo::Otro,
    }
}

/// Cambio de estado de una operación: avisa y suelta las que ya no continuarán.
fn cambio_de_estado(id: u64, op: &ICoreWebView2DownloadOperation) {
    use webview2_com::Microsoft::Web::WebView2::Win32 as wv;
    let (recibidos, total) = avance(op);
    let mut reanudable = false;
    let mut viva = true;
    let estado = match estado_de(op) {
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => Estado::EnCurso,
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => {
            viva = false;
            Estado::Completada
        }
        _ => {
            let mut motivo = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            let mut puede = BOOL(0);
            unsafe {
                let _ = op.InterruptReason(&mut motivo);
                let _ = op.CanResume(&mut puede);
            }
            if motivo == wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                Estado::Pausada
            } else if motivo == wv::COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                viva = false;
                Estado::Cancelada
            } else {
                reanudable = puede.as_bool();
                viva = reanudable;
                Estado::Interrumpida(Some(motivo_interrupcion(motivo).guardado().to_owned()))
            }
        }
    };
    if !viva {
        DESCARGAS.with(|d| d.borrow_mut().remove(&id));
    }
    avisar_descarga(EventoDescarga::Cambio {
        id,
        estado,
        recibidos,
        total,
        reanudable,
    });
}

/// Registra DownloadStarting: oculta el diálogo de WebView2, decide el nombre y
/// la carpeta, y sigue el avance de la operación.
fn hook_downloads(
    core: &ICoreWebView2,
    private: bool,
    tab_id: u64,
    carpeta: Rc<RefCell<PathBuf>>,
) -> Result<(), webview2_com::Error> {
    set_profile_download_dir(core, &carpeta.borrow());
    let core4: ICoreWebView2_4 = core.cast().map_err(webview2_com::Error::WindowsError)?;
    let handler = DownloadStartingEventHandler::create(Box::new(move |origen, args| {
        let Some(args) = args else { return Ok(()) };
        unsafe {
            let op = args.DownloadOperation()?;
            let mut pw = PWSTR::null();
            op.Uri(&mut pw)?;
            let url = webview2_com::take_pwstr(pw);
            let mut pw = PWSTR::null();
            args.ResultFilePath(&mut pw)?;
            let propuesta = webview2_com::take_pwstr(pw);
            let nombre =
                downloads::sanear_nombre(&downloads::nombre_de(&propuesta), i18n::idioma());
            // Diálogo de WebView2 oculto, salvo en ejecutables y scripts, que
            // SmartScreen puede retener y solo desde él se confirman, y en lo que
            // se repite porque se quedó retenido.
            let oculta = !downloads::es_peligroso(&nombre)
                && !CON_AVISO.with(|c| c.borrow_mut().remove(&url));
            args.SetHandled(oculta)?;

            let previa = reinicio_de(&url, origen.as_ref());
            let reinicio = previa.is_some();
            let (id, ruta, anteriores) = match previa {
                Some(previa) => previa,
                None => {
                    let carpeta = carpeta.borrow().clone();
                    let ruta = downloads::ruta_libre(&carpeta, &nombre, |p| {
                        // Ocupada en disco, a medio escribir o reservada por otra.
                        let mut parcial = p.as_os_str().to_owned();
                        parcial.push(".crdownload");
                        p.exists()
                            || Path::new(&parcial).exists()
                            || DESCARGAS.with(|d| d.borrow().values().any(|a| a.ruta == p))
                    });
                    let id = DESCARGA_NEXT_ID.with(|c| {
                        let v = c.get();
                        c.set(v + 1);
                        v
                    });
                    (id, ruta, Vec::new())
                }
            };
            args.SetResultFilePath(&HSTRING::from(ruta.as_os_str()))?;

            let ultimo: Cell<Option<u64>> = Cell::new(None);
            let progreso = BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let ahora = now_ms();
                let (recibidos, total) = avance(&op);
                if downloads::debe_avisar(ultimo.get(), ahora, total == Some(recibidos)) {
                    ultimo.set(Some(ahora));
                    DESCARGAS.with(|d| {
                        if let Some(a) = d.borrow_mut().get_mut(&id) {
                            // El propio reinicio avisa con cero: no olvidar el máximo.
                            a.recibidos = a.recibidos.max(recibidos);
                        }
                    });
                    avisar_descarga(EventoDescarga::Progreso {
                        id,
                        recibidos,
                        total,
                    });
                }
                Ok(())
            }));
            let estado = StateChangedEventHandler::create(Box::new(move |op, _| {
                if let Some(op) = op {
                    cambio_de_estado(id, &op);
                }
                Ok(())
            }));
            let mut token: i64 = 0;
            op.add_BytesReceivedChanged(&progreso, &mut token)?;
            op.add_StateChanged(&estado, &mut token)?;

            avisar_descarga(if reinicio {
                EventoDescarga::Progreso {
                    id,
                    recibidos: 0,
                    total: avance(&op).1,
                }
            } else {
                EventoDescarga::Inicio {
                    id,
                    url: url.clone(),
                    ruta: ruta.to_string_lossy().into_owned(),
                    total: avance(&op).1,
                    privada: private,
                }
            });
            DESCARGAS.with(|d| {
                d.borrow_mut().insert(
                    id,
                    DescargaActiva {
                        op,
                        origen,
                        url,
                        recibidos: 0,
                        ruta,
                        anteriores,
                        completa_desde: None,
                        retenida: false,
                        oculta,
                    },
                )
            });
            if !CON_PAGINA.with(|p| p.borrow().contains(&tab_id)) {
                SOLO_DESCARGA.with(|s| s.borrow_mut().push(tab_id));
            }
        }
        Ok(())
    }));
    let mut token: i64 = 0;
    unsafe {
        core4.add_DownloadStarting(&handler, &mut token)?;
    }
    Ok(())
}

fn ejecutar_js(core: &ICoreWebView2, js: &str) {
    let js = HSTRING::from(js);
    let completed = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = core.ExecuteScript(PCWSTR(js.as_ptr()), &completed);
    }
}

/// Vista de página sobre un controller de WebView2.
struct VistaWebView2 {
    controller: ICoreWebView2Controller,
    core: ICoreWebView2,
}

pub(super) struct MotorWebView2 {
    environment: ICoreWebView2Environment,
    hwnd: HWND,
    accel_tx: Sender<Atajo>,
    accel_rx: Receiver<Atajo>,
    /// Buscador que se inyecta en las páginas internas que se creen.
    search_template: RefCell<String>,
    /// Carpeta de destino de las descargas, compartida con los manejadores.
    download_dir: Rc<RefCell<PathBuf>>,
    /// Si se captura el atajo del asistente, compartido con los manejadores.
    atajo_asistente: Rc<Cell<bool>>,
    /// Asistente que enlazan las nuevas pestañas.
    acceso_asistente: Cell<Option<&'static Asistente>>,
}

impl MotorWebView2 {
    /// `renderer_limit` es el valor de `--renderer-process-limit`; solo cuenta
    /// al crear el entorno.
    pub(super) fn new(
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
            accel_rx,
            search_template: RefCell::new(search_template.to_owned()),
            download_dir: Rc::default(),
            atajo_asistente: Rc::default(),
            acceso_asistente: Cell::new(None),
        })
    }

    /// Ids de los procesos de WebView2 de este entorno (navegador, render,
    /// GPU y utilidades; no el de informes de fallos).
    fn process_ids(&self) -> Result<Vec<u32>, webview2_com::Error> {
        // SAFETY: llamadas COM sobre el entorno desde su hilo (el de la UI);
        // los punteros de salida son variables locales.
        unsafe {
            let env8: ICoreWebView2Environment8 = self
                .environment
                .cast()
                .map_err(webview2_com::Error::WindowsError)?;
            let procesos = env8.GetProcessInfos()?;
            let mut total = 0u32;
            procesos.Count(&mut total)?;
            let mut ids = Vec::with_capacity(total as usize);
            for i in 0..total {
                let mut id = 0i32;
                procesos.GetValueAtIndex(i)?.ProcessId(&mut id)?;
                ids.push(id as u32);
            }
            Ok(ids)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_webview_inner(
        &self,
        bounds: RECT,
        adblock: Arc<Adblock>,
        blocked_counter: Arc<AtomicU32>,
        favicon_slot: FaviconSlot,
        cargando: Arc<AtomicBool>,
        sonando: Arc<AtomicBool>,
        pantalla_completa: Arc<AtomicBool>,
        lateral: bool,
        tema: Option<TemaVista>,
        muted: bool,
        private: bool,
        tab_id: u64,
        enlazada: Arc<AtomicBool>,
        navigate_to: Option<&str>,
    ) -> Result<VistaWebView2, webview2_com::Error> {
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

        self.hook_accelerators(&controller, lateral);

        let core = unsafe {
            controller.SetBounds(bounds)?;
            controller.SetIsVisible(true)?;
            controller.CoreWebView2()?
        };
        self.hook_adblock(&core, Arc::clone(&adblock), blocked_counter, private)?;
        self.hook_cosmetics(&core, adblock)?;
        let _ = hook_favicon(&core, favicon_slot);
        let _ = hook_carga(&core, cargando);
        let _ = hook_audio(&core, sonando);
        let _ = hook_pantalla_completa(&core, pantalla_completa);
        // Antes de navegar: una pestaña silenciada no llega a sonar.
        if muted {
            set_muted(&core, true);
        }
        let _ = hook_permissions(&core);
        let _ = hook_new_window(&core, private, tab_id);
        let _ = hook_window_close(&core, tab_id);
        // Sin dirección inicial solo nacen las ventanas emergentes.
        if navigate_to.is_none() {
            let _ = hook_enlace(&core, enlazada);
        }
        let _ = hook_process_failed(&core, tab_id);
        let _ = hook_pagina(&core, tab_id);
        let _ = hook_downloads(&core, private, tab_id, Rc::clone(&self.download_dir));
        phase(22); // navegación inicial
        if let Some(url) = navigate_to {
            if url == NEWTAB_URL {
                let buscador = self.search_template.borrow();
                let acceso = self.acceso_asistente.get();
                navigate_to_string(&core, &newtab_html(&buscador, i18n::idioma(), acceso));
            } else if url == PRIVATE_NEWTAB_URL {
                let buscador = self.search_template.borrow();
                navigate_to_string(&core, &private_html(&buscador, i18n::idioma()));
            } else if let Some(tema) = tema {
                navegar_con_tema(&controller, &core, tema, url);
            } else {
                navigate(&core, url);
            }
        }
        Ok(VistaWebView2 { controller, core })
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
        private: bool,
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
                if adblock.should_block(&uri, &source, context_type(ctx), private) {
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

    fn hook_accelerators(&self, controller: &ICoreWebView2Controller, lateral: bool) {
        let tx = self.accel_tx.clone();
        let asistente = Rc::clone(&self.atajo_asistente);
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

                // En el panel del asistente, Escape sigue llegando a su web
                // (para cerrar lo que tenga abierto) y además avisa.
                if lateral && !ctrl && !alt && vk == 0x1B {
                    let _ = tx.send(Atajo::LeavePanel);
                    return Ok(());
                }
                let accel = match (ctrl, alt, vk) {
                    (true, false, 0x45) if shift && asistente.get() => Some(Atajo::Assistant), // Ctrl+Shift+E
                    (true, false, 0x4E) if shift => Some(Atajo::NewPrivate), // Ctrl+Shift+N
                    (true, false, 0x41) if shift => Some(Atajo::SearchTabs), // Ctrl+Shift+A
                    (true, false, 0x54) => Some(Atajo::NewTab),              // Ctrl+T
                    (true, false, 0x57) => Some(Atajo::CloseTab),            // Ctrl+W
                    (true, false, 0x09) if shift => Some(Atajo::PrevTab),    // Ctrl+Shift+Tab
                    (true, false, 0x09) => Some(Atajo::NextTab),             // Ctrl+Tab
                    (true, false, 0x4C) if shift => Some(Atajo::ToggleColumn), // Ctrl+Shift+L
                    (true, false, 0x4C) => Some(Atajo::FocusBar),            // Ctrl+L
                    (true, false, 0x48) => Some(Atajo::History),             // Ctrl+H
                    (true, false, 0x4A) => Some(Atajo::Downloads),           // Ctrl+J
                    (true, false, 0x4D) if !shift => Some(Atajo::ToggleMute), // Ctrl+M
                    (true, false, 0x44) => Some(Atajo::Bookmark),            // Ctrl+D
                    (true, false, 0x42) if shift => Some(Atajo::Bookmarks),  // Ctrl+Shift+B
                    (true, false, 0x52) => Some(Atajo::Reload),              // Ctrl+R
                    (true, false, 0xBC) => Some(Atajo::Settings),            // Ctrl+,
                    (true, false, 0x4B) if !shift => Some(Atajo::Palette),   // Ctrl+K
                    (true, false, 0x50) if shift => Some(Atajo::Palette),    // Ctrl+Shift+P
                    (false, false, 0x74) => Some(Atajo::Reload),             // F5
                    (false, true, 0x25) => Some(Atajo::Back),                // Alt+←
                    (false, true, 0x27) => Some(Atajo::Forward),             // Alt+→
                    (true, false, n @ 0x31..=0x39) => {
                        Some(Atajo::GotoTab((n - 0x31) as usize)) // Ctrl+1..9
                    }
                    _ => None,
                };
                // Recargar, atrás y adelante, en el panel, son cosa suya.
                let accel = accel.filter(|a| {
                    !(lateral && matches!(a, Atajo::Reload | Atajo::Back | Atajo::Forward))
                });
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
fn clear_site_cookies(core: &ICoreWebView2, uri: &str) {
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

fn navigate(core: &ICoreWebView2, url: &str) {
    let h = HSTRING::from(url);
    unsafe {
        let _ = core.Navigate(PCWSTR(h.as_ptr()));
    }
}

/// Parámetros de `Emulation.setEmulatedMedia` para pedir un esquema de color.
fn parametros_de_esquema(oscuro: bool) -> String {
    let valor = if oscuro { "dark" } else { "light" };
    format!(r#"{{"features":[{{"name":"prefers-color-scheme","value":"{valor}"}}]}}"#)
}

/// Navega pidiendo antes a la web el esquema de color de `tema`, solo en esta
/// vista (el del perfil cambiaría también las pestañas). La navegación espera a
/// que la petición esté hecha, sin bloquear; si falla, se anota y se navega
/// igual.
fn navegar_con_tema(
    controller: &ICoreWebView2Controller,
    core: &ICoreWebView2,
    tema: TemaVista,
    url: &str,
) {
    poner_fondo_mientras_carga(controller, core, tema.fondo);
    let destino = (core.clone(), url.to_owned());
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, _| {
        if let Err(e) = hr {
            crate::diagnostico::log(&format!("panel: sin esquema de color: {e}"));
        }
        navigate(&destino.0, &destino.1);
        Ok(())
    }));
    let parametros = HSTRING::from(parametros_de_esquema(tema.oscuro));
    // SAFETY: llamada COM sobre una vista viva, en su hilo.
    let pedido = unsafe {
        core.CallDevToolsProtocolMethod(
            w!("Emulation.setEmulatedMedia"),
            PCWSTR(parametros.as_ptr()),
            &handler,
        )
    };
    if let Err(e) = pedido {
        crate::diagnostico::log(&format!("panel: sin esquema de color: {e}"));
        navigate(core, url);
    }
}

/// Pinta la vista de `fondo` hasta que acaba la primera carga, para que no
/// destelle en blanco. Después vuelve el blanco: una página sin fondo propio
/// cuenta con él.
fn poner_fondo_mientras_carga(
    controller: &ICoreWebView2Controller,
    core: &ICoreWebView2,
    fondo: (u8, u8, u8),
) {
    let Ok(c2) = controller.cast::<ICoreWebView2Controller2>() else {
        return;
    };
    let color = |(r, g, b): (u8, u8, u8)| COREWEBVIEW2_COLOR {
        A: 255,
        R: r,
        G: g,
        B: b,
    };
    // SAFETY: llamada COM sobre una vista viva, en su hilo.
    if unsafe { c2.SetDefaultBackgroundColor(color(fondo)) }.is_err() {
        return;
    }
    let blanco = color((255, 255, 255));
    let handler = NavigationCompletedEventHandler::create(Box::new(move |_, _| {
        // SAFETY: el controlador vive mientras su vista emite eventos.
        unsafe { c2.SetDefaultBackgroundColor(blanco) }
    }));
    let mut token: i64 = 0;
    // SAFETY: registro sobre una vista viva, en su hilo.
    unsafe {
        let _ = core.add_NavigationCompleted(&handler, &mut token);
    }
}

/// Suspende la WebView (TrySuspend de ICoreWebView2_3): libera memoria del
/// renderer preservando el estado (scroll, formularios). Solo funciona si la
/// vista NO es visible — por eso se aplica a pestañas inactivas.
fn suspend(core: &ICoreWebView2) {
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
fn set_rasterization_scale(controller: &ICoreWebView2Controller, scale: f64) {
    if let Ok(c3) = controller.cast::<ICoreWebView2Controller3>() {
        unsafe {
            let _ = c3.SetRasterizationScale(scale);
        }
    }
}

/// Reanuda una WebView suspendida (Resume). Instantáneo, conserva el estado.
fn resume(core: &ICoreWebView2) {
    let Ok(c3) = core.cast::<ICoreWebView2_3>() else {
        return;
    };
    unsafe {
        let _ = c3.Resume();
    }
}

fn navigate_to_string(core: &ICoreWebView2, html: &str) {
    let h = HSTRING::from(html);
    unsafe {
        let _ = core.NavigateToString(PCWSTR(h.as_ptr()));
    }
}

fn source_url(core: &ICoreWebView2) -> String {
    unsafe {
        let mut s = PWSTR::null();
        if core.Source(&mut s).is_ok() {
            webview2_com::take_pwstr(s)
        } else {
            String::new()
        }
    }
}

fn document_title(core: &ICoreWebView2) -> String {
    unsafe {
        let mut s = PWSTR::null();
        if core.DocumentTitle(&mut s).is_ok() {
            webview2_com::take_pwstr(s)
        } else {
            String::new()
        }
    }
}

impl From<webview2_com::Error> for ErrorMotor {
    fn from(error: webview2_com::Error) -> Self {
        Self::Fallo(error.to_string())
    }
}

impl Motor for MotorWebView2 {
    fn tipo(&self) -> TipoMotor {
        TipoMotor::WebView2
    }

    fn capacidades(&self) -> Capacidades {
        Capacidades {
            descargas: true,
            permisos: true,
            pestanas_privadas: true,
            suspension: true,
            adblock_red: true,
        }
    }

    fn crear_vista(&self, nueva: NuevaVista<'_>) -> Result<Box<dyn Vista>, ErrorMotor> {
        let vista = self.create_webview_inner(
            a_rect(nueva.zona),
            nueva.adblock,
            nueva.bloqueadas,
            nueva.favicon,
            nueva.cargando,
            nueva.sonando,
            nueva.pantalla_completa,
            nueva.lateral,
            nueva.tema,
            nueva.silenciada,
            nueva.privada,
            nueva.pestana,
            nueva.enlazada,
            nueva.url,
        )?;
        Ok(Box::new(vista))
    }

    fn poner_plantilla_busqueda(&self, plantilla: &str) {
        plantilla.clone_into(&mut self.search_template.borrow_mut());
    }

    fn poner_asistente(&self, atajo: bool, acceso: Option<&'static Asistente>) {
        self.atajo_asistente.set(atajo);
        self.acceso_asistente.set(acceso);
    }

    fn poner_carpeta_descargas(&self, carpeta: PathBuf) {
        *self.download_dir.borrow_mut() = carpeta;
    }

    fn ids_de_procesos(&self) -> Option<Vec<u32>> {
        self.process_ids().ok()
    }

    fn atajos(&self) -> Vec<Atajo> {
        self.accel_rx.try_iter().collect()
    }

    fn eventos(&self) -> Vec<EventoMotor> {
        // El orden es parte del comportamiento: la UI los aplica tal cual.
        let mut eventos: Vec<EventoMotor> = take_new_windows()
            .into_iter()
            .map(EventoMotor::VentanaNueva)
            .collect();
        eventos.extend(
            CIERRES
                .with(|c| std::mem::take(&mut *c.borrow_mut()))
                .into_iter()
                .map(EventoMotor::CierrePedido),
        );
        eventos.extend(
            take_download_events()
                .into_iter()
                .map(EventoMotor::Descarga),
        );
        eventos.extend(
            take_download_only_tabs()
                .into_iter()
                .map(EventoMotor::PestanaSoloDescarga),
        );
        eventos.extend(
            take_process_failures()
                .into_iter()
                .map(EventoMotor::FalloProceso),
        );
        eventos
    }

    fn rechazar_ventana_nueva(&self, id: u64) {
        resolve_new_window(id, None);
    }

    fn permisos_pendientes(&self) -> Vec<PermisoPendiente> {
        pending_permissions()
    }

    fn resolver_permiso(&self, id: u64, permitir: bool, recordar: bool) {
        resolve_permission(id, permitir, recordar);
    }

    fn permisos_recordados(&self, origen: &str) -> Vec<PermisoRecordado> {
        remembered_for(origen)
    }

    fn olvidar_permiso(&self, origen: &str, clave: ClavePermiso) {
        forget_permission(origen, clave.0);
    }

    fn recordar_permiso(&self, origen: &str, clave: ClavePermiso, permitir: bool) {
        set_remembered(origen, clave.0, permitir);
    }

    fn pausar_descarga(&self, id: u64) -> bool {
        pause_download(id)
    }

    fn reanudar_descarga(&self, id: u64) -> bool {
        resume_download(id)
    }

    fn cancelar_descarga(&self, id: u64) -> bool {
        cancel_download(id)
    }

    fn cancelar_todas_las_descargas(&self) {
        cancel_all_downloads();
    }
}

impl Vista for VistaWebView2 {
    fn navegar(&self, url: &str) {
        navigate(&self.core, url);
    }

    fn atras(&self) {
        unsafe {
            let _ = self.core.GoBack();
        }
    }

    fn adelante(&self) {
        unsafe {
            let _ = self.core.GoForward();
        }
    }

    fn recargar(&self) {
        unsafe {
            let _ = self.core.Reload();
        }
    }

    fn url(&self) -> String {
        source_url(&self.core)
    }

    fn puede_silenciar(&self) -> bool {
        self.core.cast::<ICoreWebView2_8>().is_ok()
    }

    fn silenciar(&self, silenciada: bool) {
        set_muted(&self.core, silenciada);
    }

    fn titulo(&self) -> String {
        document_title(&self.core)
    }

    fn puede_retroceder(&self) -> bool {
        let mut puede = BOOL::default();
        // SAFETY: vista viva; `puede` es local.
        unsafe { self.core.CanGoBack(&mut puede).is_ok() && puede.as_bool() }
    }

    fn puede_avanzar(&self) -> bool {
        let mut puede = BOOL::default();
        // SAFETY: como arriba.
        unsafe { self.core.CanGoForward(&mut puede).is_ok() && puede.as_bool() }
    }

    fn poner_zona(&self, zona: Zona) {
        unsafe {
            let _ = self.controller.SetBounds(a_rect(zona));
        }
    }

    fn poner_visible(&self, visible: bool) {
        unsafe {
            let _ = self.controller.SetIsVisible(visible);
        }
    }

    fn enfocar(&self) {
        unsafe {
            let _ = self
                .controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }

    fn suspender(&self) -> bool {
        // TrySuspend no informa aquí del resultado: se da por pedida.
        suspend(&self.core);
        true
    }

    fn reanudar(&self) {
        resume(&self.core);
    }

    fn poner_escala(&self, escala: f64) {
        set_rasterization_scale(&self.controller, escala);
    }

    fn poner_carpeta_descargas(&self, carpeta: &Path) {
        set_profile_download_dir(&self.core, carpeta);
    }

    fn actualizar_buscador(&self, plantilla: &str) {
        ejecutar_js(&self.core, &paginas::js_de_buscador(plantilla));
    }

    fn actualizar_idioma(&self, privada: bool, idioma: Idioma) {
        ejecutar_js(&self.core, &paginas::js_de_idioma(privada, idioma));
    }

    fn actualizar_asistente(&self, acceso: Option<&'static Asistente>) {
        ejecutar_js(&self.core, &paginas::js_de_asistente(acceso));
    }

    fn borrar_cookies(&self, url: &str) {
        clear_site_cookies(&self.core, url);
    }

    fn mostrar_aviso_descarga(&self, id: u64) -> Option<AvisoSeguridad> {
        show_security_prompt(&self.core, id)
    }

    fn adoptar_ventana_nueva(&self, id: u64) {
        resolve_new_window(id, Some(&self.core));
    }

    fn cerrar(self: Box<Self>) {
        close_webview(*self);
    }
}

/// La zona neutral como rectángulo de Win32.
fn a_rect(zona: Zona) -> RECT {
    RECT {
        left: zona.izquierda,
        top: zona.arriba,
        right: zona.derecha,
        bottom: zona.abajo,
    }
}

#[cfg(test)]
mod tests {
    use super::admite_ventana_nueva;

    #[test]
    fn no_se_abre_una_ventana_nueva_hacia_data() {
        for uri in [
            "data:text/html,<h1>hola</h1>",
            "DATA:text/html;base64,aG9sYQ==",
            " data:,x",
        ] {
            assert!(!admite_ventana_nueva(uri), "{uri}");
        }
        // Las demás siguen: la vacía es la de `window.open()` sin dirección.
        for uri in [
            "",
            "about:blank",
            "https://a.es/data:x",
            "database://x",
            "dat",
            "añó:x",
        ] {
            assert!(admite_ventana_nueva(uri), "{uri}");
        }
    }
}

#[cfg(test)]
mod tests_de_tema {
    use super::*;

    #[test]
    fn el_esquema_de_color_va_como_preferencia_de_la_web() {
        assert_eq!(
            parametros_de_esquema(true),
            r#"{"features":[{"name":"prefers-color-scheme","value":"dark"}]}"#
        );
        assert!(parametros_de_esquema(false).contains(r#""value":"light""#));
    }
}
