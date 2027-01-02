//! Textos de la interfaz en español e inglés, sin dependencias externas.
//!
//! Los textos fijos son variantes de [`Texto`]; `espanol` e `ingles` son `match`
//! exhaustivos, así que el compilador exige que cada uno exista en los dos
//! idiomas. Los textos con datos variables son funciones que reciben el idioma:
//! cada idioma escribe la frase entera, con su propio orden de palabras.
//!
//! Todo aquí es puro salvo el idioma vigente (`fijar` / `idioma` / `t`), que la
//! aplicación establece al arrancar y al cambiar el ajuste.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Idioma {
    #[default]
    Es,
    En,
}

impl Idioma {
    /// Código con el que se escribe en `ASCUA_LANG`, en el ajuste y en el
    /// atributo `lang` de las páginas internas.
    pub fn codigo(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }

    pub fn desde_codigo(codigo: &str) -> Option<Self> {
        [Self::Es, Self::En]
            .into_iter()
            .find(|i| i.codigo().eq_ignore_ascii_case(codigo))
    }

    /// A partir de un nombre de configuración regional de Windows (`es-ES`,
    /// `en-US`…): español si la lengua es `es`, inglés en cualquier otro caso.
    pub fn desde_configuracion(nombre: &str) -> Self {
        let lengua = nombre.split(['-', '_']).next().unwrap_or("");
        if lengua.eq_ignore_ascii_case("es") {
            Self::Es
        } else {
            Self::En
        }
    }
}

static VIGENTE: AtomicU8 = AtomicU8::new(0);

/// Fija el idioma de toda la interfaz.
pub fn fijar(idioma: Idioma) {
    VIGENTE.store(idioma as u8, Ordering::Relaxed);
}

/// Idioma vigente de la interfaz.
pub fn idioma() -> Idioma {
    if VIGENTE.load(Ordering::Relaxed) == Idioma::En as u8 {
        Idioma::En
    } else {
        Idioma::Es
    }
}

/// Texto en el idioma vigente.
pub fn t(texto: Texto) -> &'static str {
    en_idioma(idioma(), texto)
}

/// Texto en un idioma concreto.
pub fn en_idioma(idioma: Idioma, texto: Texto) -> &'static str {
    match idioma {
        Idioma::Es => espanol(texto),
        Idioma::En => ingles(texto),
    }
}

