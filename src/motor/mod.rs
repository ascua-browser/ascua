//! Contrato entre la aplicación y los motores web. La aplicación (app.rs,
//! tabs.rs y la interfaz) solo conoce lo que hay aquí; cada motor vive en su
//! propio submódulo y nada suyo sale de él.
//!
//! - `Motor`: el entorno compartido por sus vistas. Crea vistas, entrega sus
//!   atajos y eventos, y gestiona permisos y descargas.
//! - `Vista`: la página de una pestaña.
//!
//! Lo que un motor puede no tener se declara en `Capacidades`; los métodos de
//! esas capacidades responden por defecto «no disponible», así que un motor que
//! carezca de una no necesita implementarlos.
//!
//! Todo se llama desde el hilo de la interfaz (los motores no son `Send`).
//! Los identificadores de descargas, permisos y ventanas nuevas los asigna cada
//! motor y solo tienen sentido para él.

pub mod paginas;
mod webview2;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::HWND;

use crate::adblock::Adblock;
use crate::asistente::Asistente;
use crate::downloads::EventoDescarga;
use crate::i18n::{Idioma, Permiso};

pub use paginas::{NEWTAB_URL, PRIVATE_NEWTAB_URL};

/// Ranura compartida con el motor: bytes PNG del favicon actual.
pub type FaviconSlot = Arc<Mutex<Option<Vec<u8>>>>;

/// Qué motor pinta una pestaña.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TipoMotor {
    /// WebView2 del sistema: el motor por defecto.
    #[default]
    WebView2,
    /// Servo, experimental. Todavía no está disponible.
    #[allow(dead_code)]
    Servo,
}

/// Lo que un motor sabe hacer. La interfaz podrá desactivar lo que falte.
#[allow(dead_code)] // Aún no se consulta: solo hay un motor y lo tiene todo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Capacidades {
    /// Descarga archivos y avisa de su avance (`EventoMotor::Descarga`,
    /// pausar, reanudar, cancelar, aviso de seguridad y carpeta de destino).
    /// Sin ella no se guarda nada de lo que la página ofrezca.
    pub descargas: bool,
    /// Pregunta a la interfaz antes de dar a una página ubicación, cámara,
    /// micrófono, notificaciones o portapapeles, y recuerda la respuesta. Sin
    /// ella no hay nada que preguntar ni que listar.
    pub permisos: bool,
    /// Crea vistas que no dejan cookies, caché ni historial en disco. Sin ella,
    /// pedir una vista privada es un error: nunca se sustituye por una normal.
    pub pestanas_privadas: bool,
    /// Libera la memoria de una vista oculta conservando su estado. Sin ella
    /// `Vista::suspender` responde `false` y la pestaña no se marca dormida.
    pub suspension: bool,
    /// Bloquea peticiones de red según las listas y las cuenta en
    /// `NuevaVista::bloqueadas`. Sin ella no se bloquea nada.
    pub adblock_red: bool,
}

/// Zona de la ventana que ocupa una vista, en píxeles físicos.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Zona {
    pub izquierda: i32,
    pub arriba: i32,
    pub derecha: i32,
    pub abajo: i32,
}

/// Ajustes con los que arranca un motor.
pub struct OpcionesMotor<'a> {
    /// Máximo de procesos de renderizado, en los motores que los separan.
    pub limite_renderizadores: &'a str,
    /// Plantilla de búsqueda que usan las páginas internas.
    pub plantilla_busqueda: &'a str,
}

/// Petición de una vista nueva.
pub struct NuevaVista<'a> {
    /// Si la vista pide a su web un esquema de color propio, con independencia
    /// del de Windows. `None` en las pestañas.
    pub tema: Option<TemaVista>,
    pub zona: Zona,
    /// Dirección inicial (puede ser una interna). `None` para una ventana
    /// emergente: la navega el motor cuando la vista la adopta.
    pub url: Option<&'a str>,
    pub adblock: Arc<Adblock>,
    /// El motor suma aquí las peticiones que bloquea.
    pub bloqueadas: Arc<AtomicU32>,
    pub favicon: FaviconSlot,
    /// A `true` mientras la página de arriba se está cargando.
    pub cargando: Arc<AtomicBool>,
    /// A `true` mientras el documento emite sonido, aunque esté silenciado.
    pub sonando: Arc<AtomicBool>,
    /// A `true` mientras un elemento de la página ocupa «pantalla completa».
    pub pantalla_completa: Arc<AtomicBool>,
    /// La vista del panel del asistente: Escape avisa (`Atajo::LeavePanel`) y
    /// recargar, atrás y adelante se quedan dentro de ella.
    pub lateral: bool,
    /// Si la vista nace silenciada.
    pub silenciada: bool,
    pub privada: bool,
    /// Solo en una ventana emergente: el motor lo pone a `false` si la página no
    /// conserva `window.opener` (enlaces `target=_blank`, `noopener`).
    pub enlazada: Arc<AtomicBool>,
    /// Id de la pestaña, que vuelve en los eventos que la afectan.
    pub pestana: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TemaVista {
    /// `prefers-color-scheme` de la web: oscuro o claro.
    pub oscuro: bool,
    /// Color (rojo, verde, azul) de la vista mientras no hay nada pintado.
    pub fondo: (u8, u8, u8),
}

