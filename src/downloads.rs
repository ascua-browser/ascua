//! Descargas: modelo, estado de la lista y reglas puras (nombres, tamaños,
//! textos, extensiones peligrosas). Sin COM ni egui: el motor (engine.rs) emite
//! `EventoDescarga` y la interfaz (ui/downloads.rs) pinta `Descargas`.

use std::path::{Path, PathBuf};

use crate::i18n::{self, Idioma, Texto};
use crate::storage::{FilaDescarga, Storage};

/// Carpeta de destino forzada, para depuración y pruebas.
pub const ENV_DEBUG_DOWNLOAD_DIR: &str = "ASCUA_DEBUG_DOWNLOAD_DIR";
/// Separación mínima entre dos avisos de progreso de una misma descarga.
pub const INTERVALO_PROGRESO_MS: u64 = 250;
/// Descargas que se cargan de la base de datos al arrancar.
pub const LIMITE_LISTA: usize = 200;
/// Tiempo con todos los bytes y sin terminar a partir del cual una descarga se
/// considera retenida.
pub const ESPERA_RETENCION_MS: u64 = 3000;
/// Motivo de lo que se corta porque Ascua se cierra.
pub const MOTIVO_CIERRE: &str = Motivo::Cierre.guardado();
/// Longitud máxima de un nombre de archivo propuesto (en caracteres).
const MAX_NOMBRE: usize = 150;

/// Por qué se interrumpió una descarga. En la base de datos se guarda la clave
/// de `guardado` (el texto que ya usaban las versiones en un solo idioma) y se
/// traduce al mostrarlo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motivo {
    Cierre,
    MotorReiniciado,
    AccesoDenegado,
    DiscoLleno,
    NombreLargo,
    ArchivoGrande,
    ArchivoMalicioso,
    Bloqueada,
    SinConexion,
    TiempoAgotado,
    Red,
    ServidorNoPermite,
    Certificado,
    Incompleto,
    Servidor,
    Otro,
}

impl Motivo {
    const TODOS: [Self; 16] = [
        Self::Cierre,
        Self::MotorReiniciado,
        Self::AccesoDenegado,
        Self::DiscoLleno,
        Self::NombreLargo,
        Self::ArchivoGrande,
        Self::ArchivoMalicioso,
        Self::Bloqueada,
        Self::SinConexion,
        Self::TiempoAgotado,
        Self::Red,
        Self::ServidorNoPermite,
        Self::Certificado,
        Self::Incompleto,
        Self::Servidor,
        Self::Otro,
    ];

    /// Clave estable en la base de datos: no traducir ni cambiar.
    pub const fn guardado(self) -> &'static str {
        match self {
            Self::Cierre => "Ascua se cerró",
            Self::MotorReiniciado => "el motor web se reinició",
            Self::AccesoDenegado => "acceso denegado",
            Self::DiscoLleno => "disco lleno",
            Self::NombreLargo => "nombre demasiado largo",
            Self::ArchivoGrande => "archivo demasiado grande",
            Self::ArchivoMalicioso => "archivo malicioso",
            Self::Bloqueada => "bloqueada por seguridad",
            Self::SinConexion => "sin conexión",
            Self::TiempoAgotado => "tiempo de espera agotado",
            Self::Red => "error de red",
            Self::ServidorNoPermite => "el servidor no lo permite",
            Self::Certificado => "certificado del servidor no válido",
            Self::Incompleto => "archivo incompleto",
            Self::Servidor => "error del servidor",
            Self::Otro => "error al descargar",
        }
    }

    fn texto(self) -> Texto {
        match self {
            Self::Cierre => Texto::MotivoCierre,
            Self::MotorReiniciado => Texto::MotivoMotorReiniciado,
            Self::AccesoDenegado => Texto::MotivoAccesoDenegado,
            Self::DiscoLleno => Texto::MotivoDiscoLleno,
            Self::NombreLargo => Texto::MotivoNombreLargo,
            Self::ArchivoGrande => Texto::MotivoArchivoGrande,
            Self::ArchivoMalicioso => Texto::MotivoArchivoMalicioso,
            Self::Bloqueada => Texto::MotivoBloqueada,
            Self::SinConexion => Texto::MotivoSinConexion,
            Self::TiempoAgotado => Texto::MotivoTiempoAgotado,
            Self::Red => Texto::MotivoRed,
            Self::ServidorNoPermite => Texto::MotivoServidorNoPermite,
            Self::Certificado => Texto::MotivoCertificado,
            Self::Incompleto => Texto::MotivoIncompleto,
            Self::Servidor => Texto::MotivoServidor,
            Self::Otro => Texto::MotivoDescarga,
        }
    }
}