/// Declara el enum y la lista de todas sus variantes, para poder recorrerlas.
macro_rules! textos {
    ($($nombre:ident,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Texto {
            $($nombre,)*
        }

        #[cfg(test)]
        impl Texto {
            pub const TODOS: &[Texto] = &[$(Texto::$nombre,)*];
        }
    };
}

textos! {
    // Pestañas, grupos y ventana.
    NuevaPestana,
    NuevaPrivada,
    NavegacionPrivada,
    AyudaNuevaPestana,
    PlegarColumna,
    DesplegarColumna,
    AlternarColumna,
    ColumnaAutomatica,
    CerrarPestana,
    FijarPestana,
    DesfijarPestana,
    SilenciarPestana,
    QuitarSilencio,
    NombreDelGrupo,
    BuscarPestanas,
    BorrarBusqueda,
    SinCoincidencias,
    SueltaParaFijar,
    Aceptar,
    Cancelar,
    Suspender,
    Reanudar,
    NuevoGrupo,
    QuitarDelGrupo,
    CerrarMenu,
    Renombrar,
    Color,
    DeshacerGrupo,
    MoverAGrupo,
    PlegarGrupo,
    DesplegarGrupo,
    Minimizar,
    Maximizar,
    Restaurar,
    Cerrar,
    // Barra de herramientas.
    AyudaAtras,
    AyudaAdelante,
    AyudaRecargar,
    AyudaQuitarMarcador,
    AyudaGuardarMarcador,
    AyudaMarcadores,
    AyudaHistorial,
    AyudaDescargas,
    Menu,
    InformacionDelSitio,
    BuscaOEscribeUrl,
    PaginaDeAscua,
    CargandoFiltros,
    BloqueoApagado,
    Bloquear,
    Permitir,
    Recordar,
    // Menú y paleta.
    Comandos,
    Marcadores,
    Historial,
    Descargas,
    Ajustes,
    AbrirEnPredeterminado,
    // Asistente.
    Asistente,
    AbrirAsistente,
    PreguntarPagina,
    CambiarAsistente,
    SinAsistente,
    NotaAsistente,
    ElegirAsistente,
    AbrirEnPestana,
    Atras,
    Adelante,
    Recargar,
    AlternarMarcador,
    AlternarBloqueo,
    PestanasAbiertas,
    PistaPaleta,
    // Información del sitio.
    ConexionSegura,
    ConexionNoSegura,
    AvisoNoSegura,
    PaginaInterna,
    Permisos,
    SinPermisos,
    Permitido,
    Bloqueado,
    Restablecer,
    CookiesYDatos,
    BorrarCookies,
    SeEliminaranCookies,
    SinDatos,
    // Permisos.
    PermisoUbicacion,
    PermisoCamara,
    PermisoMicrofono,
    PermisoNotificaciones,
    PermisoPortapapeles,
    PermisoOtro,
    // Historial y marcadores.
    BuscarEnHistorial,
    HistorialVacio,
    NuevaCarpeta,
    Nombre,
    Crear,
    SinMarcadores,
    Borrar,
    Mover,
    Raiz,
    // Ajustes.
    SeccionIdioma,
    IdiomaAutomatico,
    Espanol,
    Ingles,
    SeccionBusqueda,
    Buscador,
    Personalizado,
    PlantillaDeBusqueda,
    EjemploPlantilla,
    UsaMarcador,
    PlantillaNoValida,
    CarpetaDeDestino,
    CarpetaVacia,
    SeccionRendimiento,
    SuspenderTras,
    SuspensionAdaptativa,
    CalidadAdaptativa,
    LimiteProcesos,
    AlReiniciar,
    SeccionBloqueo,
    BloquearYoutube,
    NotaYoutube,
    ActualizarListas,
    NotaListas,
    SinListas,
    // Actualizaciones.
    SeccionActualizaciones,
    ActualizarAutomaticamente,
    BuscarAhora,
    ReiniciarYActualizar,
    NotaActualizaciones,
    ActualizacionSinBuscar,
    ActualizacionComprobando,
    ActualizacionDescargando,
    ActualizacionAlDia,
    ActualizacionSinInstalador,
    ActualizacionesDesactivadas,
    NoSeActualizo,
    OtraVentanaAlActualizar,
    // Descargas.
    VaciarLista,
    SinDescargas,
    PendienteConfirmacion,
    ArchivoNoEncontrado,
    Pausar,
    VerAviso,
    Abrir,
    MostrarEnCarpeta,
    QuitarDeLista,
    AvisoPeligroso,
    AbrirDeTodosModos,
    NoAbrir,
    Cancelada,
    Interrumpida,
    NombreDescarga,
    // Motivos de interrupción.
    MotivoCierre,
    MotivoMotorReiniciado,
    MotivoAccesoDenegado,
    MotivoDiscoLleno,
    MotivoNombreLargo,
    MotivoArchivoGrande,
    MotivoArchivoMalicioso,
    MotivoBloqueada,
    MotivoSinConexion,
    MotivoTiempoAgotado,
    MotivoRed,
    MotivoServidorNoPermite,
    MotivoCertificado,
    MotivoIncompleto,
    MotivoServidor,
    MotivoDescarga,
    // Avisos y errores.
    NoSeGuardoAjuste,
    NoSeAbrioNavegador,
    NoSeAbrioEmergente,
    PestanaReiniciada,
    PaginaNoResponde,
    MotorReiniciado,
    SinHwnd,
    NoSeReanuda,
    NoSeAbrioArchivo,
    NoSeAbrioCarpeta,
    AvisoEnPrivada,
    AvisoEnNormal,
    NoSeMuestraAviso,
    // Páginas internas. `**así**` marca negrita (ver motor/paginas.rs).
    PaginaPista,
    PaginaIr,
    PrivadaPista,
    PrivadaIntro,
    PrivadaTitulo,
    PrivadaNoRegistra,
    PrivadaNoConserva,
    PrivadaBloquea,
    PrivadaNoOculta,
    // Paneles de la columna, ajustes y paleta.
    Hoy,
    Ayer,
    SinCarpetas,
    ColumnaDePestanas,
    PlegarColumnaAjuste,
    IrALaPestana,
    EtiquetaPrivada,
}

fn espanol(texto: Texto) -> &'static str {
    use Texto as T;
    match texto {
        T::NuevaPestana => "Nueva pestaña",
        T::BuscarPestanas => "Buscar pestañas",
        T::BorrarBusqueda => "Borrar la búsqueda",
        T::SinCoincidencias => "Ninguna pestaña coincide.",
        T::SueltaParaFijar => "Suelta aquí para fijar",
        T::NuevaPrivada => "Nueva pestaña privada",
        T::NavegacionPrivada => "Navegación privada",
        T::AyudaNuevaPestana => "Nueva pestaña (Ctrl+T)",
        T::PlegarColumna => "Plegar la columna de pestañas",
        T::DesplegarColumna => "Desplegar la columna de pestañas",
        T::AlternarColumna => "Plegar o desplegar la columna",
        T::ColumnaAutomatica => "La columna se pliega sola en ventanas estrechas",
        T::CerrarPestana => "Cerrar pestaña",
        T::FijarPestana => "Fijar pestaña",
        T::DesfijarPestana => "Desfijar pestaña",
        T::SilenciarPestana => "Silenciar pestaña",
        T::QuitarSilencio => "Quitar silencio",
        T::NombreDelGrupo => "Nombre del grupo:",
        T::Aceptar => "OK",
        T::Cancelar => "Cancelar",
        T::Suspender => "Suspender",
        T::Reanudar => "Reanudar",
        T::NuevoGrupo => "Nuevo grupo",
        T::QuitarDelGrupo => "Sacar del grupo",
        T::CerrarMenu => "Cerrar menú",
        T::Renombrar => "Renombrar",
        T::Color => "Color:",
        T::DeshacerGrupo => "Deshacer grupo",
        T::MoverAGrupo => "Mover a un grupo",
        T::PlegarGrupo => "Plegar grupo",
        T::DesplegarGrupo => "Desplegar grupo",
        T::Minimizar => "Minimizar",
        T::Maximizar => "Maximizar",
        T::Restaurar => "Restaurar",
        T::Cerrar => "Cerrar",
        T::AyudaAtras => "Atrás (Alt+←)",
        T::AyudaAdelante => "Adelante (Alt+→)",
        T::AyudaRecargar => "Recargar (F5)",
        T::AyudaQuitarMarcador => "Quitar de marcadores (Ctrl+D)",
        T::AyudaGuardarMarcador => "Guardar en marcadores (Ctrl+D)",
        T::AyudaMarcadores => "Marcadores (Ctrl+Shift+B)",
        T::AyudaHistorial => "Historial (Ctrl+H)",
        T::AyudaDescargas => "Descargas (Ctrl+J)",
        T::Menu => "Menú",
        T::InformacionDelSitio => "Información del sitio",
        T::BuscaOEscribeUrl => "Busca o escribe una URL",
        T::PaginaDeAscua => "Página de Ascua",
        T::CargandoFiltros => "Bloqueo de anuncios: cargando listas de filtros…",
        T::BloqueoApagado => "off",
        T::Bloquear => "Bloquear",
        T::Permitir => "Permitir",
        T::Recordar => "Recordar",
        T::Comandos => "Comandos",
        T::Marcadores => "Marcadores",
        T::Historial => "Historial",
        T::Descargas => "Descargas",
        T::Ajustes => "Ajustes",
        T::AbrirEnPredeterminado => "Abrir en el predeterminado",
        T::Asistente => "Asistente",
        T::AbrirAsistente => "Abrir asistente",
        T::PreguntarPagina => "Preguntar sobre esta página",
        T::CambiarAsistente => "Cambiar de asistente",
        T::SinAsistente => "Ninguno",
        T::NotaAsistente => {
            "Ascua no tiene IA propia ni envía nada por su cuenta: abre la web del asistente que elijas, con tu sesión, como una pestaña."
        }
        T::ElegirAsistente => "Elige un asistente",
        T::AbrirEnPestana => "Abrir en una pestaña",
        T::Atras => "Atrás",
        T::Adelante => "Adelante",
        T::Recargar => "Recargar",
        T::AlternarMarcador => "Añadir o quitar marcador",
        T::AlternarBloqueo => "Activar o desactivar el bloqueo de anuncios en este sitio",
        T::PestanasAbiertas => "Pestañas abiertas",
        T::PistaPaleta => "Escribe un comando, una pestaña o una dirección",
        T::ConexionSegura => "La conexión es segura (HTTPS)",
        T::ConexionNoSegura => "La conexión NO es segura (HTTP)",
        T::AvisoNoSegura => "No introduzcas contraseñas ni datos de pago en este sitio.",
        T::PaginaInterna => "Página interna de Ascua",
        T::Permisos => "Permisos",
        T::SinPermisos => {
            "Este sitio no tiene permisos configurados. Se te preguntará cuando los pida."
        }
        T::Permitido => "Permitido",
        T::Bloqueado => "Bloqueado",
        T::Restablecer => "Restablecer",
        T::CookiesYDatos => "Cookies y datos del sitio",
        T::BorrarCookies => "Borrar cookies y datos de este sitio",
        T::SeEliminaranCookies => "Se eliminarán las cookies y el estado de sesión de este sitio.",
        T::SinDatos => "Sin datos para esta página.",
        T::PermisoUbicacion => "Ubicación",
        T::PermisoCamara => "Cámara",
        T::PermisoMicrofono => "Micrófono",
        T::PermisoNotificaciones => "Notificaciones",
        T::PermisoPortapapeles => "Portapapeles",
        T::PermisoOtro => "Otro permiso",
        T::BuscarEnHistorial => "Buscar en el historial…",
        T::HistorialVacio => "No hay páginas en el historial.",
        T::NuevaCarpeta => "Nueva carpeta",
        T::Nombre => "Nombre:",
        T::Crear => "Crear",
        T::SinMarcadores => {
            "Sin marcadores. Usa la estrella o Ctrl+D para guardar la página actual."
        }
        T::Borrar => "Borrar",
        T::Mover => "Mover",
        T::Raiz => "Raíz",
        T::SeccionIdioma => "Idioma",
        T::IdiomaAutomatico => "Automático (idioma de Windows)",
        T::Espanol => "Español",
        T::Ingles => "English",
        T::SeccionBusqueda => "Búsqueda",
        T::Buscador => "Buscador",
        T::Personalizado => "Personalizado",
        T::PlantillaDeBusqueda => "Plantilla de búsqueda",
        T::EjemploPlantilla => "https://ejemplo.com/buscar?q=%s",
        T::UsaMarcador => "Usa %s donde va la búsqueda",
        T::PlantillaNoValida => {
            "Plantilla no válida: debe empezar por https:// o http:// y contener %s una sola \
             vez. Mientras tanto se usa DuckDuckGo."
        }
        T::CarpetaDeDestino => "Carpeta de destino",
        T::CarpetaVacia => "Vacío: se usa tu carpeta Descargas",
        T::SeccionRendimiento => "Rendimiento",
        T::SuspenderTras => "Suspender las pestañas inactivas tras",
        T::SuspensionAdaptativa => "Suspensión adaptativa según la memoria del sistema",
        T::CalidadAdaptativa => "Calidad de imagen adaptativa",
        T::LimiteProcesos => "Límite de procesos de página",
        T::AlReiniciar => "Se aplica al reiniciar Ascua",
        T::SeccionBloqueo => "Bloqueo de anuncios",
        T::BloquearYoutube => "Bloquear anuncios en YouTube",
        T::NotaYoutube => {
            "Se aplica al recargar la página. El filtrado de red de las listas sigue activo."
        }
        T::ActualizarListas => "Actualizar las listas de bloqueo",
        T::NotaListas => {
            "Se descargan de easylist.to y GitHub al arrancar si faltan o tienen más de 7 días. \
             Apagado, se usan las que ya estén descargadas."
        }
        T::SinListas => "No hay listas de bloqueo: las peticiones de red no se filtran.",
        T::SeccionActualizaciones => "Actualizaciones",
        T::ActualizarAutomaticamente => "Buscar e instalar actualizaciones automáticamente",
        T::BuscarAhora => "Buscar ahora",
        T::ReiniciarYActualizar => "Reiniciar y actualizar",
        T::NotaActualizaciones => {
            "La comprobación consulta la API pública de GitHub (api.github.com) y descarga de \
             GitHub, sin ningún identificador. Se puede desactivar aquí."
        }
        T::ActualizacionSinBuscar => "Todavía no se ha buscado",
        T::ActualizacionComprobando => "Comprobando…",
        T::ActualizacionDescargando => "Descargando…",
        T::ActualizacionAlDia => "Al día",
        T::ActualizacionSinInstalador => {
            "No instalado con el instalador: actualizaciones desactivadas"
        }
        T::ActualizacionesDesactivadas => "Actualizaciones automáticas desactivadas",
        T::NoSeActualizo => "No se pudo iniciar la actualización",
        T::OtraVentanaAlActualizar => "Hay otra ventana de Ascua abierta; se cerrará al actualizar",
        T::VaciarLista => "Vaciar lista",
        T::SinDescargas => "No hay descargas",
        T::PendienteConfirmacion => "Pendiente de tu confirmación en el aviso de seguridad",
        T::ArchivoNoEncontrado => "Archivo no encontrado",
        T::Pausar => "Pausar",
        T::VerAviso => "Ver aviso de seguridad",
        T::Abrir => "Abrir",
        T::MostrarEnCarpeta => "Mostrar en carpeta",
        T::QuitarDeLista => "Quitar de la lista",
        T::AvisoPeligroso => "Este archivo puede modificar tu equipo. ¿Abrir de todos modos?",
        T::AbrirDeTodosModos => "Abrir de todos modos",
        T::NoAbrir => "No abrir",
        T::Cancelada => "Cancelada",
        T::Interrumpida => "Interrumpida",
        T::NombreDescarga => "descarga",
        T::MotivoCierre => "Ascua se cerró",
        T::MotivoMotorReiniciado => "el motor web se reinició",
        T::MotivoAccesoDenegado => "acceso denegado",
        T::MotivoDiscoLleno => "disco lleno",
        T::MotivoNombreLargo => "nombre demasiado largo",
        T::MotivoArchivoGrande => "archivo demasiado grande",
        T::MotivoArchivoMalicioso => "archivo malicioso",
        T::MotivoBloqueada => "bloqueada por seguridad",
        T::MotivoSinConexion => "sin conexión",
        T::MotivoTiempoAgotado => "tiempo de espera agotado",
        T::MotivoRed => "error de red",
        T::MotivoServidorNoPermite => "el servidor no lo permite",
        T::MotivoCertificado => "certificado del servidor no válido",
        T::MotivoIncompleto => "archivo incompleto",
        T::MotivoServidor => "error del servidor",
        T::MotivoDescarga => "error al descargar",
        T::NoSeGuardoAjuste => "No se pudo guardar el ajuste",
        T::NoSeAbrioNavegador => "No se pudo abrir el navegador predeterminado",
        T::NoSeAbrioEmergente => "No se pudo abrir la ventana emergente",
        T::PestanaReiniciada => "La pestaña se reinició tras un fallo del renderizador",
        T::PaginaNoResponde => "La página no responde (F5 para recargar)",
        T::MotorReiniciado => "WebView2 se reinició; las pestañas se recargarán al activarlas",
        T::SinHwnd => "No se pudo obtener el HWND de la ventana",
        T::NoSeReanuda => "No se puede reanudar esta descarga",
        T::NoSeAbrioArchivo => "No se pudo abrir el archivo",
        T::NoSeAbrioCarpeta => "No se pudo abrir la carpeta",
        T::AvisoEnPrivada => "Cambia a una pestaña privada para ver el aviso",
        T::AvisoEnNormal => "Cambia a una pestaña normal para ver el aviso",
        T::NoSeMuestraAviso => "No se puede mostrar el aviso de esta descarga",
        T::PaginaPista => "Busca o escribe una dirección",
        T::PaginaIr => "Ir",
        T::PrivadaPista => "Busca en privado o escribe una URL",
        T::PrivadaIntro => {
            "Esta pestaña **no guarda** tu historial, cookies ni datos de sitios. Al cerrarla, \
             no queda rastro en Ascua."
        }
        T::PrivadaTitulo => "En privado, Ascua:",
        T::PrivadaNoRegistra => "No registra las páginas que visitas.",
        T::PrivadaNoConserva => "No conserva cookies ni caché al cerrar.",
        T::PrivadaBloquea => "Sigue bloqueando anuncios y rastreadores.",
        T::PrivadaNoOculta => {
            "No te oculta de tu red, tu proveedor de internet ni los sitios que visitas."
        }
        T::Hoy => "Hoy",
        T::Ayer => "Ayer",
        T::SinCarpetas => "No hay otras carpetas",
        T::ColumnaDePestanas => "Columna de pestañas",
        T::PlegarColumnaAjuste => "Plegar la columna (solo iconos)",
        T::IrALaPestana => "Ir a la pestaña",
        T::EtiquetaPrivada => "privada",
    }
}

