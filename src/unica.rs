//! Un solo Ascua por perfil. Dos sobre la misma carpeta de datos se pisan la
//! sesión guardada (queda la del último que escribe) y el que llega da por
//! interrumpidas las descargas del otro.
//!
//! Quien crea el mutex con nombre del perfil es la primera instancia y atiende
//! un canal con nombre; las demás le mandan por él lo que se les pidió abrir y
//! terminan. Los dos nombres salen de la ruta de la carpeta de datos, así que
//! dos perfiles distintos conviven.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui;
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, HWND,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
};
use windows::core::HSTRING;

use crate::peticion::{MAX_MENSAJE, Peticion};

/// Lo que espera una segunda instancia a que la primera abra lo que le manda.
pub(crate) const PLAZO: Duration = Duration::from_secs(8);
/// Lo que espera la primera a que su interfaz lo abra; más que [`PLAZO`].
const ESPERA_INTERFAZ: Duration = Duration::from_secs(10);
/// Lo que puede tardar en llegar un mensaje entero una vez conectados.
const ESPERA_MENSAJE: Duration = Duration::from_secs(3);
/// Conexiones atendidas a la vez; las que pasen se cierran sin más.
const MAX_CONEXIONES: usize = 8;
/// Respuesta de la primera instancia: ya está abierto.
const HECHO: &[u8] = b"OK\n";

/// Nombres del mutex y del canal de un perfil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Nombres {
    mutex: String,
    canal: String,
}

impl Nombres {
    pub(crate) fn del_perfil(carpeta_datos: &str) -> Self {
        Self::de_clave(&clave_perfil(Path::new(carpeta_datos)))
    }

    /// `Global\`: el perfil es el mismo aunque se abra desde otra sesión de
    /// Windows del mismo usuario.
    fn de_clave(clave: &str) -> Self {
        Self {
            mutex: format!(r"Global\AscuaInstancia-{clave}"),
            canal: format!(r"\\.\pipe\AscuaInstancia-{clave}"),
        }
    }
}

/// Ruta real de la carpeta (enlaces, nombres cortos y `..` resueltos), aunque
/// todavía no exista: no se crea nada, que la migración cuenta con ello.
fn ruta_canonica(carpeta: &Path) -> PathBuf {
    let absoluta = std::path::absolute(carpeta).unwrap_or_else(|_| carpeta.to_owned());
    for ancestro in absoluta.ancestors() {
        if let (Ok(real), Ok(resto)) = (
            std::fs::canonicalize(ancestro),
            absoluta.strip_prefix(ancestro),
        ) {
            return real.join(resto);
        }
    }
    absoluta
}