/// Motivo guardado, en el idioma pedido; uno desconocido se muestra tal cual.
fn traducir_motivo(idioma: Idioma, guardado: &str) -> &str {
    Motivo::TODOS
        .into_iter()
        .find(|m| m.guardado() == guardado)
        .map_or(guardado, |m| i18n::en_idioma(idioma, m.texto()))
}

/// Aviso transitorio que provoca un evento de descarga.
#[derive(Debug, PartialEq, Eq)]
pub enum AvisoDescarga {
    Completada(String),
    Pendiente(String),
}

impl AvisoDescarga {
    pub fn texto(&self, idioma: Idioma) -> String {
        match self {
            Self::Completada(nombre) => i18n::descarga_completada(idioma, nombre),
            Self::Pendiente(nombre) => i18n::descarga_pendiente(idioma, nombre),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Estado {
    EnCurso,
    Pausada,
    Completada,
    Cancelada,
    /// Con el motivo legible si se conoce.
    Interrumpida(Option<String>),
}

impl Estado {
    /// Texto con el que se guarda.
    pub fn id(&self) -> &'static str {
        match self {
            Self::EnCurso => "en_curso",
            Self::Pausada => "pausada",
            Self::Completada => "completada",
            Self::Cancelada => "cancelada",
            Self::Interrumpida(_) => "interrumpida",
        }
    }

    /// Motivo que se guarda junto al estado.
    pub fn motivo(&self) -> Option<&str> {
        match self {
            Self::Interrumpida(motivo) => motivo.as_deref(),
            _ => None,
        }
    }

    pub fn from_id(id: &str, motivo: Option<String>) -> Self {
        match id {
            "en_curso" => Self::EnCurso,
            "pausada" => Self::Pausada,
            "completada" => Self::Completada,
            "cancelada" => Self::Cancelada,
            _ => Self::Interrumpida(motivo),
        }
    }

    /// Todavía puede avanzar sin que el usuario la reintente.
    pub fn activa(&self) -> bool {
        matches!(self, Self::EnCurso | Self::Pausada)
    }
}

/// Lo que el motor cuenta a la interfaz. `id` es el identificador del motor.
pub enum EventoDescarga {
    Inicio {
        id: u64,
        url: String,
        ruta: String,
        total: Option<u64>,
        privada: bool,
    },
    Progreso {
        id: u64,
        recibidos: u64,
        total: Option<u64>,
    },
    /// Tiene todos los bytes pero lleva un rato sin darse por terminada.
    Retenida { id: u64, recibidos: u64 },
    Cambio {
        id: u64,
        estado: Estado,
        recibidos: u64,
        total: Option<u64>,
        reanudable: bool,
    },
}

pub struct Descarga {
    /// Identificador en la lista (no cambia durante la sesión).
    pub clave: u64,
    /// Identificador en el motor; `None` en las de sesiones anteriores.
    pub motor: Option<u64>,
    /// Fila en la base de datos; `None` en las de incógnito.
    fila: Option<i64>,
    pub url: String,
    pub ruta: String,
    pub total: Option<u64>,
    pub recibidos: u64,
    pub estado: Estado,
    /// Interrumpida que WebView2 permite continuar.
    pub reanudable: bool,
    /// Iniciada en esta sesión.
    pub de_sesion: bool,
    /// El motor la ha visto parada con todos los bytes.
    pub sin_terminar: bool,
    /// De una pestaña de incógnito.
    pub privada: bool,
}

impl Descarga {
    pub fn nombre(&self) -> String {
        nombre_de(&self.ruta)
    }

    /// Un ejecutable en marcha puede estar retenido por SmartScreen, y también
    /// cualquier otro que se haya quedado sin terminar.
    pub fn puede_pedir_confirmacion(&self) -> bool {
        self.estado == Estado::EnCurso && (self.sin_terminar || es_peligroso(&self.nombre()))
    }

    /// Ya ha llegado entero pero no se da por terminado: está retenido.
    pub fn retenida(&self) -> bool {
        self.puede_pedir_confirmacion() && self.total == Some(self.recibidos)
    }
}

/// Lista de descargas que ve el usuario, recientes primero.
#[derive(Default)]
pub struct Descargas {
    pub lista: Vec<Descarga>,
    ultima_clave: u64,
    /// Ejecutable cuya apertura espera confirmación en el panel.
    pub confirmar: Option<u64>,
}

impl Descargas {
    /// Carga lo guardado. Lo que quedó a medias de otra sesión pasa a
    /// interrumpido.
    pub fn cargar(storage: &Storage) -> Self {
        let _ = storage.interrupt_unfinished_downloads();
        let mut descargas = Self::default();
        for fila in storage.list_downloads(LIMITE_LISTA) {
            let FilaDescarga {
                id,
                url,
                path,
                total_bytes,
                received_bytes,
                state,
                reason,
                ..
            } = fila;
            let clave = descargas.nueva_clave();
            descargas.lista.push(Descarga {
                clave,
                motor: None,
                fila: Some(id),
                url,
                ruta: path,
                total: total_bytes,
                recibidos: received_bytes,
                estado: Estado::from_id(&state, reason),
                reanudable: false,
                de_sesion: false,
                sin_terminar: false,
                privada: false,
            });
        }
        descargas
    }

    fn nueva_clave(&mut self) -> u64 {
        self.ultima_clave += 1;
        self.ultima_clave
    }

    pub fn por_clave(&self, clave: u64) -> Option<&Descarga> {
        self.lista.iter().find(|d| d.clave == clave)
    }

    /// Aplica un evento del motor. Devuelve el aviso que hay que mostrar, si lo
    /// hay: descarga completada o pendiente de confirmación.
    pub fn aplicar(
        &mut self,
        evento: EventoDescarga,
        storage: Option<&Storage>,
    ) -> Option<AvisoDescarga> {
        match evento {
            EventoDescarga::Inicio {
                id,
                url,
                ruta,
                total,
                privada,
            } => {
                // Las de incógnito se ven en la sesión pero no se guardan.
                let fila = storage.filter(|_| !privada).and_then(|s| {
                    s.insert_download(&url, &ruta, total, Estado::EnCurso.id())
                        .ok()
                });
                let clave = self.nueva_clave();
                self.lista.insert(
                    0,
                    Descarga {
                        clave,
                        motor: Some(id),
                        fila,
                        url,
                        ruta,
                        total,
                        recibidos: 0,
                        estado: Estado::EnCurso,
                        reanudable: false,
                        de_sesion: true,
                        sin_terminar: false,
                        privada,
                    },
                );
                None
            }
            EventoDescarga::Progreso {
                id,
                recibidos,
                total,
            } => {
                if let Some(d) = self.lista.iter_mut().find(|d| d.motor == Some(id)) {
                    d.recibidos = recibidos;
                    d.total = total.or(d.total);
                }
                None
            }
            EventoDescarga::Retenida { id, recibidos } => {
                let d = self.lista.iter_mut().find(|d| d.motor == Some(id))?;
                if d.estado != Estado::EnCurso {
                    return None;
                }
                d.recibidos = recibidos;
                d.sin_terminar = true;
                Some(AvisoDescarga::Pendiente(d.nombre()))
            }
            EventoDescarga::Cambio {
                id,
                estado,
                recibidos,
                total,
                reanudable,
            } => {
                let d = self.lista.iter_mut().find(|d| d.motor == Some(id))?;
                // Completada y cancelada son definitivas.
                if matches!(d.estado, Estado::Completada | Estado::Cancelada) {
                    return None;
                }
                d.recibidos = recibidos;
                d.total = total.or(d.total);
                d.estado = estado;
                d.reanudable = reanudable;
                d.sin_terminar = false;
                guardar(d, storage);
                (d.estado == Estado::Completada).then(|| AvisoDescarga::Completada(d.nombre()))
            }
        }
    }

    /// Cambio de estado pedido por el usuario y ya aceptado por el motor.
    pub fn marcar(&mut self, clave: u64, estado: Estado, storage: Option<&Storage>) {
        if let Some(d) = self.lista.iter_mut().find(|d| d.clave == clave) {
            d.estado = estado;
            d.reanudable = false;
            guardar(d, storage);
        }
    }

    /// Deja como interrumpido todo lo que estuviera en marcha.
    pub fn interrumpir_activas(&mut self, motivo: &str, storage: Option<&Storage>) {
        for d in &mut self.lista {
            if d.estado.activa() {
                d.estado = Estado::Interrumpida(Some(motivo.to_owned()));
                guardar(d, storage);
            }
            d.reanudable = false;
        }
    }

    /// Quita de la lista (nunca borra el archivo).
    pub fn quitar(&mut self, clave: u64, storage: Option<&Storage>) {
        if let Some(i) = self.lista.iter().position(|d| d.clave == clave) {
            let d = self.lista.remove(i);
            if let (Some(fila), Some(storage)) = (d.fila, storage) {
                let _ = storage.delete_download(fila);
            }
        }
    }

    /// Quita todo menos lo que sigue en marcha (nunca borra archivos).
    pub fn vaciar(&mut self, storage: Option<&Storage>) {
        self.lista.retain(|d| d.estado.activa());
        self.confirmar = None;
        if let Some(storage) = storage {
            let _ = storage.clear_downloads();
        }
    }

    pub fn hay_de_sesion(&self) -> bool {
        self.lista.iter().any(|d| d.de_sesion)
    }

    /// Avance conjunto de lo que está en marcha: `None` si no hay nada,
    /// `Some(None)` si no se conoce ningún total.
    pub fn progreso_conjunto(&self) -> Option<Option<f32>> {
        let activas = || self.lista.iter().filter(|d| d.estado.activa());
        activas().next()?;
        let (recibidos, total) = activas()
            .filter_map(|d| d.total.map(|t| (d.recibidos.min(t), t)))
            .fold((0u64, 0u64), |(r, t), (dr, dt)| (r + dr, t + dt));
        Some((total > 0).then_some(recibidos as f32 / total as f32))
    }
}

fn guardar(d: &Descarga, storage: Option<&Storage>) {
    if let (Some(fila), Some(storage)) = (d.fila, storage) {
        let _ =
            storage.update_download(fila, d.estado.id(), d.estado.motivo(), d.recibidos, d.total);
    }
}

/// Nombre de archivo de una ruta (o la ruta entera si no tiene).
pub fn nombre_de(ruta: &str) -> String {
    Path::new(ruta)
        .file_name()
        .map_or_else(|| ruta.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// Nombres que Windows reserva para dispositivos, con o sin extensión.
fn es_reservado(nombre: &str) -> bool {
    let base = nombre.split('.').next().unwrap_or("").trim_end();
    let base = base.to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        base.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}

/// Separa `nombre.ext` en (`nombre`, `.ext`); sin extensión, el segundo vacío.
fn partir_extension(nombre: &str) -> (&str, &str) {
    match nombre.rfind('.') {
        Some(i) if i > 0 => nombre.split_at(i),
        _ => (nombre, ""),
    }
}

/// Deja un nombre propuesto por un sitio en algo que se pueda crear: sin rutas
/// ni caracteres prohibidos, sin marcas que inviertan el texto (disfrazan la
/// extensión), sin nombres de dispositivo, sin puntos ni espacios finales y de
/// longitud razonable.
pub fn sanear_nombre(propuesto: &str, idioma: Idioma) -> String {
    let limpio: String = propuesto
        .chars()
        .filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let recortar = |s: &str| {
        s.trim_start()
            .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
            .to_owned()
    };
    let mut nombre = recortar(&limpio);
    if nombre.chars().count() > MAX_NOMBRE {
        let (base, ext) = partir_extension(&nombre);
        // Una "extensión" desmesurada no se trata como tal: se corta sin más.
        let (base, ext) = if ext.chars().count() <= 20 {
            (base, ext)
        } else {
            (nombre.as_str(), "")
        };
        let sitio = MAX_NOMBRE - ext.chars().count();
        let base: String = base.chars().take(sitio).collect();
        nombre = recortar(&format!("{base}{ext}"));
    }
    if nombre.is_empty() {
        return i18n::en_idioma(idioma, Texto::NombreDescarga).to_owned();
    }
    if es_reservado(&nombre) {
        nombre.insert(0, '_');
    }
    nombre
}

/// Primera ruta libre en `carpeta` para `nombre`: el propio nombre o con
/// " (1)", " (2)"… antes de la extensión.
pub fn ruta_libre(carpeta: &Path, nombre: &str, existe: impl Fn(&Path) -> bool) -> PathBuf {
    let ruta = carpeta.join(nombre);
    if !existe(&ruta) {
        return ruta;
    }
    let (base, ext) = partir_extension(nombre);
    let mut n = 1u32;
    loop {
        let ruta = carpeta.join(format!("{base} ({n}){ext}"));
        if !existe(&ruta) {
            return ruta;
        }
        n += 1;
    }
}

/// La carpeta que el usuario puede poner en Ajustes: absoluta, existente y
/// directorio.
pub fn carpeta_valida(ruta: &str) -> bool {
    let ruta = Path::new(ruta);
    ruta.is_absolute() && ruta.is_dir()
}

/// Carpeta de destino vigente: la de depuración, si no la de Ajustes (si vale),
/// si no la de Descargas del usuario.
pub fn carpeta_destino(depuracion: Option<&str>, ajuste: &str, por_defecto: &Path) -> PathBuf {
    if let Some(dir) = depuracion.filter(|d| !d.is_empty()) {
        PathBuf::from(dir)
    } else if carpeta_valida(ajuste) {
        PathBuf::from(ajuste)
    } else {
        por_defecto.to_path_buf()
    }
}

/// Tamaño legible con el separador decimal del idioma (B, kB, MB, GB; base 1000).
pub fn formato_tamano(idioma: Idioma, bytes: u64) -> String {
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut valor = bytes as f64 / 1000.0;
    let mut unidad = "kB";
    for siguiente in ["MB", "GB"] {
        // Lo que al redondear daría "1000" sube de unidad.
        if valor < 999.95 {
            break;
        }
        valor /= 1000.0;
        unidad = siguiente;
    }
    let texto = format!("{valor:.1}");
    let texto = i18n::decimal(idioma, texto.strip_suffix(".0").unwrap_or(&texto));
    format!("{texto} {unidad}")
}

/// Texto de estado de una fila.
pub fn linea_estado(idioma: Idioma, estado: &Estado, recibidos: u64, total: Option<u64>) -> String {
    let tamano = |bytes| formato_tamano(idioma, bytes);
    let avance = || match total.filter(|t| *t > 0) {
        Some(total) => i18n::avance(
            idioma,
            &tamano(recibidos),
            &tamano(total),
            recibidos.min(total) * 100 / total,
        ),
        None => tamano(recibidos),
    };
    let fijo = |texto| i18n::en_idioma(idioma, texto).to_owned();
    match estado {
        Estado::EnCurso => avance(),
        Estado::Pausada => i18n::en_pausa(idioma, &avance()),
        Estado::Completada => i18n::completada(idioma, &tamano(recibidos)),
        Estado::Cancelada => fijo(Texto::Cancelada),
        Estado::Interrumpida(Some(motivo)) => {
            i18n::interrumpida_por(idioma, traducir_motivo(idioma, motivo))
        }
        Estado::Interrumpida(None) => fijo(Texto::Interrumpida),
    }
}

/// Extensiones que pueden modificar el equipo al abrirlas.
const EXTENSIONES_PELIGROSAS: &[&str] = &[
    "exe", "msi", "bat", "cmd", "com", "scr", "ps1", "vbs", "js", "jar", "lnk", "reg", "hta",
    "msix", "appx",
];

/// Cuenta la última extensión, sin los puntos y espacios finales que Windows
/// ignora.
pub fn es_peligroso(nombre: &str) -> bool {
    let nombre = nombre.trim_end_matches(['.', ' ']);
    nombre.rsplit_once('.').is_some_and(|(_, ext)| {
        EXTENSIONES_PELIGROSAS
            .iter()
            .any(|p| ext.eq_ignore_ascii_case(p))
    })
}

/// Si toca avisar del progreso, habiendo avisado por última vez en `ultimo_ms`.
/// El aviso con todos los bytes pasa siempre: si no, la fila se quedaría por
/// debajo del total hasta el cambio de estado. Los cambios de estado no se
/// limitan.
pub fn debe_avisar(ultimo_ms: Option<u64>, ahora_ms: u64, completa: bool) -> bool {
    completa || ultimo_ms.is_none_or(|u| ahora_ms.saturating_sub(u) >= INTERVALO_PROGRESO_MS)
}

/// `completa_desde` es desde cuándo una descarga en curso tiene todos sus bytes
/// (`None` si no los tiene o ya no está en curso).
pub fn esta_retenida(completa_desde: Option<u64>, ahora_ms: u64) -> bool {
    completa_desde.is_some_and(|d| ahora_ms.saturating_sub(d) > ESPERA_RETENCION_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombre_sin_colision() {
        let dir = Path::new("C:\\d");
        let ocupados = |lista: &'static [&str]| {
            move |p: &Path| lista.iter().any(|n| p == Path::new("C:\\d").join(n))
        };
        assert_eq!(ruta_libre(dir, "a.zip", ocupados(&[])), dir.join("a.zip"));
        assert_eq!(
            ruta_libre(dir, "a.zip", ocupados(&["a.zip"])),
            dir.join("a (1).zip")
        );
        assert_eq!(
            ruta_libre(dir, "a.zip", ocupados(&["a.zip", "a (1).zip"])),
            dir.join("a (2).zip")
        );
        assert_eq!(
            ruta_libre(dir, "LEEME", ocupados(&["LEEME"])),
            dir.join("LEEME (1)")
        );
        assert_eq!(
            ruta_libre(dir, ".env", ocupados(&[".env"])),
            dir.join(".env (1)")
        );
        assert_eq!(
            ruta_libre(dir, "a.tar.gz", ocupados(&["a.tar.gz"])),
            dir.join("a.tar (1).gz")
        );
    }

    #[test]
    fn nombre_saneado() {
        for (entrada, salida) in [
            ("informe.pdf", "informe.pdf"),
            ("..\\..\\windows\\a.dll", ".._.._windows_a.dll"),
            ("a/b:c*?.txt", "a_b_c__.txt"),
            ("  final.txt . . ", "final.txt"),
            ("CON", "_CON"),
            ("nul.tar.gz", "_nul.tar.gz"),
            ("Com1.log", "_Com1.log"),
            ("common.log", "common.log"),
            ("", "descarga"),
            (" .. ", "descarga"),
            ("factura\u{202E}fdp.exe", "facturafdp.exe"),
            ("a\nb", "a_b"),
        ] {
            assert_eq!(sanear_nombre(entrada, Idioma::Es), salida, "{entrada:?}");
        }
        let largo = sanear_nombre(&format!("{}.iso", "ñ".repeat(400)), Idioma::Es);
        assert_eq!(largo.chars().count(), MAX_NOMBRE);
        assert!(largo.ends_with(".iso"));
        assert_eq!(sanear_nombre("", Idioma::En), "download");
        let rara = sanear_nombre(&format!("a.{}", "x".repeat(400)), Idioma::Es);
        assert_eq!(rara.chars().count(), MAX_NOMBRE);
    }

    #[test]
    fn carpeta_de_destino_por_precedencia() {
        let defecto = Path::new("C:\\defecto");
        let existente = std::env::temp_dir();
        let existente = existente.to_str().unwrap();
        assert_eq!(carpeta_destino(None, "", defecto), defecto);
        assert_eq!(
            carpeta_destino(None, existente, defecto),
            Path::new(existente)
        );
        assert_eq!(
            carpeta_destino(Some("C:\\depuracion"), existente, defecto),
            Path::new("C:\\depuracion")
        );
        for mala in ["relativa", ".", "C:\\no\\existe\\de\\verdad"] {
            assert_eq!(carpeta_destino(None, mala, defecto), defecto, "{mala}");
        }
        let archivo = std::env::current_exe().unwrap();
        assert!(!carpeta_valida(archivo.to_str().unwrap()));
    }

    #[test]
    fn tamanos_con_coma_decimal() {
        for (bytes, texto) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1 kB"),
            (1500, "1,5 kB"),
            (999_949, "999,9 kB"),
            (999_950, "1 MB"),
            (3_200_000, "3,2 MB"),
            (10_000_000, "10 MB"),
            (2_500_000_000, "2,5 GB"),
            (1_500_000_000_000, "1500 GB"),
        ] {
            assert_eq!(formato_tamano(Idioma::Es, bytes), texto, "{bytes}");
            let ingles = texto.replace(',', ".");
            assert_eq!(formato_tamano(Idioma::En, bytes), ingles, "{bytes}");
        }
    }

    #[test]
    fn linea_de_estado() {
        let linea = |e: Estado, r, t| linea_estado(Idioma::Es, &e, r, t);
        assert_eq!(
            linea(Estado::EnCurso, 3_200_000, Some(10_000_000)),
            "3,2 MB de 10 MB · 32 %"
        );
        assert_eq!(linea(Estado::EnCurso, 3_200_000, None), "3,2 MB");
        assert_eq!(linea(Estado::EnCurso, 0, Some(0)), "0 B");
        assert_eq!(
            linea(Estado::Pausada, 5_000, Some(10_000)),
            "En pausa · 5 kB de 10 kB · 50 %"
        );
        assert_eq!(
            linea(Estado::Completada, 10_000_000, Some(10_000_000)),
            "Completada · 10 MB"
        );
        assert_eq!(linea(Estado::Cancelada, 5, None), "Cancelada");
        assert_eq!(
            linea(Estado::Interrumpida(Some("sin conexión".into())), 5, None),
            "Interrumpida: sin conexión"
        );
        assert_eq!(linea(Estado::Interrumpida(None), 5, None), "Interrumpida");
    }

    #[test]
    fn linea_de_estado_en_ingles() {
        let linea = |e: Estado, r, t| linea_estado(Idioma::En, &e, r, t);
        assert_eq!(
            linea(Estado::EnCurso, 3_200_000, Some(10_000_000)),
            "3.2 MB of 10 MB · 32%"
        );
        assert_eq!(
            linea(Estado::Pausada, 5_000, Some(10_000)),
            "Paused · 5 kB of 10 kB · 50%"
        );
        assert_eq!(linea(Estado::Completada, 1_500, None), "Completed · 1.5 kB");
        assert_eq!(linea(Estado::Cancelada, 5, None), "Canceled");
        // El motivo se guarda con su clave y se traduce al mostrarlo.
        let motivo = Some(Motivo::SinConexion.guardado().to_owned());
        assert_eq!(
            linea(Estado::Interrumpida(motivo), 5, None),
            "Interrupted: no connection"
        );
        assert_eq!(
            linea(Estado::Interrumpida(Some("otra cosa".into())), 5, None),
            "Interrupted: otra cosa"
        );
    }

    #[test]
    fn cada_motivo_guardado_se_traduce() {
        for motivo in Motivo::TODOS {
            assert_eq!(
                traducir_motivo(Idioma::Es, motivo.guardado()),
                motivo.guardado()
            );
            assert_ne!(
                traducir_motivo(Idioma::En, motivo.guardado()),
                motivo.guardado()
            );
        }
    }

    #[test]
    fn extensiones_peligrosas() {
        for nombre in [
            "a.exe",
            "A.EXE",
            "Instalar.Msi",
            "foto.jpg.exe",
            "x.ps1",
            "x.lnk",
            "x.appx",
            "trampa.exe. ",
        ] {
            assert!(es_peligroso(nombre), "{nombre}");
        }
        for nombre in ["a.pdf", "exe", "a.exe.txt", "a.json", "a.zip", ""] {
            assert!(!es_peligroso(nombre), "{nombre}");
        }
    }

    #[test]
    fn un_ejecutable_entero_sin_terminar_esta_retenido() {
        let mut d = Descargas::default();
        for (id, nombre) in [(1, "a.exe"), (2, "a.zip")] {
            d.aplicar(
                EventoDescarga::Inicio {
                    id,
                    url: "https://a.es/".to_owned(),
                    ruta: format!("C:\\d\\{nombre}"),
                    total: Some(100),
                    privada: false,
                },
                None,
            );
        }
        let retenidas = |d: &Descargas| -> Vec<String> {
            d.lista
                .iter()
                .filter(|x| x.retenida())
                .map(Descarga::nombre)
                .collect()
        };
        assert!(retenidas(&d).is_empty());
        for id in [1, 2] {
            d.aplicar(
                EventoDescarga::Progreso {
                    id,
                    recibidos: 100,
                    total: Some(100),
                },
                None,
            );
        }
        assert_eq!(retenidas(&d), ["a.exe"]);
    }

    #[test]
    fn progreso_limitado_a_cuatro_avisos_por_segundo() {
        assert!(debe_avisar(None, 0, false));
        assert!(!debe_avisar(Some(1000), 1000, false));
        assert!(!debe_avisar(Some(1000), 1249, false));
        assert!(debe_avisar(Some(1000), 1250, false));
        // Un reloj que retrocede no dispara avisos.
        assert!(!debe_avisar(Some(1000), 10, false));
        // El último aviso, con todo recibido, no se descarta.
        assert!(debe_avisar(Some(1000), 1001, true));
    }

    #[test]
    fn retenida_tras_tres_segundos_con_todo_recibido() {
        assert!(!esta_retenida(None, 100_000));
        assert!(!esta_retenida(Some(1000), 1000));
        assert!(!esta_retenida(Some(1000), 4000));
        assert!(esta_retenida(Some(1000), 4001));
        assert!(!esta_retenida(Some(1000), 10));
    }

    #[test]
    fn una_descarga_parada_al_completo_pide_confirmacion_sea_cual_sea() {
        let mut d = Descargas::default();
        d.aplicar(inicio(1, false), None);
        let retenida = EventoDescarga::Retenida {
            id: 1,
            recibidos: 100,
        };
        let aviso = d.aplicar(retenida, None);
        assert_eq!(
            aviso.map(|a| a.texto(Idioma::Es)).as_deref(),
            Some("Descarga pendiente de tu confirmación: 1.zip")
        );
        assert!(d.lista[0].retenida() && d.lista[0].puede_pedir_confirmacion());
        d.aplicar(cambio(1, Estado::Completada, 100), None);
        assert!(!d.lista[0].retenida() && !d.lista[0].puede_pedir_confirmacion());
    }

    #[test]
    fn el_cambio_final_se_aplica_justo_despues_de_un_progreso() {
        let mut d = Descargas::default();
        d.aplicar(inicio(1, false), None);
        d.aplicar(
            EventoDescarga::Progreso {
                id: 1,
                recibidos: 98,
                total: Some(100),
            },
            None,
        );
        // Dentro del mismo intervalo de 250 ms.
        d.aplicar(cambio(1, Estado::Completada, 100), None);
        assert_eq!(d.lista[0].estado, Estado::Completada);
        assert_eq!(d.lista[0].recibidos, 100);
    }

    #[test]
    fn el_motivo_de_interrupcion_sobrevive_al_reinicio() {
        let storage = Storage::in_memory().unwrap();
        let mut antes = Descargas::default();
        antes.aplicar(inicio(1, false), Some(&storage));
        antes.aplicar(
            cambio(1, Estado::Interrumpida(Some("sin conexión".to_owned())), 5),
            Some(&storage),
        );
        antes.aplicar(inicio(2, false), Some(&storage));
        let despues = Descargas::cargar(&storage);
        let motivos: Vec<_> = despues.lista.iter().map(|d| d.estado.motivo()).collect();
        assert_eq!(motivos, [Some(MOTIVO_CIERRE), Some("sin conexión")]);
    }

    fn inicio(id: u64, privada: bool) -> EventoDescarga {
        EventoDescarga::Inicio {
            id,
            url: format!("https://a.es/{id}.zip"),
            ruta: format!("C:\\d\\{id}.zip"),
            total: Some(100),
            privada,
        }
    }

    fn cambio(id: u64, estado: Estado, recibidos: u64) -> EventoDescarga {
        EventoDescarga::Cambio {
            id,
            estado,
            recibidos,
            total: Some(100),
            reanudable: false,
        }
    }

    #[test]
    fn eventos_actualizan_lista_y_almacen() {
        let storage = Storage::in_memory().unwrap();
        let s = Some(&storage);
        let mut d = Descargas::default();
        d.aplicar(inicio(1, false), s);
        d.aplicar(inicio(2, true), s);
        assert_eq!(d.lista.len(), 2);
        // La de incógnito se ve pero no se guarda.
        assert_eq!(storage.list_downloads(10).len(), 1);
        d.aplicar(
            EventoDescarga::Progreso {
                id: 1,
                recibidos: 40,
                total: None,
            },
            s,
        );
        assert_eq!(d.progreso_conjunto(), Some(Some(0.2)));
        let aviso = d.aplicar(cambio(1, Estado::Completada, 100), s);
        assert_eq!(
            aviso.map(|a| a.texto(Idioma::Es)).as_deref(),
            Some("Descarga completada: 1.zip")
        );
        assert_eq!(storage.list_downloads(10)[0].state, "completada");
        // Un evento rezagado no resucita una descarga terminada.
        assert!(d.aplicar(cambio(1, Estado::EnCurso, 1), s).is_none());
        assert_eq!(d.por_clave(1).unwrap().estado, Estado::Completada);
        // Vaciar conserva lo que sigue en marcha.
        d.vaciar(s);
        assert_eq!(d.lista.len(), 1);
        assert!(storage.list_downloads(10).is_empty());
        d.aplicar(cambio(2, Estado::Cancelada, 0), s);
        assert_eq!(d.progreso_conjunto(), None);
    }

    #[test]
    fn al_cargar_lo_que_quedo_a_medias_esta_interrumpido() {
        let storage = Storage::in_memory().unwrap();
        let mut antes = Descargas::default();
        antes.aplicar(inicio(1, false), Some(&storage));
        antes.aplicar(inicio(2, false), Some(&storage));
        antes.marcar(2, Estado::Pausada, Some(&storage));
        let despues = Descargas::cargar(&storage);
        assert_eq!(despues.lista.len(), 2);
        assert!(
            despues
                .lista
                .iter()
                .all(|d| d.estado.motivo() == Some(MOTIVO_CIERRE) && !d.de_sesion)
        );
        assert!(!despues.hay_de_sesion());
    }
}