#[derive(Debug)]
pub enum ErrorMotor {
    /// El motor, o lo que se le ha pedido, no existe en esta versión.
    NoDisponible,
    /// Fallo del motor, con su descripción.
    Fallo(String),
}

impl fmt::Display for ErrorMotor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDisponible => f.write_str("motor no disponible"),
            Self::Fallo(detalle) => f.write_str(detalle),
        }
    }
}

/// Atajo capturado dentro de una vista (el teclado es de su ventana hija; sin
/// esto, Ctrl+T y compañía se los come la página).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Atajo {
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
    Downloads,
    Reload,
    Back,
    Forward,
    /// Plegar o desplegar la columna de pestañas.
    ToggleColumn,
    /// Silenciar la pestaña o quitarle el silencio.
    ToggleMute,
    /// Llevar el teclado al buscador de pestañas.
    SearchTabs,
    GotoTab(usize),
    /// Abrir o cerrar el panel del asistente.
    Assistant,
    /// Escape dentro del panel del asistente.
    LeavePanel,
}

/// Ventana nueva (`target=_blank` / `window.open`) pendiente de resolver, para
/// que la interfaz la abra como pestaña. Se resuelve con
/// `Vista::adoptar_ventana_nueva` o `Motor::rechazar_ventana_nueva`.
pub struct PeticionVentana {
    pub id: u64,
    pub url: String,
    pub privada: bool,
    /// Id de la pestaña que la abre.
    pub abridora: u64,
}

/// Qué ha fallado en un proceso del motor: distingue una caída recuperable del
/// renderizador (recargar la pestaña) de la muerte del motor entero (hay que
/// recrearlo).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipoFallo {
    RenderizadorCaido,
    RenderizadorColgado,
    MotorCaido,
    Otro,
}

pub struct FalloProceso {
    /// Id de la pestaña cuya vista lo ha notificado.
    pub pestana: u64,
    pub tipo: TipoFallo,
}

/// Lo que un motor cuenta a la interfaz, aparte de los atajos.
pub enum EventoMotor {
    VentanaNueva(PeticionVentana),
    /// La página de la pestaña (por id) ha llamado a `window.close()`.
    CierrePedido(u64),
    Descarga(EventoDescarga),
    /// Pestaña (por id) abierta para una navegación que acabó en descarga.
    PestanaSoloDescarga(u64),
    FalloProceso(FalloProceso),
}

/// Petición de permiso que espera respuesta.
pub struct PermisoPendiente {
    pub id: u64,
    pub permiso: Permiso,
    pub origen: String,
}

/// Identifica un tipo de permiso dentro de su motor (varios pueden mostrarse
/// como `Permiso::Otro`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClavePermiso(pub i32);

/// Decisión de permiso recordada para un sitio.
pub struct PermisoRecordado {
    pub clave: ClavePermiso,
    pub permiso: Permiso,
    pub permitido: bool,
}

/// Qué se ha hecho para que el usuario pueda confirmar una descarga retenida.
#[derive(Debug, PartialEq, Eq)]
pub enum AvisoSeguridad {
    /// Se ha abierto el diálogo del motor, que ya la tenía.
    Abierto,
    /// Se ha cancelado y pedido otra vez con el diálogo a la vista.
    Repetida,
}

pub trait Motor {
    fn tipo(&self) -> TipoMotor;

    #[allow(dead_code)] // Ver `Capacidades`.
    fn capacidades(&self) -> Capacidades;