/// Igual para cualquier forma de escribir la misma carpeta, y entre versiones
/// de Ascua (por eso no se usa el `Hasher` de la biblioteca estándar).
fn clave_perfil(carpeta: &Path) -> String {
    let ruta = ruta_canonica(carpeta).to_string_lossy().to_lowercase();
    // FNV-1a de 64 bits.
    let hash = ruta
        .trim_end_matches('\\')
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// El mutex del perfil: existe mientras alguien lo tenga abierto, y Windows lo
/// cierra al morir el proceso.
pub(crate) struct Cerrojo {
    _mutex: Option<OwnedHandle>,
}

/// `None` si ya hay una primera instancia.
fn tomar_cerrojo(nombre: &str, registrar: fn(&str)) -> Option<Cerrojo> {
    // SAFETY: el nombre vive durante la llamada; sin atributos de seguridad.
    // `GetLastError` se lee justo después, sin nada en medio.
    let (creado, error) = unsafe {
        let creado = CreateMutexW(None, false, &HSTRING::from(nombre));
        (creado, GetLastError())
    };
    match creado {
        Ok(handle) => {
            // SAFETY: handle recién creado y de nadie más.
            let propio = unsafe { OwnedHandle::from_raw_handle(handle.0) };
            (error != ERROR_ALREADY_EXISTS).then_some(Cerrojo {
                _mutex: Some(propio),
            })
        }
        // Lo creó un Ascua con más privilegios.
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => None,
        // Sin mutex no se sabe: mejor abrir que dejar al usuario sin navegador.
        Err(e) => {
            registrar(&format!("instancia única: sin mutex ({e})"));
            Some(Cerrojo { _mutex: None })
        }
    }
}

/// Lo que llega de otra instancia. Quien lo abre avisa por `hecho`.
pub(crate) struct Pedido {
    pub(crate) peticion: Peticion,
    pub(crate) hecho: Sender<()>,
}

/// Lo que el hilo del canal necesita de la ventana, cuando ya existe.
#[derive(Default)]
struct Ventana {
    ctx: OnceLock<egui::Context>,
    hwnd: AtomicIsize,
}

impl Ventana {
    fn hwnd(&self) -> Option<HWND> {
        let valor = self.hwnd.load(Ordering::Relaxed);
        (valor != 0).then_some(HWND(valor as *mut core::ffi::c_void))
    }
}

/// El lado de la primera instancia.
pub(crate) struct Primera {
    pedidos: Receiver<Pedido>,
    ventana: Arc<Ventana>,
}

impl Primera {
    /// Desde aquí se puede despertar a la interfaz y traer la ventana al frente.
    pub(crate) fn conectar(&self, ctx: egui::Context, hwnd: Option<HWND>) {
        if let Some(hwnd) = hwnd {
            self.ventana.hwnd.store(hwnd.0 as isize, Ordering::Relaxed);
        }
        // Lo que llegara antes se atiende en el primer cuadro.
        let _ = self.ventana.ctx.set(ctx);
    }

    pub(crate) fn pedido(&self) -> Option<Pedido> {
        self.pedidos.try_recv().ok()
    }
}

/// Restaura la ventana si está minimizada y la pone delante. Vale desde
/// cualquier hilo y no se bloquea aunque el de la ventana esté colgado.
pub(crate) fn traer_al_frente(hwnd: HWND) {
    // SAFETY: consultas sin punteros; con un HWND que ya no existe fallan.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

pub(crate) enum Arranque {
    /// No hay otro con este perfil: hay que seguir. El cerrojo se conserva
    /// hasta el final del proceso.
    Primera(Cerrojo, Primera),
    /// La primera instancia lo ha abierto.
    Entregada,
    /// Hay otra con el perfil pero no contesta: no se abre una segunda.
    SinRespuesta,
}

/// Toma el perfil o, si ya lo tiene otro Ascua, le entrega `peticion`. Si el
/// otro se está cerrando (al reiniciar, por ejemplo) se espera a que suelte el
/// perfil y se sigue como primero.
pub(crate) fn arrancar(
    nombres: &Nombres,
    peticion: &Peticion,
    plazo: Duration,
    registrar: fn(&str),
) -> Arranque {
    let limite = Instant::now() + plazo;
    loop {
        if let Some(cerrojo) = tomar_cerrojo(&nombres.mutex, registrar) {
            return Arranque::Primera(cerrojo, escuchar(nombres.canal.clone(), registrar));
        }
        let resto = limite.saturating_duration_since(Instant::now());
        if resto.is_zero() {
            return Arranque::SinRespuesta;
        }
        match entregar(&nombres.canal, peticion, resto) {
            Entrega::Hecha => return Arranque::Entregada,
            Entrega::SinPlazo => return Arranque::SinRespuesta,
            // Aún no escucha, o se ha cerrado sin abrirlo.
            Entrega::Reintentar => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

enum Entrega {
    Hecha,
    Reintentar,
    SinPlazo,
}

fn entregar(canal: &str, peticion: &Peticion, plazo: Duration) -> Entrega {
    let abierto = OpenOptions::new()
        .read(true)
        .write(true)
        // Quien escuche no puede hacerse pasar por este proceso.
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(canal);
    let Ok(canal) = abierto else {
        return Entrega::Reintentar;
    };
    let mensaje = peticion.codificar();
    let (tx, rx) = channel();
    // En otro hilo: leer de un canal no tiene plazo. Si vence, el proceso
    // termina y se lo lleva.
    std::thread::spawn(move || {
        let _ = tx.send(conversar(canal, mensaje.as_bytes()));
    });
    match rx.recv_timeout(plazo) {
        Ok(true) => Entrega::Hecha,
        Ok(false) | Err(RecvTimeoutError::Disconnected) => Entrega::Reintentar,
        Err(RecvTimeoutError::Timeout) => Entrega::SinPlazo,
    }
}

fn conversar(mut canal: File, mensaje: &[u8]) -> bool {
    // Este proceso lo acaba de lanzar el usuario y puede ceder el primer plano;
    // la primera instancia, sin ese permiso, solo parpadearía en la barra.
    let mut servidor = 0;
    // SAFETY: `canal` está abierto y `servidor` es local.
    unsafe {
        if GetNamedPipeServerProcessId(HANDLE(canal.as_raw_handle()), &mut servidor).is_ok() {
            let _ = AllowSetForegroundWindow(servidor);
        }
    }
    let mut respuesta = [0u8; HECHO.len()];
    canal.write_all(mensaje).is_ok()
        && canal.read_exact(&mut respuesta).is_ok()
        && respuesta == HECHO
}

/// Crea una instancia del canal. La primera exige que el nombre esté libre.
fn crear_canal(nombre: &HSTRING, primera: bool) -> Option<File> {
    let mut modo = PIPE_ACCESS_DUPLEX;
    if primera {
        modo |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: el nombre vive durante la llamada. Con la seguridad por defecto
    // solo escriben este usuario, los administradores y el sistema.
    let handle = unsafe {
        CreateNamedPipeW(
            nombre,
            modo,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            512,
            MAX_MENSAJE as u32,
            0,
            None,
        )
    };
    // SAFETY: handle recién creado y de nadie más.
    (!handle.is_invalid()).then(|| unsafe { File::from_raw_handle(handle.0) })
}

fn escuchar(nombre: String, registrar: fn(&str)) -> Primera {
    let (tx, pedidos) = channel();
    let ventana = Arc::new(Ventana::default());
    let del_hilo = ventana.clone();
    let nombre = HSTRING::from(nombre);
    // La primera instancia del canal, ya: quien llegue ahora se conecta y
    // espera en vez de reintentar.
    let inicial = crear_canal(&nombre, true);
    let hilo = std::thread::Builder::new()
        .name("ascua-instancia".to_owned())
        .spawn(move || atender_conexiones(&nombre, inicial, &tx, &del_hilo, registrar));
    if let Err(e) = hilo {
        registrar(&format!("instancia única: sin hilo ({e})"));
    }
    Primera { pedidos, ventana }
}

fn atender_conexiones(
    nombre: &HSTRING,
    inicial: Option<File>,
    tx: &Sender<Pedido>,
    ventana: &Arc<Ventana>,
    registrar: fn(&str),
) {
    let mut libre = inicial;
    // El anterior dueño del perfil puede estar aún cerrando su canal.
    for _ in 0..50 {
        if libre.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        libre = crear_canal(nombre, true);
    }
    let conexiones = Arc::new(AtomicUsize::new(0));
    while let Some(canal) = libre {
        // SAFETY: `canal` es un extremo servidor abierto, sin E/S solapada.
        let conectado = unsafe { ConnectNamedPipe(HANDLE(canal.as_raw_handle()), None) };
        // La siguiente antes de soltar esta: así nunca falta el canal.
        libre = crear_canal(nombre, false);
        let bien = match conectado {
            Ok(()) => true,
            Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        };
        if !bien || conexiones.load(Ordering::SeqCst) >= MAX_CONEXIONES {
            continue;
        }
        conexiones.fetch_add(1, Ordering::SeqCst);
        let (tx, ventana, abiertas) = (tx.clone(), ventana.clone(), conexiones.clone());
        std::thread::spawn(move || {
            atender(canal, &tx, &ventana, registrar);
            abiertas.fetch_sub(1, Ordering::SeqCst);
        });
    }
    registrar("instancia única: no se puede escuchar a otras instancias");
}

fn atender(mut canal: File, tx: &Sender<Pedido>, ventana: &Ventana, registrar: fn(&str)) {
    let Some(peticion) = leer_mensaje(&mut canal).and_then(|m| Peticion::decodificar(&m)) else {
        registrar("instancia única: mensaje rechazado");
        return;
    };
    let (hecho, abierto) = channel();
    if tx.send(Pedido { peticion, hecho }).is_err() {
        return;
    }
    // Desde aquí para que funcione minimizada, cuando quizá no se pinta.
    if let Some(hwnd) = ventana.hwnd() {
        traer_al_frente(hwnd);
    }
    if let Some(ctx) = ventana.ctx.get() {
        ctx.request_repaint();
    }
    // Sin respuesta si no se abre: la otra instancia decide.
    if abierto.recv_timeout(ESPERA_INTERFAZ).is_ok() {
        let _ = canal.write_all(HECHO);
        // Espera a que lo lea antes de cerrar.
        let _ = canal.sync_all();
    }
}

/// Hasta el salto de línea, sin pasar de [`MAX_MENSAJE`] ni de
/// [`ESPERA_MENSAJE`].
fn leer_mensaje(canal: &mut File) -> Option<Vec<u8>> {
    let limite = Instant::now() + ESPERA_MENSAJE;
    let mut mensaje = Vec::new();
    let mut trozo = [0u8; 4096];
    while !mensaje.ends_with(b"\n") {
        let mut disponibles = 0;
        // SAFETY: solo se pide cuántos bytes hay, en una variable local.
        unsafe {
            PeekNamedPipe(
                HANDLE(canal.as_raw_handle()),
                None,
                0,
                None,
                Some(&mut disponibles),
                None,
            )
        }
        .ok()?;
        if disponibles == 0 {
            if Instant::now() >= limite {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let leidos = canal.read(&mut trozo).ok()?;
        mensaje.extend_from_slice(&trozo[..leidos]);
        if leidos == 0 || mensaje.len() > MAX_MENSAJE {
            return None;
        }
    }
    Some(mensaje)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nada(_: &str) {}

    /// Nombres que no chocan con los de ningún perfil ni entre tests.
    fn nombres(caso: &str) -> Nombres {
        Nombres::de_clave(&format!("test-{}-{caso}", std::process::id()))
    }

    fn primera(nombres: &Nombres) -> (Cerrojo, Primera) {
        match arrancar(nombres, &Peticion::Nueva, PLAZO, nada) {
            Arranque::Primera(cerrojo, primera) => (cerrojo, primera),
            _ => panic!("el perfil debía estar libre"),
        }
    }

    fn esperar_pedido(primera: &Primera) -> Pedido {
        primera.pedidos.recv_timeout(PLAZO).unwrap()
    }

    #[test]
    fn la_clave_es_la_del_perfil_se_escriba_como_se_escriba() {
        let base = std::env::temp_dir();
        let perfil = base.join("ascua-perfil-que-no-existe");
        let texto = perfil.to_str().unwrap();
        let clave = clave_perfil(&perfil);
        for otra in [
            texto.to_uppercase(),
            format!("{texto}\\"),
            texto.replace('\\', "/"),
            format!("{texto}\\x\\.."),
        ] {
            assert_eq!(clave_perfil(Path::new(&otra)), clave, "{otra}");
        }
        assert_ne!(clave_perfil(&base.join("ascua-otro-perfil")), clave);
        assert_eq!(clave.len(), 16);
        assert!(!perfil.exists());
        let nombres = Nombres::del_perfil(texto);
        assert_eq!(nombres.mutex, format!(r"Global\AscuaInstancia-{clave}"));
        assert_eq!(nombres.canal, format!(r"\\.\pipe\AscuaInstancia-{clave}"));
    }

    #[test]
    fn la_segunda_entrega_y_la_primera_lo_recibe() {
        let nombres = nombres("entrega");
        let (_cerrojo, primera) = primera(&nombres);
        let peticion = Peticion::Abrir("https://a.es/".to_owned());
        let (de_la_segunda, enviada) = (nombres.clone(), peticion.clone());
        let segunda = std::thread::spawn(move || {
            matches!(
                arrancar(&de_la_segunda, &enviada, PLAZO, nada),
                Arranque::Entregada
            )
        });
        let pedido = esperar_pedido(&primera);
        assert_eq!(pedido.peticion, peticion);
        pedido.hecho.send(()).unwrap();
        assert!(segunda.join().unwrap());
    }

    #[test]
    fn si_la_primera_no_contesta_no_se_abre_otra() {
        let nombres = nombres("colgada");
        let (_cerrojo, _primera) = primera(&nombres);
        let resultado = arrancar(&nombres, &Peticion::Nueva, Duration::from_millis(500), nada);
        assert!(matches!(resultado, Arranque::SinRespuesta));
    }

    #[test]
    fn si_la_primera_se_cierra_sin_abrirlo_la_segunda_ocupa_su_sitio() {
        let nombres = nombres("cierre");
        let (cerrojo, primera) = primera(&nombres);
        let de_la_segunda = nombres.clone();
        let segunda = std::thread::spawn(move || {
            matches!(
                arrancar(&de_la_segunda, &Peticion::Nueva, PLAZO, nada),
                Arranque::Primera(..)
            )
        });
        let pedido = esperar_pedido(&primera);
        drop(cerrojo);
        drop(primera);
        drop(pedido);
        assert!(segunda.join().unwrap());
    }

    #[test]
    fn de_dos_a_la_vez_solo_una_es_la_primera() {
        let nombres = nombres("carrera");
        for _ in 0..20 {
            let a = tomar_cerrojo(&nombres.mutex, nada);
            let b = tomar_cerrojo(&nombres.mutex, nada);
            assert!(a.is_some() && b.is_none());
        }
    }
}