fn ingles(texto: Texto) -> &'static str {
    use Texto as T;
    match texto {
        T::NuevaPestana => "New tab",
        T::BuscarPestanas => "Search tabs",
        T::BorrarBusqueda => "Clear search",
        T::SinCoincidencias => "No matching tabs.",
        T::SueltaParaFijar => "Drop here to pin",
        T::NuevaPrivada => "New private tab",
        T::NavegacionPrivada => "Private browsing",
        T::AyudaNuevaPestana => "New tab (Ctrl+T)",
        T::PlegarColumna => "Collapse the tab column",
        T::DesplegarColumna => "Expand the tab column",
        T::AlternarColumna => "Collapse or expand the sidebar",
        T::ColumnaAutomatica => "The column folds by itself in narrow windows",
        T::CerrarPestana => "Close tab",
        T::FijarPestana => "Pin tab",
        T::DesfijarPestana => "Unpin tab",
        T::SilenciarPestana => "Mute tab",
        T::QuitarSilencio => "Unmute tab",
        T::NombreDelGrupo => "Group name:",
        T::Aceptar => "OK",
        T::Cancelar => "Cancel",
        T::Suspender => "Sleep",
        T::Reanudar => "Resume",
        T::NuevoGrupo => "New group",
        T::QuitarDelGrupo => "Remove from group",
        T::CerrarMenu => "Close menu",
        T::Renombrar => "Rename",
        T::Color => "Color:",
        T::DeshacerGrupo => "Ungroup",
        T::MoverAGrupo => "Move to a group",
        T::PlegarGrupo => "Collapse group",
        T::DesplegarGrupo => "Expand group",
        T::Minimizar => "Minimize",
        T::Maximizar => "Maximize",
        T::Restaurar => "Restore",
        T::Cerrar => "Close",
        T::AyudaAtras => "Back (Alt+←)",
        T::AyudaAdelante => "Forward (Alt+→)",
        T::AyudaRecargar => "Reload (F5)",
        T::AyudaQuitarMarcador => "Remove bookmark (Ctrl+D)",
        T::AyudaGuardarMarcador => "Bookmark this page (Ctrl+D)",
        T::AyudaMarcadores => "Bookmarks (Ctrl+Shift+B)",
        T::AyudaHistorial => "History (Ctrl+H)",
        T::AyudaDescargas => "Downloads (Ctrl+J)",
        T::Menu => "Menu",
        T::InformacionDelSitio => "Site information",
        T::BuscaOEscribeUrl => "Search or enter a URL",
        T::PaginaDeAscua => "Ascua page",
        T::CargandoFiltros => "Ad blocking: loading filter lists…",
        T::BloqueoApagado => "off",
        T::Bloquear => "Block",
        T::Permitir => "Allow",
        T::Recordar => "Remember",
        T::Comandos => "Commands",
        T::Marcadores => "Bookmarks",
        T::Historial => "History",
        T::Descargas => "Downloads",
        T::Ajustes => "Settings",
        T::AbrirEnPredeterminado => "Open in default browser",
        T::Asistente => "Assistant",
        T::AbrirAsistente => "Open assistant",
        T::PreguntarPagina => "Ask about this page",
        T::CambiarAsistente => "Change assistant",
        T::SinAsistente => "None",
        T::NotaAsistente => {
            "Ascua has no AI of its own and sends nothing by itself: it opens the website of the assistant you choose, with your session, like a tab."
        }
        T::ElegirAsistente => "Choose an assistant",
        T::AbrirEnPestana => "Open in a tab",
        T::Atras => "Back",
        T::Adelante => "Forward",
        T::Recargar => "Reload",
        T::AlternarMarcador => "Add or remove bookmark",
        T::AlternarBloqueo => "Turn ad blocking on or off for this site",
        T::PestanasAbiertas => "Open tabs",
        T::PistaPaleta => "Type a command, tab or address",
        T::ConexionSegura => "Connection is secure (HTTPS)",
        T::ConexionNoSegura => "Connection is NOT secure (HTTP)",
        T::AvisoNoSegura => "Don't enter passwords or payment details on this site.",
        T::PaginaInterna => "Internal Ascua page",
        T::Permisos => "Permissions",
        T::SinPermisos => {
            "This site has no permissions set. You'll be asked when it requests them."
        }
        T::Permitido => "Allowed",
        T::Bloqueado => "Blocked",
        T::Restablecer => "Reset",
        T::CookiesYDatos => "Cookies and site data",
        T::BorrarCookies => "Delete cookies and data for this site",
        T::SeEliminaranCookies => "This site's cookies and sign-in state will be deleted.",
        T::SinDatos => "No data for this page.",
        T::PermisoUbicacion => "Location",
        T::PermisoCamara => "Camera",
        T::PermisoMicrofono => "Microphone",
        T::PermisoNotificaciones => "Notifications",
        T::PermisoPortapapeles => "Clipboard",
        T::PermisoOtro => "Other permission",
        T::BuscarEnHistorial => "Search history…",
        T::HistorialVacio => "No pages in your history.",
        T::NuevaCarpeta => "New folder",
        T::Nombre => "Name:",
        T::Crear => "Create",
        T::SinMarcadores => "No bookmarks. Use the star or Ctrl+D to save the current page.",
        T::Borrar => "Delete",
        T::Mover => "Move",
        T::Raiz => "Top level",
        T::SeccionIdioma => "Language",
        T::IdiomaAutomatico => "Automatic (Windows language)",
        T::Espanol => "Español",
        T::Ingles => "English",
        T::SeccionBusqueda => "Search",
        T::Buscador => "Search engine",
        T::Personalizado => "Custom",
        T::PlantillaDeBusqueda => "Search URL template",
        T::EjemploPlantilla => "https://example.com/search?q=%s",
        T::UsaMarcador => "Use %s where the search terms go",
        T::PlantillaNoValida => {
            "Invalid template: it must start with https:// or http:// and contain %s exactly \
             once. DuckDuckGo is used in the meantime."
        }
        T::CarpetaDeDestino => "Download folder",
        T::CarpetaVacia => "Empty: your Downloads folder is used",
        T::SeccionRendimiento => "Performance",
        T::SuspenderTras => "Put inactive tabs to sleep after",
        T::SuspensionAdaptativa => "Adaptive tab sleeping based on system memory",
        T::CalidadAdaptativa => "Adaptive image quality",
        T::LimiteProcesos => "Page process limit",
        T::AlReiniciar => "Takes effect after restarting Ascua",
        T::SeccionBloqueo => "Ad blocking",
        T::BloquearYoutube => "Block ads on YouTube",
        T::NotaYoutube => {
            "Takes effect when you reload the page. Network filtering from the lists stays on."
        }
        T::ActualizarListas => "Update blocking lists",
        T::NotaListas => {
            "They are downloaded from easylist.to and GitHub at startup if missing or more than \
             7 days old. When off, the lists already downloaded are used."
        }
        T::SinListas => "There are no blocking lists: network requests are not filtered.",
        T::SeccionActualizaciones => "Updates",
        T::ActualizarAutomaticamente => "Check for and install updates automatically",
        T::BuscarAhora => "Check now",
        T::ReiniciarYActualizar => "Restart and update",
        T::NotaActualizaciones => {
            "Checking queries GitHub's public API (api.github.com) and downloads from GitHub, \
             without any identifier. You can turn it off here."
        }
        T::ActualizacionSinBuscar => "Not checked yet",
        T::ActualizacionComprobando => "Checking…",
        T::ActualizacionDescargando => "Downloading…",
        T::ActualizacionAlDia => "Up to date",
        T::ActualizacionSinInstalador => "Not installed with the installer: updates are off",
        T::ActualizacionesDesactivadas => "Automatic updates are off",
        T::NoSeActualizo => "Couldn't start the update",
        T::OtraVentanaAlActualizar => "Another Ascua window is open; the update will close it",
        T::VaciarLista => "Clear list",
        T::SinDescargas => "No downloads",
        T::PendienteConfirmacion => "Waiting for you to confirm in the security warning",
        T::ArchivoNoEncontrado => "File not found",
        T::Pausar => "Pause",
        T::VerAviso => "View security warning",
        T::Abrir => "Open",
        T::MostrarEnCarpeta => "Show in folder",
        T::QuitarDeLista => "Remove from list",
        T::AvisoPeligroso => "This file can make changes to your device. Open it anyway?",
        T::AbrirDeTodosModos => "Open anyway",
        T::NoAbrir => "Don't open",
        T::Cancelada => "Canceled",
        T::Interrumpida => "Interrupted",
        T::NombreDescarga => "download",
        T::MotivoCierre => "Ascua was closed",
        T::MotivoMotorReiniciado => "the web engine restarted",
        T::MotivoAccesoDenegado => "access denied",
        T::MotivoDiscoLleno => "disk full",
        T::MotivoNombreLargo => "file name too long",
        T::MotivoArchivoGrande => "file too large",
        T::MotivoArchivoMalicioso => "malicious file",
        T::MotivoBloqueada => "blocked for security reasons",
        T::MotivoSinConexion => "no connection",
        T::MotivoTiempoAgotado => "connection timed out",
        T::MotivoRed => "network error",
        T::MotivoServidorNoPermite => "the server doesn't allow it",
        T::MotivoCertificado => "invalid server certificate",
        T::MotivoIncompleto => "incomplete file",
        T::MotivoServidor => "server error",
        T::MotivoDescarga => "download error",
        T::NoSeGuardoAjuste => "Couldn't save the setting",
        T::NoSeAbrioNavegador => "Couldn't open the default browser",
        T::NoSeAbrioEmergente => "Couldn't open the pop-up window",
        T::PestanaReiniciada => "The tab was restarted after a renderer crash",
        T::PaginaNoResponde => "The page isn't responding (F5 to reload)",
        T::MotorReiniciado => "WebView2 restarted; tabs will reload when you open them",
        T::SinHwnd => "Couldn't get the window handle (HWND)",
        T::NoSeReanuda => "This download can't be resumed",
        T::NoSeAbrioArchivo => "Couldn't open the file",
        T::NoSeAbrioCarpeta => "Couldn't open the folder",
        T::AvisoEnPrivada => "Switch to a private tab to see the warning",
        T::AvisoEnNormal => "Switch to a normal tab to see the warning",
        T::NoSeMuestraAviso => "The warning for this download can't be shown",
        T::PaginaPista => "Search or enter an address",
        T::PaginaIr => "Go",
        T::PrivadaPista => "Search privately or enter a URL",
        T::PrivadaIntro => {
            "This tab **doesn't save** your history, cookies or site data. Once you close \
             it, no trace is left in Ascua."
        }
        T::PrivadaTitulo => "In private browsing, Ascua:",
        T::PrivadaNoRegistra => "Doesn't record the pages you visit.",
        T::PrivadaNoConserva => "Doesn't keep cookies or cache after closing.",
        T::PrivadaBloquea => "Keeps blocking ads and trackers.",
        T::PrivadaNoOculta => {
            "It doesn't hide you from your network, your internet provider or the sites you \
             visit."
        }
        T::Hoy => "Today",
        T::Ayer => "Yesterday",
        T::SinCarpetas => "No other folders",
        T::ColumnaDePestanas => "Tab column",
        T::PlegarColumnaAjuste => "Collapse the column (icons only)",
        T::IrALaPestana => "Switch to tab",
        T::EtiquetaPrivada => "private",
    }
}

