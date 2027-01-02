//! Actualizaciones con Velopack: un hilo comprueba los lanzamientos de GitHub,
//! descarga la versión nueva y la deja lista. Solo funciona si Ascua se instaló
//! con su instalador; si no (por ejemplo con `cargo run`), no hace nada.
//!
//! La lógica de estados es pura; solo [`Actualizador`] toca la red y Velopack.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use eframe::egui;
use velopack::sources::GithubSource;
use velopack::{UpdateCheck, UpdateManager, VelopackAsset};

use crate::i18n::{self, Idioma, Texto};

/// Repositorio cuyos lanzamientos se consultan.
const REPOSITORIO: &str = "https://github.com/ascua-browser/ascua";
/// Espera antes de la primera comprobación, para no competir con el arranque.
const ESPERA_INICIAL: Duration = Duration::from_secs(30);
/// Tiempo entre comprobaciones automáticas.
const INTERVALO: Duration = Duration::from_secs(24 * 60 * 60);

/// En qué punto está la actualización.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Estado {
    /// Sin actualizador: no instalado con el instalador, o apagado por entorno.
    #[default]
    Desactivado,
    /// Todavía no se ha comprobado.
    Inactivo,
    Comprobando,
    Descargando,
    /// La última comprobación no encontró nada más nuevo.
    AlDia,
    /// Descargada: se instala al reiniciar.
    Lista {
        version: String,
    },
    Error(String),
}

impl Estado {
    /// Versión descargada que espera un reinicio.
    pub fn version_lista(&self) -> Option<&str> {
        match self {
            Self::Lista { version } => Some(version),
            _ => None,
        }
    }
}

/// Estado que queda al pasar de `actual` a `nuevo`. Una versión ya descargada
/// no se pierde porque una comprobación posterior falle o esté en curso.
pub fn transicion(actual: Estado, nuevo: Estado) -> Estado {
    if actual.version_lista().is_some() && nuevo.version_lista().is_none() {
        actual
    } else {
        nuevo
    }
}

/// Si el botón "Buscar ahora" tiene algo que hacer.
pub fn puede_buscar(estado: &Estado, activo: bool) -> bool {
    activo && matches!(estado, Estado::Inactivo | Estado::AlDia | Estado::Error(_))
}

/// Frase de estado de la página de ajustes y del menú.
pub fn texto_estado(idioma: Idioma, estado: &Estado, activo: bool) -> String {
    let texto = match estado {
        Estado::Lista { version } if activo => {
            return i18n::actualizacion_lista(idioma, version);
        }
        // Apagado, al arrancar no se instala sola (ver main.rs).
        Estado::Lista { version } => return i18n::actualizacion_lista_apagadas(idioma, version),
        _ if !activo => Texto::ActualizacionesDesactivadas,
        Estado::Error(error) => return i18n::fallo_actualizacion(idioma, error),
        Estado::Desactivado => Texto::ActualizacionSinInstalador,
        Estado::Inactivo => Texto::ActualizacionSinBuscar,
        Estado::Comprobando => Texto::ActualizacionComprobando,
        Estado::Descargando => Texto::ActualizacionDescargando,
        Estado::AlDia => Texto::ActualizacionAlDia,
    };
    i18n::en_idioma(idioma, texto).to_owned()
}

/// Estado que `ASCUA_DEBUG_UPDATE` pinta en lugar del real, para hacer
/// capturas. Solo se conoce `al-dia`.
pub fn estado_de_depuracion(valor: &str) -> Option<Estado> {
    (valor == "al-dia").then_some(Estado::AlDia)
}

/// [`texto_estado`] con el estado de depuración, si lo hay, en lugar del real.
/// Solo cambia la frase: comprobar, descargar y reiniciar siguen como estaban.
pub fn texto_pintado(
    idioma: Idioma,
    depuracion: Option<&Estado>,
    estado: &Estado,
    activo: bool,
) -> String {
    match depuracion {
        Some(fingido) => texto_estado(idioma, fingido, true),
        None => texto_estado(idioma, estado, activo),
    }
}

/// Lo que comparten la interfaz y el hilo.
struct Compartido {
    /// El ajuste vigente: apagado, no se comprueba nada.
    activo: AtomicBool,
    estado: Mutex<Estado>,
    /// Paquete descargado, el que se aplica al reiniciar.
    paquete: Mutex<Option<VelopackAsset>>,
    ctx: egui::Context,
}