    /// Crea una vista visible en `nueva.zona`.
    fn crear_vista(&self, nueva: NuevaVista<'_>) -> Result<Box<dyn Vista>, ErrorMotor>;

    /// Buscador de las páginas internas que se creen a partir de ahora.
    fn poner_plantilla_busqueda(&self, plantilla: &str);

    /// Asistente elegido: `atajo` dice si se captura el suyo y `acceso`, cuál
    /// enlazan las nuevas pestañas que se creen a partir de ahora.
    fn poner_asistente(&self, _atajo: bool, _acceso: Option<&'static Asistente>) {}

    /// Carpeta de destino de las descargas que empiecen a partir de ahora.
    fn poner_carpeta_descargas(&self, _carpeta: PathBuf) {}

    /// Ids de los procesos auxiliares del motor, para medir su memoria.
    /// `None` si no se pueden saber; vacío si todo va en el proceso propio.
    fn ids_de_procesos(&self) -> Option<Vec<u32>> {
        None
    }

    /// Atajos pulsados dentro de las vistas desde la última llamada.
    fn atajos(&self) -> Vec<Atajo>;

    /// Novedades desde la última llamada. No se debe llamar desde un callback
    /// del motor.
    fn eventos(&self) -> Vec<EventoMotor>;

    /// Bloquea una ventana nueva que no se va a abrir.
    fn rechazar_ventana_nueva(&self, _id: u64) {}

    // ---- Permisos (`Capacidades::permisos`) ----

    fn permisos_pendientes(&self) -> Vec<PermisoPendiente> {
        Vec::new()
    }

    fn resolver_permiso(&self, _id: u64, _permitir: bool, _recordar: bool) {}

    fn permisos_recordados(&self, _origen: &str) -> Vec<PermisoRecordado> {
        Vec::new()
    }

    /// El sitio volverá a preguntar.
    fn olvidar_permiso(&self, _origen: &str, _clave: ClavePermiso) {}

    fn recordar_permiso(&self, _origen: &str, _clave: ClavePermiso, _permitir: bool) {}

    // ---- Descargas (`Capacidades::descargas`) ----
    // `false`: no disponible, ya había terminado o no se pudo.

    fn pausar_descarga(&self, _id: u64) -> bool {
        false
    }

    fn reanudar_descarga(&self, _id: u64) -> bool {
        false
    }

    fn cancelar_descarga(&self, _id: u64) -> bool {
        false
    }

    /// Al cerrar, o si el motor ha muerto.
    fn cancelar_todas_las_descargas(&self) {}
}

pub trait Vista {
    fn navegar(&self, url: &str);
    fn atras(&self);
    fn adelante(&self);
    fn recargar(&self);

    /// Si hay a dónde volver y a dónde avanzar en el historial de la vista.
    fn puede_retroceder(&self) -> bool {
        true
    }

    fn puede_avanzar(&self) -> bool {
        true
    }

    /// Dirección actual; vacía si no se sabe.
    fn url(&self) -> String;
    /// Título del documento; vacío si no tiene.
    fn titulo(&self) -> String;

    fn poner_zona(&self, zona: Zona);
    fn poner_visible(&self, visible: bool);

    /// Devuelve el teclado a la página.
    fn enfocar(&self) {}

    /// Libera memoria de una vista oculta (`Capacidades::suspension`). `false`
    /// si no está disponible: la vista sigue despierta.
    fn suspender(&self) -> bool {
        false
    }

    fn reanudar(&self) {}

    /// Si se puede silenciar esta vista y saber si suena. Sin ello la interfaz
    /// no ofrece ninguna de las dos cosas.
    fn puede_silenciar(&self) -> bool {
        false
    }

    fn silenciar(&self, _silenciada: bool) {}

    /// Resolución de renderizado, para gastar menos memoria si falta.
    fn poner_escala(&self, _escala: f64) {}

    /// Lleva una carpeta de descargas nueva a una vista ya creada.
    fn poner_carpeta_descargas(&self, _carpeta: &Path) {}

    /// Cambia el buscador de una página interna abierta, sin recargarla.
    fn actualizar_buscador(&self, plantilla: &str);
    /// Cambia el idioma de una página interna abierta, sin recargarla.
    fn actualizar_idioma(&self, privada: bool, idioma: Idioma);

    /// Cambia el acceso al asistente de una nueva pestaña abierta.
    fn actualizar_asistente(&self, _acceso: Option<&'static Asistente>) {}

    /// Borra las cookies del sitio de `url`.
    fn borrar_cookies(&self, _url: &str) {}

    /// Lleva al usuario al aviso de seguridad de la descarga `id`. `None` si no
    /// se puede.
    fn mostrar_aviso_descarga(&self, _id: u64) -> Option<AvisoSeguridad> {
        None
    }

    /// Hace de esta vista, creada sin dirección, el destino de la ventana nueva
    /// `id`, conservando la relación con la página que la abrió.
    fn adoptar_ventana_nueva(&self, _id: u64) {}

    /// Cierra la vista. El motor puede mantenerla oculta mientras le queden
    /// descargas.
    fn cerrar(self: Box<Self>);
}

/// Arranca un motor dentro de la ventana `ventana`.
pub fn crear(
    tipo: TipoMotor,
    ventana: HWND,
    opciones: &OpcionesMotor<'_>,
) -> Result<Box<dyn Motor>, ErrorMotor> {
    match tipo {
        TipoMotor::WebView2 => {
            let motor = webview2::MotorWebView2::new(
                ventana,
                opciones.limite_renderizadores,
                opciones.plantilla_busqueda,
            )?;
            Ok(Box::new(motor))
        }
        TipoMotor::Servo => Err(ErrorMotor::NoDisponible),
    }
}

/// Motor de mentira para probar lo que usa el contrato sin abrir ventanas.
#[cfg(test)]
pub(crate) mod falso {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Lo que las vistas han recibido, en orden: «id:orden».
    pub(crate) type Registro = Rc<RefCell<Vec<String>>>;

    /// Motor sin ninguna capacidad opcional salvo, si se pide, la suspensión.
    #[derive(Default)]
    pub(crate) struct MotorFalso {
        pub(crate) registro: Registro,
        pub(crate) suspende: bool,
    }

    pub(crate) struct VistaFalsa {
        id: u64,
        suspende: bool,
        registro: Registro,
    }

    impl VistaFalsa {
        fn anotar(&self, orden: impl fmt::Display) {
            self.registro
                .borrow_mut()
                .push(format!("{}:{orden}", self.id));
        }
    }

    impl Motor for MotorFalso {
        fn tipo(&self) -> TipoMotor {
            TipoMotor::Servo
        }

        fn capacidades(&self) -> Capacidades {
            Capacidades {
                suspension: self.suspende,
                ..Capacidades::default()
            }
        }

        fn crear_vista(&self, nueva: NuevaVista<'_>) -> Result<Box<dyn Vista>, ErrorMotor> {
            if nueva.privada {
                return Err(ErrorMotor::NoDisponible);
            }
            let vista = VistaFalsa {
                id: nueva.pestana,
                suspende: self.suspende,
                registro: Rc::clone(&self.registro),
            };
            vista.anotar(format_args!("crear {}", nueva.url.unwrap_or("-")));
            if nueva.silenciada {
                vista.anotar("silenciada");
            }
            if nueva.lateral {
                vista.anotar("lateral");
            }
            Ok(Box::new(vista))
        }

        fn poner_plantilla_busqueda(&self, _plantilla: &str) {}

        fn atajos(&self) -> Vec<Atajo> {
            Vec::new()
        }

        fn eventos(&self) -> Vec<EventoMotor> {
            Vec::new()
        }
    }

    impl Vista for VistaFalsa {
        fn navegar(&self, url: &str) {
            self.anotar(format_args!("navegar {url}"));
        }
        fn atras(&self) {}
        fn adelante(&self) {}
        fn recargar(&self) {
            self.anotar("recargar");
        }
        fn url(&self) -> String {
            String::new()
        }
        fn titulo(&self) -> String {
            String::new()
        }
        fn poner_zona(&self, _zona: Zona) {}
        fn poner_visible(&self, visible: bool) {
            self.anotar(if visible { "ver" } else { "ocultar" });
        }
        fn suspender(&self) -> bool {
            if self.suspende {
                self.anotar("suspender");
            }
            self.suspende
        }
        fn reanudar(&self) {
            self.anotar("reanudar");
        }
        fn puede_silenciar(&self) -> bool {
            true
        }
        fn silenciar(&self, silenciada: bool) {
            self.anotar(format_args!("silenciar {silenciada}"));
        }
        fn actualizar_buscador(&self, _plantilla: &str) {}
        fn actualizar_idioma(&self, _privada: bool, _idioma: Idioma) {}
        fn cerrar(self: Box<Self>) {
            self.anotar("cerrar");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::falso::MotorFalso;
    use super::*;

    #[test]
    fn el_motor_por_defecto_es_webview2() {
        assert_eq!(TipoMotor::default(), TipoMotor::WebView2);
    }

    #[test]
    fn servo_todavia_no_esta_disponible() {
        let opciones = OpcionesMotor {
            limite_renderizadores: "2",
            plantilla_busqueda: "",
        };
        let motor = crear(TipoMotor::Servo, HWND::default(), &opciones);
        assert!(matches!(motor, Err(ErrorMotor::NoDisponible)));
    }

    #[test]
    fn lo_que_un_motor_no_implementa_responde_no_disponible() {
        let motor = MotorFalso::default();
        assert_eq!(motor.capacidades(), Capacidades::default());
        assert!(!motor.pausar_descarga(1));
        assert!(!motor.reanudar_descarga(1));
        assert!(!motor.cancelar_descarga(1));
        assert!(motor.permisos_pendientes().is_empty());
        assert!(motor.permisos_recordados("a.es").is_empty());
        assert_eq!(motor.ids_de_procesos(), None);
    }

    #[test]
    fn el_error_conserva_la_descripcion_del_motor() {
        assert_eq!(ErrorMotor::Fallo("x 0x1".into()).to_string(), "x 0x1");
    }
}