// ---- Textos con datos variables ----

/// Singular solo para 1; el 0 va en plural en los dos idiomas.
fn plural(n: u64, uno: &'static str, varios: &'static str) -> &'static str {
    if n == 1 { uno } else { varios }
}

pub fn porcentaje(idioma: Idioma, n: u64) -> String {
    match idioma {
        Idioma::Es => format!("{n} %"),
        Idioma::En => format!("{n}%"),
    }
}

/// Número ya escrito con punto decimal, con el separador del idioma.
pub fn decimal(idioma: Idioma, numero: &str) -> String {
    match idioma {
        Idioma::Es => numero.replace('.', ","),
        Idioma::En => numero.to_owned(),
    }
}

pub fn entrecomillar(idioma: Idioma, texto: &str) -> String {
    match idioma {
        Idioma::Es => format!("«{texto}»"),
        Idioma::En => format!("“{texto}”"),
    }
}

/// Nombre por defecto del grupo número `n` (se guarda tal cual).
pub fn nombre_grupo(idioma: Idioma, n: usize) -> String {
    match idioma {
        Idioma::Es => format!("Grupo {n}"),
        Idioma::En => format!("Group {n}"),
    }
}

/// Cabecera del menú de un grupo.
pub fn titulo_grupo(idioma: Idioma, nombre: &str) -> String {
    let nombre = entrecomillar(idioma, nombre);
    match idioma {
        Idioma::Es => format!("Grupo {nombre}"),
        Idioma::En => format!("Group {nombre}"),
    }
}