/// Un hilo que entra en pánico no deja el actualizador inservible.
fn bloquear<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Compartido {
    fn pasar_a(&self, nuevo: Estado) {
        let mut estado = bloquear(&self.estado);
        let siguiente = transicion(estado.clone(), nuevo);
        if *estado != siguiente {
            *estado = siguiente;
            self.ctx.request_repaint();
        }
    }
}

struct Instalado {
    gestor: UpdateManager,
    compartido: Arc<Compartido>,
    /// Despierta al hilo para que compruebe ya.
    despertar: Sender<()>,
}

/// Actualizador de la aplicación. El valor por defecto no hace nada.
#[derive(Default)]
pub struct Actualizador {
    instalado: Option<Instalado>,
}

impl Actualizador {
    /// Arranca el hilo de fondo. Con `por_entorno_apagado`
    /// (`ASCUA_NO_UPDATE=1`) o sin instalación de Velopack queda desactivado.
    pub fn iniciar(ctx: egui::Context, activo: bool, por_entorno_apagado: bool) -> Self {
        if por_entorno_apagado {
            return Self::default();
        }
        let fuente = GithubSource::new(REPOSITORIO, None, false);
        let Ok(gestor) = UpdateManager::new(fuente, None, None) else {
            return Self::default();
        };
        let compartido = Arc::new(Compartido {
            activo: AtomicBool::new(activo),
            estado: Mutex::new(Estado::Inactivo),
            paquete: Mutex::new(None),
            ctx,
        });
        let (despertar, peticiones) = channel();
        let (del_hilo, gestor_del_hilo) = (compartido.clone(), gestor.clone());
        let hilo = std::thread::Builder::new()
            .name("actualizador".to_owned())
            .spawn(move || bucle(&gestor_del_hilo, &del_hilo, &peticiones));
        if hilo.is_err() {
            return Self::default();
        }
        Self {
            instalado: Some(Instalado {
                gestor,
                compartido,
                despertar,
            }),
        }
    }

    pub fn estado(&self) -> Estado {
        self.instalado
            .as_ref()
            .map(|i| bloquear(&i.compartido.estado).clone())
            .unwrap_or_default()
    }

    /// Aplica el ajuste. Al encenderlo se comprueba enseguida.
    pub fn activar(&self, activo: bool) {
        if let Some(i) = &self.instalado
            && !i.compartido.activo.swap(activo, Ordering::Relaxed)
            && activo
        {
            let _ = i.despertar.send(());
        }
    }

    pub fn buscar_ahora(&self) {
        if let Some(i) = &self.instalado {
            let _ = i.despertar.send(());
        }
    }

    /// Lanza el instalador de la versión descargada, que espera a que este
    /// proceso termine y vuelve a abrir Ascua. Quien llama cierra la ventana:
    /// así la sesión y las descargas se cierran como en cualquier salida.
    pub fn preparar_reinicio(&self) -> Result<(), String> {
        let sin_paquete = || "no hay ninguna actualización descargada".to_owned();
        let instalado = self.instalado.as_ref().ok_or_else(sin_paquete)?;
        let paquete = bloquear(&instalado.compartido.paquete)
            .clone()
            .ok_or_else(sin_paquete)?;
        instalado
            .gestor
            .wait_exit_then_apply_updates(&paquete, false, true, Vec::<String>::new())
            .map_err(|e| e.to_string())
    }
}

fn bucle(gestor: &UpdateManager, compartido: &Compartido, peticiones: &Receiver<()>) {
    let mut espera = ESPERA_INICIAL;
    loop {
        if peticiones.recv_timeout(espera) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        espera = INTERVALO;
        if compartido.activo.load(Ordering::Relaxed)
            && let Err(e) = comprobar(gestor, compartido)
        {
            crate::diagnostico::log(&format!("actualizador: {e}"));
            compartido.pasar_a(Estado::Error(e.to_string()));
        }
    }
}