/// Fila de la paleta que busca lo escrito.
pub fn buscar(idioma: Idioma, consulta: &str) -> String {
    let consulta = entrecomillar(idioma, consulta);
    match idioma {
        Idioma::Es => format!("Buscar {consulta}"),
        Idioma::En => format!("Search {consulta}"),
    }
}

/// Fila de la paleta que pregunta lo escrito al asistente; `None` mientras no
/// se haya elegido.
pub fn preguntar_a(idioma: Idioma, nombre: Option<&str>, consulta: &str) -> String {
    match (idioma, nombre) {
        (Idioma::Es, Some(nombre)) => format!("Preguntar a {nombre}: {consulta}"),
        (Idioma::Es, None) => format!("Preguntar a un asistente: {consulta}"),
        (Idioma::En, Some(nombre)) => format!("Ask {nombre}: {consulta}"),
        (Idioma::En, None) => format!("Ask an assistant: {consulta}"),
    }
}

/// Fila de la paleta que va a la dirección escrita.
pub fn ir_a(idioma: Idioma, url: &str) -> String {
    match idioma {
        Idioma::Es => format!("Ir a {url}"),
        Idioma::En => format!("Go to {url}"),
    }
}

/// Tipo de permiso que pide un sitio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Permiso {
    Ubicacion,
    Camara,
    Microfono,
    Notificaciones,
    Portapapeles,
    Otro,
}

impl Permiso {
    /// Nombre corto, para la información del sitio.
    pub fn nombre(self) -> Texto {
        match self {
            Self::Ubicacion => Texto::PermisoUbicacion,
            Self::Camara => Texto::PermisoCamara,
            Self::Microfono => Texto::PermisoMicrofono,
            Self::Notificaciones => Texto::PermisoNotificaciones,
            Self::Portapapeles => Texto::PermisoPortapapeles,
            Self::Otro => Texto::PermisoOtro,
        }
    }
}

pub fn pregunta_permiso(idioma: Idioma, origen: &str, permiso: Permiso) -> String {
    use Permiso as P;
    match idioma {
        Idioma::Es => {
            let accion = match permiso {
                P::Ubicacion => "conocer tu ubicación",
                P::Camara => "usar tu cámara",
                P::Microfono => "usar tu micrófono",
                P::Notificaciones => "enviarte notificaciones",
                P::Portapapeles => "leer tu portapapeles",
                P::Otro => "acceder a una función del dispositivo",
            };
            format!("{origen} quiere {accion}")
        }
        Idioma::En => {
            let accion = match permiso {
                P::Ubicacion => "know your location",
                P::Camara => "use your camera",
                P::Microfono => "use your microphone",
                P::Notificaciones => "send you notifications",
                P::Portapapeles => "read your clipboard",
                P::Otro => "access a device feature",
            };
            format!("{origen} wants to {accion}")
        }
    }
}

/// Avance de una descarga con total conocido; los tamaños llegan ya formateados.
pub fn avance(idioma: Idioma, recibidos: &str, total: &str, por_ciento: u64) -> String {
    let por_ciento = porcentaje(idioma, por_ciento);
    match idioma {
        Idioma::Es => format!("{recibidos} de {total} · {por_ciento}"),
        Idioma::En => format!("{recibidos} of {total} · {por_ciento}"),
    }
}

pub fn en_pausa(idioma: Idioma, avance: &str) -> String {
    match idioma {
        Idioma::Es => format!("En pausa · {avance}"),
        Idioma::En => format!("Paused · {avance}"),
    }
}

pub fn completada(idioma: Idioma, tamano: &str) -> String {
    match idioma {
        Idioma::Es => format!("Completada · {tamano}"),
        Idioma::En => format!("Completed · {tamano}"),
    }
}

pub fn interrumpida_por(idioma: Idioma, motivo: &str) -> String {
    match idioma {
        Idioma::Es => format!("Interrumpida: {motivo}"),
        Idioma::En => format!("Interrupted: {motivo}"),
    }
}

pub fn descarga_completada(idioma: Idioma, nombre: &str) -> String {
    match idioma {
        Idioma::Es => format!("Descarga completada: {nombre}"),
        Idioma::En => format!("Download complete: {nombre}"),
    }
}

pub fn descarga_pendiente(idioma: Idioma, nombre: &str) -> String {
    match idioma {
        Idioma::Es => format!("Descarga pendiente de tu confirmación: {nombre}"),
        Idioma::En => format!("Download waiting for your confirmation: {nombre}"),
    }
}

pub fn pestanas_suspendidas(idioma: Idioma, n: u64) -> String {
    let palabras = match idioma {
        Idioma::Es => plural(n, "pestaña suspendida", "pestañas suspendidas"),
        Idioma::En => plural(n, "sleeping tab", "sleeping tabs"),
    };
    format!("{n} {palabras}")
}

/// Fila que mueve un marcador a una carpeta.
pub fn mover_a(idioma: Idioma, carpeta: &str) -> String {
    match idioma {
        Idioma::Es => format!("Mover a {carpeta}"),
        Idioma::En => format!("Move to {carpeta}"),
    }
}

/// Rótulo de un día del historial; el año solo si no es el actual.
pub fn fecha_dia(idioma: Idioma, dia: u32, mes: u32, anio: Option<i32>) -> String {
    const ES: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let i = (mes.clamp(1, 12) - 1) as usize;
    match (idioma, anio) {
        (Idioma::Es, None) => format!("{dia} de {}", ES[i]),
        (Idioma::Es, Some(anio)) => format!("{dia} de {} de {anio}", ES[i]),
        (Idioma::En, None) => format!("{} {dia}", EN[i]),
        (Idioma::En, Some(anio)) => format!("{} {dia}, {anio}", EN[i]),
    }
}

/// Línea de resumen del pie de la columna.
pub fn resumen_pestanas(idioma: Idioma, abiertas: u64, suspendidas: u64) -> String {
    let (una, otra) = match idioma {
        Idioma::Es => (
            plural(abiertas, "pestaña", "pestañas"),
            plural(suspendidas, "suspendida", "suspendidas"),
        ),
        Idioma::En => (plural(abiertas, "tab", "tabs"), "sleeping"),
    };
    if suspendidas == 0 {
        format!("{abiertas} {una}")
    } else {
        format!("{abiertas} {una} · {suspendidas} {otra}")
    }
}

/// Varias descargas en curso a la vez.
pub fn n_descargas(idioma: Idioma, n: u64) -> String {
    let palabra = match idioma {
        Idioma::Es => plural(n, "descarga", "descargas"),
        Idioma::En => plural(n, "download", "downloads"),
    };
    format!("{n} {palabra}")
}