fn comprobar(gestor: &UpdateManager, compartido: &Compartido) -> Result<(), velopack::Error> {
    compartido.pasar_a(Estado::Comprobando);
    let UpdateCheck::UpdateAvailable(info) = gestor.check_for_updates()? else {
        compartido.pasar_a(Estado::AlDia);
        return Ok(());
    };
    compartido.pasar_a(Estado::Descargando);
    gestor.download_updates(&info, None)?;
    let paquete = info.TargetFullRelease.clone();
    let version = paquete.Version.clone();
    *bloquear(&compartido.paquete) = Some(paquete);
    compartido.pasar_a(Estado::Lista { version });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lista(version: &str) -> Estado {
        Estado::Lista {
            version: version.to_owned(),
        }
    }

    #[test]
    fn una_version_descargada_no_se_pierde() {
        for nuevo in [
            Estado::Comprobando,
            Estado::Descargando,
            Estado::AlDia,
            Estado::Error("sin red".to_owned()),
        ] {
            assert_eq!(transicion(lista("0.2.0"), nuevo), lista("0.2.0"));
        }
        // Una todavía más nueva sí la sustituye.
        assert_eq!(transicion(lista("0.2.0"), lista("0.3.0")), lista("0.3.0"));
        assert_eq!(
            transicion(Estado::Comprobando, Estado::AlDia),
            Estado::AlDia
        );
    }

    #[test]
    fn solo_se_busca_a_mano_si_hay_algo_que_hacer() {
        for estado in [
            Estado::Inactivo,
            Estado::AlDia,
            Estado::Error(String::new()),
        ] {
            assert!(puede_buscar(&estado, true), "{estado:?}");
            assert!(!puede_buscar(&estado, false), "{estado:?}");
        }
        for estado in [
            Estado::Desactivado,
            Estado::Comprobando,
            Estado::Descargando,
            lista("1.0.0"),
        ] {
            assert!(!puede_buscar(&estado, true), "{estado:?}");
        }
    }

    #[test]
    fn frases_de_estado() {
        let es = |estado: &Estado, activo| texto_estado(Idioma::Es, estado, activo);
        assert_eq!(es(&Estado::AlDia, true), "Al día");
        assert_eq!(es(&Estado::Comprobando, true), "Comprobando…");
        assert_eq!(es(&Estado::Descargando, true), "Descargando…");
        assert_eq!(
            es(&Estado::Desactivado, true),
            "No instalado con el instalador: actualizaciones desactivadas"
        );
        // Apagadas, no se dice que se está buscando ni que está al día.
        for estado in [
            Estado::Desactivado,
            Estado::Inactivo,
            Estado::Comprobando,
            Estado::Descargando,
            Estado::AlDia,
            Estado::Error("sin red".to_owned()),
        ] {
            assert_eq!(
                es(&estado, false),
                "Actualizaciones automáticas desactivadas",
                "{estado:?}"
            );
            assert_eq!(
                texto_estado(Idioma::En, &estado, false),
                "Automatic updates are off"
            );
        }
        assert_eq!(
            es(&lista("0.2.0"), true),
            "Versión 0.2.0 lista: se instalará al reiniciar"
        );
        // Lo ya descargado se anuncia, sin prometer que se instalará solo.
        assert_eq!(
            es(&lista("0.2.0"), false),
            "Actualizaciones automáticas desactivadas. La versión 0.2.0 ya está descargada: \
             solo se instalará si pulsas reiniciar para actualizar"
        );
        assert!(es(&Estado::Error("sin red".to_owned()), true).contains("sin red"));
        assert_eq!(
            texto_estado(Idioma::En, &lista("0.2.0"), true),
            "Version 0.2.0 ready: it will be installed on restart"
        );
    }

    #[test]
    fn el_estado_de_depuracion_solo_cambia_la_frase() {
        let al_dia = estado_de_depuracion("al-dia");
        assert_eq!(al_dia, Some(Estado::AlDia));
        for valor in ["", "AL-DIA", "al-dia ", "lista", "1"] {
            assert_eq!(estado_de_depuracion(valor), None, "{valor:?}");
        }
        // También con las actualizaciones apagadas, como en las capturas.
        let pintado = |idioma, fingido: Option<&Estado>| {
            texto_pintado(idioma, fingido, &Estado::Desactivado, false)
        };
        assert_eq!(pintado(Idioma::Es, al_dia.as_ref()), "Al día");
        assert_eq!(pintado(Idioma::En, al_dia.as_ref()), "Up to date");
        assert_eq!(
            pintado(Idioma::Es, None),
            "Actualizaciones automáticas desactivadas"
        );
    }

    #[test]
    fn sin_actualizador_no_hay_nada_que_aplicar() {
        let actualizador = Actualizador::default();
        assert_eq!(actualizador.estado(), Estado::Desactivado);
        assert!(actualizador.preparar_reinicio().is_err());
        let apagado = Actualizador::iniciar(egui::Context::default(), true, true);
        assert_eq!(apagado.estado(), Estado::Desactivado);
    }
}