pub fn pestanas_inactivas(idioma: Idioma, n: u64) -> String {
    let palabras = match idioma {
        Idioma::Es => plural(n, "pestaña inactiva", "pestañas inactivas"),
        Idioma::En => plural(n, "inactive tab", "inactive tabs"),
    };
    format!("{n} {palabras}")
}

/// Memoria que usa el navegador; la cifra llega ya formateada.
pub fn memoria_ascua(idioma: Idioma, memoria: &str) -> String {
    match idioma {
        Idioma::Es => format!("Ascua usa {memoria}"),
        Idioma::En => format!("Ascua uses {memoria}"),
    }
}

/// Memoria en uso de todo el equipo, no solo del navegador.
pub fn memoria_equipo(idioma: Idioma, carga: u32) -> String {
    let carga = porcentaje(idioma, carga.into());
    match idioma {
        Idioma::Es => format!("Memoria del equipo al {carga}"),
        Idioma::En => format!("Computer memory at {carga}"),
    }
}

/// Unidad que acompaña al número de segundos de un control.
pub fn sufijo_segundos(idioma: Idioma, n: u64) -> &'static str {
    match idioma {
        Idioma::Es => plural(n, " segundo", " segundos"),
        Idioma::En => plural(n, " second", " seconds"),
    }
}

/// Ayuda del logo de la barra, en tres líneas. `usada` es la memoria de Ascua
/// ya formateada y `equipo`, la carga del equipo cuando hay que avisar de ella.
pub fn resumen_logo(
    idioma: Idioma,
    usada: Option<&str>,
    equipo: Option<u32>,
    suspender_tras: u64,
    adaptativo: bool,
    calidad: Option<u64>,
    inactivas: u64,
) -> String {
    let inactivas = pestanas_inactivas(idioma, inactivas);
    let memoria: String = [
        usada.map(|m| memoria_ascua(idioma, m)),
        equipo.map(|c| memoria_equipo(idioma, c)),
    ]
    .into_iter()
    .flatten()
    .map(|fragmento| fragmento + "  ·  ")
    .collect();
    let calidad = calidad.map(|c| porcentaje(idioma, c));
    match idioma {
        Idioma::Es => {
            let adaptativo = if adaptativo { " (adaptativo)" } else { "" };
            let calidad = calidad.map_or_else(String::new, |c| format!("  ·  Calidad {c}"));
            format!(
                "Ascua — nueva pestaña\n{memoria}suspender tras \
                 {suspender_tras} s{adaptativo}{calidad}\n{inactivas}"
            )
        }
        Idioma::En => {
            let adaptativo = if adaptativo { " (adaptive)" } else { "" };
            let calidad = calidad.map_or_else(String::new, |c| format!("  ·  Quality {c}"));
            format!(
                "Ascua — new tab\n{memoria}sleep after \
                 {suspender_tras} s{adaptativo}{calidad}\n{inactivas}"
            )
        }
    }
}

/// Ayuda del escudo con el bloqueo activo.
pub fn bloqueadas(idioma: Idioma, n: u64, host: &str) -> String {
    match idioma {
        Idioma::Es => {
            let palabras = plural(n, "solicitud bloqueada", "solicitudes bloqueadas");
            format!("{n} {palabras} en esta pestaña — clic para desactivar en {host}")
        }
        Idioma::En => {
            let palabras = plural(n, "request blocked", "requests blocked");
            format!("{n} {palabras} on this tab — click to turn off for {host}")
        }
    }
}

/// Ayuda del escudo con el bloqueo desactivado en el sitio.
pub fn bloqueo_desactivado(idioma: Idioma, host: &str) -> String {
    match idioma {
        Idioma::Es => format!("Bloqueo de anuncios desactivado en {host} — clic para activarlo"),
        Idioma::En => format!("Ad blocking is off for {host} — click to turn it on"),
    }
}

pub fn carpeta_no_existe(idioma: Idioma, carpeta: &str) -> String {
    match idioma {
        Idioma::Es => {
            format!("La carpeta no existe o no es un directorio. Mientras tanto se usa {carpeta}")
        }
        Idioma::En => format!(
            "The folder doesn't exist or isn't a directory. {carpeta} is used in the meantime"
        ),
    }
}

pub fn fijado_por_entorno(idioma: Idioma, variable: &str) -> String {
    match idioma {
        Idioma::Es => format!("Fijado por la variable de entorno {variable}"),
        Idioma::En => format!("Set by the {variable} environment variable"),
    }
}

pub fn acerca_de(idioma: Idioma, version: &str, datos: &str) -> String {
    match idioma {
        Idioma::Es => format!("Ascua {version} · Datos en {datos}"),
        Idioma::En => format!("Ascua {version} · Data in {datos}"),
    }
}

pub fn version_actual(idioma: Idioma, version: &str) -> String {
    match idioma {
        Idioma::Es => format!("Versión actual: {version}"),
        Idioma::En => format!("Current version: {version}"),
    }
}

pub fn actualizacion_lista(idioma: Idioma, version: &str) -> String {
    match idioma {
        Idioma::Es => format!("Versión {version} lista: se instalará al reiniciar"),
        Idioma::En => format!("Version {version} ready: it will be installed on restart"),
    }
}

/// Con las actualizaciones automáticas apagadas y una versión ya descargada.
pub fn actualizacion_lista_apagadas(idioma: Idioma, version: &str) -> String {
    match idioma {
        Idioma::Es => format!(
            "Actualizaciones automáticas desactivadas. La versión {version} ya está \
             descargada: solo se instalará si pulsas reiniciar para actualizar"
        ),
        Idioma::En => format!(
            "Automatic updates are off. Version {version} is already downloaded: it will \
             only be installed if you choose to restart and update"
        ),
    }
}

/// Entrada del menú y comando de la paleta.
pub fn reiniciar_para_actualizar(idioma: Idioma, version: &str) -> String {
    match idioma {
        Idioma::Es => format!("Reiniciar para actualizar a {version}"),
        Idioma::En => format!("Restart to update to {version}"),
    }
}

pub fn fallo_actualizacion(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::Es => format!("No se pudo buscar actualizaciones: {error}"),
        Idioma::En => format!("Couldn't check for updates: {error}"),
    }
}

pub fn fallo_sqlite(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::Es => format!("SQLite falló (sesión no persistirá): {error}"),
        Idioma::En => format!("SQLite failed (your session won't be saved): {error}"),
    }
}

pub fn fallo_webview(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::Es => format!("WebView2 init falló: {error}"),
        Idioma::En => format!("WebView2 failed to start: {error}"),
    }
}

/// Mensaje de la ventana que aparece si no se pueden mover los datos antiguos.
pub fn migracion_fallida(idioma: Idioma, error: &str) -> String {
    match idioma {
        Idioma::Es => format!(
            "No se pudieron mover tus datos de la versión anterior (Kaze). Cierra Kaze si \
             sigue abierto y vuelve a abrir Ascua. Tus datos no se han modificado.\n\n{error}"
        ),
        Idioma::En => format!(
            "Couldn't move your data from the previous version (Kaze). Close Kaze if it's \
             still running and open Ascua again. Your data hasn't been changed.\n\n{error}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMBOS: [Idioma; 2] = [Idioma::Es, Idioma::En];

    #[test]
    fn ningun_texto_vacio() {
        for idioma in AMBOS {
            for &texto in Texto::TODOS {
                assert!(
                    !en_idioma(idioma, texto).trim().is_empty(),
                    "{idioma:?} {texto:?}"
                );
            }
        }
    }

    #[test]
    fn idioma_desde_la_configuracion_regional() {
        for (nombre, idioma) in [
            ("es-ES", Idioma::Es),
            ("es-MX", Idioma::Es),
            ("ES", Idioma::Es),
            ("es_419", Idioma::Es),
            ("en-US", Idioma::En),
            ("fr-FR", Idioma::En),
            ("est", Idioma::En),
            ("", Idioma::En),
        ] {
            assert_eq!(Idioma::desde_configuracion(nombre), idioma, "{nombre:?}");
        }
        assert_eq!(Idioma::desde_codigo("EN"), Some(Idioma::En));
        assert_eq!(Idioma::desde_codigo("es"), Some(Idioma::Es));
        for otro in ["", "auto", "es-ES", "fr"] {
            assert_eq!(Idioma::desde_codigo(otro), None, "{otro:?}");
        }
    }

    #[test]
    fn porcentajes_decimales_y_comillas() {
        assert_eq!(porcentaje(Idioma::Es, 40), "40 %");
        assert_eq!(porcentaje(Idioma::En, 40), "40%");
        assert_eq!(decimal(Idioma::Es, "3.2"), "3,2");
        assert_eq!(decimal(Idioma::En, "3.2"), "3.2");
        assert_eq!(buscar(Idioma::Es, "rust"), "Buscar «rust»");
        assert_eq!(buscar(Idioma::En, "rust"), "Search “rust”");
    }

    #[test]
    fn plurales_en_los_dos_idiomas() {
        let casos: [(Idioma, [&str; 3]); 2] = [
            (
                Idioma::Es,
                [
                    "0 pestañas suspendidas",
                    "1 pestaña suspendida",
                    "2 pestañas suspendidas",
                ],
            ),
            (
                Idioma::En,
                ["0 sleeping tabs", "1 sleeping tab", "2 sleeping tabs"],
            ),
        ];
        for (idioma, esperadas) in casos {
            for (n, esperada) in esperadas.into_iter().enumerate() {
                assert_eq!(pestanas_suspendidas(idioma, n as u64), esperada);
            }
        }
        for (n, es, en) in [
            (0, "0 pestañas inactivas", "0 inactive tabs"),
            (1, "1 pestaña inactiva", "1 inactive tab"),
            (2, "2 pestañas inactivas", "2 inactive tabs"),
        ] {
            assert_eq!(pestanas_inactivas(Idioma::Es, n), es);
            assert_eq!(pestanas_inactivas(Idioma::En, n), en);
        }
        for (n, es, en) in [
            (0, " segundos", " seconds"),
            (1, " segundo", " second"),
            (2, " segundos", " seconds"),
        ] {
            assert_eq!(sufijo_segundos(Idioma::Es, n), es);
            assert_eq!(sufijo_segundos(Idioma::En, n), en);
        }
        for (n, es, en) in [
            (0, "0 solicitudes bloqueadas", "0 requests blocked"),
            (1, "1 solicitud bloqueada", "1 request blocked"),
            (2, "2 solicitudes bloqueadas", "2 requests blocked"),
        ] {
            assert!(bloqueadas(Idioma::Es, n, "a.es").starts_with(es));
            assert!(bloqueadas(Idioma::En, n, "a.es").starts_with(en));
        }
    }

    #[test]
    fn textos_con_parametros() {
        assert_eq!(nombre_grupo(Idioma::Es, 1), "Grupo 1");
        assert_eq!(nombre_grupo(Idioma::En, 2), "Group 2");
        assert_eq!(titulo_grupo(Idioma::En, "A"), "Group “A”");
        assert_eq!(ir_a(Idioma::En, "http://a.es"), "Go to http://a.es");
        assert_eq!(
            pregunta_permiso(Idioma::Es, "a.es", Permiso::Camara),
            "a.es quiere usar tu cámara"
        );
        assert_eq!(
            pregunta_permiso(Idioma::En, "a.es", Permiso::Camara),
            "a.es wants to use your camera"
        );
        assert_eq!(
            resumen_logo(Idioma::Es, Some("550 MB"), Some(92), 300, true, Some(85), 1),
            "Ascua — nueva pestaña\nAscua usa 550 MB  ·  Memoria del equipo al 92 %  ·  \
             suspender tras 300 s (adaptativo)  ·  Calidad 85 %\n1 pestaña inactiva"
        );
        assert_eq!(
            resumen_logo(Idioma::En, None, None, 300, false, None, 0),
            "Ascua — new tab\nsleep after 300 s\n0 inactive tabs"
        );
        assert_eq!(memoria_equipo(Idioma::En, 87), "Computer memory at 87%");
        for idioma in AMBOS {
            for texto in [
                descarga_completada(idioma, "x.zip"),
                descarga_pendiente(idioma, "x.zip"),
                bloqueo_desactivado(idioma, "x.zip"),
                carpeta_no_existe(idioma, "x.zip"),
                fijado_por_entorno(idioma, "x.zip"),
                acerca_de(idioma, "1", "x.zip"),
                fallo_sqlite(idioma, "x.zip"),
                fallo_webview(idioma, "x.zip"),
                migracion_fallida(idioma, "x.zip"),
                version_actual(idioma, "x.zip"),
                actualizacion_lista(idioma, "x.zip"),
                reiniciar_para_actualizar(idioma, "x.zip"),
                fallo_actualizacion(idioma, "x.zip"),
            ] {
                assert!(texto.contains("x.zip"), "{texto}");
            }
        }
    }

    #[test]
    fn resumen_del_pie_y_descargas() {
        assert_eq!(
            resumen_pestanas(Idioma::Es, 30, 9),
            "30 pestañas · 9 suspendidas"
        );
        assert_eq!(
            resumen_pestanas(Idioma::Es, 1, 1),
            "1 pestaña · 1 suspendida"
        );
        assert_eq!(resumen_pestanas(Idioma::En, 1, 0), "1 tab");
        assert_eq!(resumen_pestanas(Idioma::Es, 8, 0), "8 pestañas");
        assert_eq!(resumen_pestanas(Idioma::En, 2, 1), "2 tabs · 1 sleeping");
        assert_eq!(n_descargas(Idioma::En, 3), "3 downloads");
        assert_eq!(porcentaje(Idioma::Es, 43), "43 %");
        assert_eq!(porcentaje(Idioma::En, 43), "43%");
    }
}
