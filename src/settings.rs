//! Ajustes del usuario: valores tipados, saneado al cargar y precedencia de las
//! variables de entorno. La lógica es pura; la base de datos solo se toca a
//! través de `Storage::get_setting` / `set_setting`.

use crate::asistente;
use crate::i18n::{self, Idioma, Texto};
use crate::storage::Storage;

pub const DUCKDUCKGO_TEMPLATE: &str = "https://duckduckgo.com/?q=%s";
pub const GOOGLE_TEMPLATE: &str = "https://www.google.com/search?q=%s";
pub const BING_TEMPLATE: &str = "https://www.bing.com/search?q=%s";
pub const BRAVE_TEMPLATE: &str = "https://search.brave.com/search?q=%s";
pub const STARTPAGE_TEMPLATE: &str = "https://www.startpage.com/sp/search?query=%s";

pub const DEFAULT_SUSPEND_SECS: u64 = 300;
pub const MIN_SUSPEND_SECS: u64 = 30;
pub const MAX_SUSPEND_SECS: u64 = 86_400;
pub const DEFAULT_RENDERER_LIMIT: u32 = 4;
pub const MIN_RENDERER_LIMIT: u32 = 1;
pub const MAX_RENDERER_LIMIT: u32 = 32;
/// Longitud máxima que se acepta al cargar la plantilla personalizada.
const MAX_TEMPLATE_LEN: usize = 2048;

/// Variables de entorno que pisan a los ajustes guardados (sirven para mediciones).
pub const ENV_SUSPEND_SECS: &str = "ASCUA_SUSPEND_SECS";
pub const ENV_ADAPTIVE: &str = "ASCUA_ADAPTIVE";
pub const ENV_ADAPTIVE_QUALITY: &str = "ASCUA_ADAPTIVE_QUALITY";
pub const ENV_RENDERER_LIMIT: &str = "ASCUA_RENDERER_LIMIT";
pub const ENV_LANG: &str = "ASCUA_LANG";
/// Con valor `1` apaga las actualizaciones, diga lo que diga el ajuste.
pub const ENV_NO_UPDATE: &str = "ASCUA_NO_UPDATE";
/// Con valor `1` no se descargan las listas de bloqueo, diga lo que diga el ajuste.
pub const ENV_NO_FILTER_UPDATE: &str = "ASCUA_NO_FILTER_UPDATE";

/// Ajuste de idioma de la interfaz.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AjusteIdioma {
    /// El de la interfaz de Windows.
    #[default]
    Auto,
    Es,
    En,
}

impl AjusteIdioma {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Es, Self::En];

    /// Identificador con el que se guarda.
    pub fn id(self) -> &'static str {
        match self.fijo() {
            Some(idioma) => idioma.codigo(),
            None => "auto",
        }
    }

    /// Idioma que impone, si no es automático.
    pub fn fijo(self) -> Option<Idioma> {
        match self {
            Self::Auto => None,
            Self::Es => Some(Idioma::Es),
            Self::En => Some(Idioma::En),
        }
    }

    /// Nombre que se muestra en la página de ajustes.
    pub fn label(self, idioma: Idioma) -> &'static str {
        let texto = match self {
            Self::Auto => Texto::IdiomaAutomatico,
            Self::Es => Texto::Espanol,
            Self::En => Texto::Ingles,
        };
        i18n::en_idioma(idioma, texto)
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SearchEngine {
    DuckDuckGo,
    Google,
    Bing,
    Brave,
    Startpage,
    Custom,
}

impl SearchEngine {
    pub const ALL: [Self; 6] = [
        Self::DuckDuckGo,
        Self::Google,
        Self::Bing,
        Self::Brave,
        Self::Startpage,
        Self::Custom,
    ];

    /// Identificador con el que se guarda.
    pub fn id(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "duckduckgo",
            Self::Google => "google",
            Self::Bing => "bing",
            Self::Brave => "brave",
            Self::Startpage => "startpage",
            Self::Custom => "custom",
        }
    }

    /// Nombre que se muestra en la página de ajustes.
    pub fn label(self, idioma: Idioma) -> &'static str {
        match self {
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::Brave => "Brave",
            Self::Startpage => "Startpage",
            Self::Custom => i18n::en_idioma(idioma, Texto::Personalizado),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.id() == id)
    }
}

/// Una plantilla personalizada vale si es http(s) y tiene exactamente un `%s`.
pub fn is_valid_template(template: &str) -> bool {
    (template.starts_with("https://") || template.starts_with("http://"))
        && template.matches("%s").count() == 1
}

/// Precedencia: variable de entorno, si no el ajuste guardado, si no el defecto.
pub fn precedence<T>(env: Option<T>, stored: Option<T>, default: T) -> T {
    env.or(stored).unwrap_or(default)
}

/// Ajustes que se guardan, uno por fila.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    SearchEngine,
    SearchCustomUrl,
    SuspendSecs,
    AdaptiveSuspend,
    AdaptiveQuality,
    RendererLimit,
    YoutubeAdblock,
    DownloadDir,
    Language,
    AutoUpdate,
    UpdateFilterLists,
    ColumnCollapsed,
    Assistant,
}

impl Key {
    pub const ALL: [Self; 13] = [
        Self::SearchEngine,
        Self::SearchCustomUrl,
        Self::SuspendSecs,
        Self::AdaptiveSuspend,
        Self::AdaptiveQuality,
        Self::RendererLimit,
        Self::YoutubeAdblock,
        Self::DownloadDir,
        Self::Language,
        Self::AutoUpdate,
        Self::UpdateFilterLists,
        Self::ColumnCollapsed,
        Self::Assistant,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::SearchEngine => "search_engine",
            Self::SearchCustomUrl => "search_custom_url",
            Self::SuspendSecs => "suspend_secs",
            Self::AdaptiveSuspend => "adaptive_suspend",
            Self::AdaptiveQuality => "adaptive_quality",
            Self::RendererLimit => "renderer_limit",
            Self::YoutubeAdblock => "youtube_adblock",
            Self::DownloadDir => "download_dir",
            Self::Language => "language",
            Self::AutoUpdate => "auto_update",
            Self::UpdateFilterLists => "update_filter_lists",
            Self::ColumnCollapsed => "column_collapsed",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    pub search_engine: SearchEngine,
    /// Se conserva aunque no sea válida, para que el usuario pueda corregirla.
    pub search_custom_url: String,
    pub suspend_secs: u64,
    pub adaptive_suspend: bool,
    pub adaptive_quality: bool,
    pub renderer_limit: u32,
    pub youtube_adblock: bool,
    /// Carpeta de las descargas; vacía = la de Descargas del usuario. Se
    /// conserva aunque no sea válida, para que el usuario pueda corregirla.
    pub download_dir: String,
    pub language: AjusteIdioma,
    /// Buscar, descargar e instalar versiones nuevas (ver update.rs).
    pub auto_update: bool,
    /// Descargar las listas de bloqueo cuando faltan o caducan (ver adblock.rs).
    pub update_filter_lists: bool,
    /// Columna de pestañas plegada (solo iconos).
    pub column_collapsed: bool,
    /// Asistente de IA al que se accede (ver asistente.rs).
    pub assistant: asistente::Ajuste,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            search_engine: SearchEngine::DuckDuckGo,
            search_custom_url: String::new(),
            suspend_secs: DEFAULT_SUSPEND_SECS,
            adaptive_suspend: true,
            adaptive_quality: false,
            renderer_limit: DEFAULT_RENDERER_LIMIT,
            youtube_adblock: true,
            download_dir: String::new(),
            language: AjusteIdioma::Auto,
            auto_update: true,
            update_filter_lists: true,
            column_collapsed: false,
            assistant: asistente::Ajuste::SinElegir,
        }
    }
}

impl Settings {
    /// Construye los ajustes a partir de los valores guardados; lo que falte,
    /// esté corrupto o fuera de rango se queda con su valor por defecto.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let get = |key: Key| lookup(key.name());
        let flag = |key: Key, default: bool| {
            precedence(None, get(key).and_then(|v| v.parse().ok()), default)
        };
        let d = Self::default();
        Self {
            search_engine: get(Key::SearchEngine)
                .and_then(|v| SearchEngine::from_id(&v))
                .unwrap_or(d.search_engine),
            search_custom_url: get(Key::SearchCustomUrl)
                .filter(|v| v.len() <= MAX_TEMPLATE_LEN && !v.chars().any(char::is_control))
                .unwrap_or(d.search_custom_url),
            suspend_secs: get(Key::SuspendSecs)
                .and_then(|v| v.parse().ok())
                .filter(|v| (MIN_SUSPEND_SECS..=MAX_SUSPEND_SECS).contains(v))
                .unwrap_or(d.suspend_secs),
            adaptive_suspend: flag(Key::AdaptiveSuspend, d.adaptive_suspend),
            adaptive_quality: flag(Key::AdaptiveQuality, d.adaptive_quality),
            renderer_limit: get(Key::RendererLimit)
                .and_then(|v| v.parse().ok())
                .filter(|v| (MIN_RENDERER_LIMIT..=MAX_RENDERER_LIMIT).contains(v))
                .unwrap_or(d.renderer_limit),
            youtube_adblock: flag(Key::YoutubeAdblock, d.youtube_adblock),
            download_dir: get(Key::DownloadDir)
                .filter(|v| v.len() <= MAX_TEMPLATE_LEN && !v.chars().any(char::is_control))
                .unwrap_or(d.download_dir),
            language: get(Key::Language)
                .and_then(|v| AjusteIdioma::from_id(&v))
                .unwrap_or(d.language),
            auto_update: flag(Key::AutoUpdate, d.auto_update),
            update_filter_lists: flag(Key::UpdateFilterLists, d.update_filter_lists),
            column_collapsed: flag(Key::ColumnCollapsed, d.column_collapsed),
            assistant: get(Key::Assistant)
                .and_then(|v| asistente::Ajuste::desde_id(&v))
                .unwrap_or(d.assistant),
        }
    }

    pub fn load(storage: &Storage) -> Self {
        Self::from_lookup(|key| storage.get_setting(key))
    }

    /// Valor de un ajuste tal como se guarda.
    pub fn value_of(&self, key: Key) -> String {
        match key {
            Key::SearchEngine => self.search_engine.id().to_owned(),
            Key::SearchCustomUrl => self.search_custom_url.clone(),
            Key::SuspendSecs => self.suspend_secs.to_string(),
            Key::AdaptiveSuspend => self.adaptive_suspend.to_string(),
            Key::AdaptiveQuality => self.adaptive_quality.to_string(),
            Key::RendererLimit => self.renderer_limit.to_string(),
            Key::YoutubeAdblock => self.youtube_adblock.to_string(),
            Key::DownloadDir => self.download_dir.clone(),
            Key::Language => self.language.id().to_owned(),
            Key::AutoUpdate => self.auto_update.to_string(),
            Key::UpdateFilterLists => self.update_filter_lists.to_string(),
            Key::ColumnCollapsed => self.column_collapsed.to_string(),
            Key::Assistant => self.assistant.id().to_owned(),
        }
    }

    /// Guarda un solo ajuste.
    pub fn save(&self, storage: &Storage, key: Key) -> rusqlite::Result<()> {
        storage.set_setting(key.name(), &self.value_of(key))
    }

    /// Plantilla de búsqueda vigente. Una personalizada no válida cae en DuckDuckGo.
    pub fn search_template(&self) -> &str {
        match self.search_engine {
            SearchEngine::DuckDuckGo => DUCKDUCKGO_TEMPLATE,
            SearchEngine::Google => GOOGLE_TEMPLATE,
            SearchEngine::Bing => BING_TEMPLATE,
            SearchEngine::Brave => BRAVE_TEMPLATE,
            SearchEngine::Startpage => STARTPAGE_TEMPLATE,
            SearchEngine::Custom if is_valid_template(&self.search_custom_url) => {
                &self.search_custom_url
            }
            SearchEngine::Custom => DUCKDUCKGO_TEMPLATE,
        }
    }
}

/// Valores fijados por variables de entorno (`None` = manda el ajuste).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct EnvOverrides {
    /// Solo cuenta si es un número; cualquier otra cosa se ignora.
    pub suspend_secs: Option<u64>,
    /// Definida y distinta de "0" = activado.
    pub adaptive_suspend: Option<bool>,
    pub adaptive_quality: Option<bool>,
    /// Se pasa a Chromium tal cual, sin validar.
    pub renderer_limit: Option<String>,
    /// Solo `es` o `en`; cualquier otra cosa se ignora.
    pub language: Option<Idioma>,
    /// Solo `ASCUA_NO_UPDATE=1`, y solo para apagar.
    pub auto_update: Option<bool>,
    /// Solo `ASCUA_NO_FILTER_UPDATE=1`, y solo para apagar.
    pub update_filter_lists: Option<bool>,
}

impl EnvOverrides {
    pub fn read() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let flag = |name: &str| lookup(name).map(|v| v != "0");
        Self {
            suspend_secs: lookup(ENV_SUSPEND_SECS).and_then(|v| v.parse().ok()),
            adaptive_suspend: flag(ENV_ADAPTIVE),
            adaptive_quality: flag(ENV_ADAPTIVE_QUALITY),
            renderer_limit: lookup(ENV_RENDERER_LIMIT),
            language: lookup(ENV_LANG).and_then(|v| Idioma::desde_codigo(&v)),
            auto_update: lookup(ENV_NO_UPDATE).filter(|v| v == "1").map(|_| false),
            update_filter_lists: lookup(ENV_NO_FILTER_UPDATE)
                .filter(|v| v == "1")
                .map(|_| false),
        }
    }

    /// Segundos de inactividad antes de suspender (nunca menos de 2).
    pub fn suspend_secs(&self, settings: &Settings) -> u64 {
        precedence(
            self.suspend_secs,
            Some(settings.suspend_secs),
            DEFAULT_SUSPEND_SECS,
        )
        .max(2)
    }

    pub fn adaptive_suspend(&self, settings: &Settings) -> bool {
        precedence(self.adaptive_suspend, Some(settings.adaptive_suspend), true)
    }

    pub fn adaptive_quality(&self, settings: &Settings) -> bool {
        precedence(
            self.adaptive_quality,
            Some(settings.adaptive_quality),
            false,
        )
    }

    /// Idioma de la interfaz: variable de entorno, si no el ajuste, si no el de
    /// Windows (`sistema` es su nombre de configuración regional).
    pub fn idioma(&self, settings: &Settings, sistema: &str) -> Idioma {
        precedence(
            self.language,
            settings.language.fijo(),
            Idioma::desde_configuracion(sistema),
        )
    }

    pub fn auto_update(&self, settings: &Settings) -> bool {
        precedence(self.auto_update, Some(settings.auto_update), true)
    }

    pub fn update_filter_lists(&self, settings: &Settings) -> bool {
        precedence(
            self.update_filter_lists,
            Some(settings.update_filter_lists),
            true,
        )
    }

    /// `auto_update` con lo guardado en `dir`, leído sin crear nada (antes de la
    /// migración de datos). Lo que no se pueda leer cuenta como el defecto.
    pub fn auto_update_guardado(&self, dir: &str) -> bool {
        let ajustes = Storage::solo_lectura(dir)
            .map(|s| Settings::load(&s))
            .unwrap_or_default();
        self.auto_update(&ajustes)
    }

    /// El entorno apaga las actualizaciones.
    pub fn sin_actualizaciones(&self) -> bool {
        self.auto_update == Some(false)
    }

    pub fn renderer_limit(&self, settings: &Settings) -> String {
        precedence(
            self.renderer_limit.clone(),
            Some(settings.renderer_limit.to_string()),
            DEFAULT_RENDERER_LIMIT.to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn desde(pares: &[(&str, &str)]) -> Settings {
        let mapa: HashMap<&str, &str> = pares.iter().copied().collect();
        Settings::from_lookup(|k| mapa.get(k).map(|v| (*v).to_owned()))
    }

    #[test]
    fn valores_por_defecto() {
        let s = desde(&[]);
        assert_eq!(s, Settings::default());
        assert_eq!(s.search_engine, SearchEngine::DuckDuckGo);
        assert_eq!(s.search_custom_url, "");
        assert_eq!(s.suspend_secs, 300);
        assert!(s.adaptive_suspend);
        assert!(!s.adaptive_quality);
        assert_eq!(s.renderer_limit, 4);
        assert!(s.youtube_adblock);
        assert!(s.auto_update);
        assert!(s.update_filter_lists);
        assert_eq!(s.assistant, asistente::Ajuste::SinElegir);
        assert_eq!(s.search_template(), DUCKDUCKGO_TEMPLATE);
    }

    #[test]
    fn valores_corruptos_o_fuera_de_rango_vuelven_al_defecto() {
        for (key, value) in [
            ("search_engine", "altavista"),
            ("search_engine", "Google"),
            ("search_custom_url", "https://a.b/\n%s"),
            ("suspend_secs", "29"),
            ("suspend_secs", "86401"),
            ("suspend_secs", "-1"),
            ("suspend_secs", "mucho"),
            ("adaptive_suspend", "0"),
            ("adaptive_quality", "si"),
            ("renderer_limit", "0"),
            ("renderer_limit", "33"),
            ("renderer_limit", "4.5"),
            ("youtube_adblock", ""),
            ("language", "fr"),
            ("language", "EN"),
            ("auto_update", "0"),
            ("update_filter_lists", "0"),
            ("assistant", "copilot"),
        ] {
            assert_eq!(desde(&[(key, value)]), Settings::default(), "{key}={value}");
        }
        let larga = format!("https://a.b/?q=%s&x={}", "a".repeat(3000));
        assert_eq!(
            desde(&[("search_custom_url", &larga)]).search_custom_url,
            ""
        );
    }

    #[test]
    fn los_extremos_del_rango_son_validos() {
        assert_eq!(desde(&[("suspend_secs", "30")]).suspend_secs, 30);
        assert_eq!(desde(&[("suspend_secs", "86400")]).suspend_secs, 86_400);
        assert_eq!(desde(&[("renderer_limit", "1")]).renderer_limit, 1);
        assert_eq!(desde(&[("renderer_limit", "32")]).renderer_limit, 32);
    }

    #[test]
    fn validacion_de_la_plantilla_personalizada() {
        assert!(is_valid_template("https://ejemplo.es/buscar?q=%s"));
        assert!(is_valid_template("http://localhost:8080/%s"));
        assert!(!is_valid_template(""));
        assert!(!is_valid_template("https://ejemplo.es/buscar?q="));
        assert!(!is_valid_template("https://ejemplo.es/%s?q=%s"));
        assert!(!is_valid_template("ejemplo.es/buscar?q=%s"));
        assert!(!is_valid_template("ftp://ejemplo.es/%s"));
        assert!(!is_valid_template("javascript:alert('%s')"));
    }

    #[test]
    fn plantilla_personalizada_no_valida_usa_duckduckgo() {
        let mala = desde(&[("search_engine", "custom"), ("search_custom_url", "nada")]);
        assert_eq!(mala.search_custom_url, "nada");
        assert_eq!(mala.search_template(), DUCKDUCKGO_TEMPLATE);
        let buena = desde(&[
            ("search_engine", "custom"),
            ("search_custom_url", "https://a.b/?q=%s"),
        ]);
        assert_eq!(buena.search_template(), "https://a.b/?q=%s");
        // Sin `custom`, la plantilla personalizada se ignora.
        let otra = desde(&[
            ("search_engine", "bing"),
            ("search_custom_url", "https://a.b/?q=%s"),
        ]);
        assert_eq!(otra.search_template(), BING_TEMPLATE);
    }

    #[test]
    fn precedencia_entorno_ajuste_defecto() {
        assert_eq!(precedence(Some(1), Some(2), 3), 1);
        assert_eq!(precedence(None, Some(2), 3), 2);
        assert_eq!(precedence(Some(1), None, 3), 1);
        assert_eq!(precedence(None, None, 3), 3);
    }

    #[test]
    fn las_variables_de_entorno_se_interpretan_como_antes() {
        let ajustes = Settings {
            suspend_secs: 600,
            adaptive_suspend: false,
            adaptive_quality: true,
            renderer_limit: 8,
            ..Settings::default()
        };
        let sin = EnvOverrides::from_lookup(|_| None);
        assert_eq!(sin, EnvOverrides::default());
        assert_eq!(sin.suspend_secs(&ajustes), 600);
        assert!(!sin.adaptive_suspend(&ajustes));
        assert!(sin.adaptive_quality(&ajustes));
        assert_eq!(sin.renderer_limit(&ajustes), "8");

        let uno = EnvOverrides::from_lookup(|_| Some("1".to_owned()));
        assert_eq!(uno.suspend_secs(&ajustes), 2, "suelo de 2 s");
        assert!(uno.adaptive_suspend(&ajustes));
        assert!(uno.adaptive_quality(&ajustes));
        assert_eq!(uno.renderer_limit(&ajustes), "1");

        let cero = EnvOverrides::from_lookup(|_| Some("0".to_owned()));
        assert!(!cero.adaptive_suspend(&ajustes));
        assert!(!cero.adaptive_quality(&ajustes));

        // Un número ilegible no pisa la suspensión; el resto sí cuenta.
        let raro = EnvOverrides::from_lookup(|_| Some("abc".to_owned()));
        assert_eq!(raro.suspend_secs(&ajustes), 600);
        assert!(raro.adaptive_suspend(&ajustes));
        assert_eq!(raro.renderer_limit(&ajustes), "abc");
    }

    #[test]
    fn el_idioma_sigue_entorno_ajuste_y_windows() {
        let ajuste = |id: &str| desde(&[("language", id)]);
        let sin = EnvOverrides::default();
        assert_eq!(ajuste("auto").language, AjusteIdioma::Auto);
        assert_eq!(sin.idioma(&ajuste("auto"), "es-ES"), Idioma::Es);
        assert_eq!(sin.idioma(&ajuste("auto"), "fr-FR"), Idioma::En);
        assert_eq!(sin.idioma(&ajuste("auto"), ""), Idioma::En);
        assert_eq!(sin.idioma(&ajuste("en"), "es-ES"), Idioma::En);
        assert_eq!(sin.idioma(&ajuste("es"), "en-US"), Idioma::Es);
        let entorno =
            |v: &str| EnvOverrides::from_lookup(|n| (n == ENV_LANG).then(|| v.to_owned()));
        assert_eq!(entorno("es").idioma(&ajuste("en"), "en-US"), Idioma::Es);
        assert_eq!(entorno("en").idioma(&ajuste("es"), "es-ES"), Idioma::En);
        // Un valor que no se entiende no pisa el ajuste.
        assert_eq!(entorno("fr").language, None);
        assert_eq!(entorno("fr").idioma(&ajuste("es"), "en-US"), Idioma::Es);
    }

    #[test]
    fn las_actualizaciones_solo_se_apagan_con_un_uno() {
        let entorno =
            |v: &str| EnvOverrides::from_lookup(|n| (n == ENV_NO_UPDATE).then(|| v.to_owned()));
        let encendido = Settings::default();
        let apagado = desde(&[("auto_update", "false")]);
        assert!(!apagado.auto_update);
        for valor in ["", "0", "true"] {
            let env = entorno(valor);
            assert!(!env.sin_actualizaciones(), "{valor:?}");
            assert!(env.auto_update(&encendido), "{valor:?}");
            // El entorno no enciende lo que el usuario apagó.
            assert!(!env.auto_update(&apagado), "{valor:?}");
        }
        assert!(entorno("1").sin_actualizaciones());
        assert!(!entorno("1").auto_update(&encendido));
    }

    #[test]
    fn las_listas_solo_se_apagan_por_entorno_con_un_uno() {
        let entorno = |v: &str| {
            EnvOverrides::from_lookup(|n| (n == ENV_NO_FILTER_UPDATE).then(|| v.to_owned()))
        };
        let encendido = Settings::default();
        let apagado = desde(&[("update_filter_lists", "false")]);
        assert!(!apagado.update_filter_lists);
        for valor in ["", "0", "true"] {
            let env = entorno(valor);
            assert!(env.update_filter_lists(&encendido), "{valor:?}");
            assert!(!env.update_filter_lists(&apagado), "{valor:?}");
        }
        assert!(!entorno("1").update_filter_lists(&encendido));
        // No arrastra a las actualizaciones de la aplicación.
        assert!(entorno("1").auto_update(&encendido));
    }

    #[test]
    fn ida_y_vuelta_por_la_base_de_datos() {
        let storage = Storage::in_memory().unwrap();
        assert_eq!(Settings::load(&storage), Settings::default());
        let ajustes = Settings {
            search_engine: SearchEngine::Custom,
            search_custom_url: "https://a.b/?q=%s".to_owned(),
            suspend_secs: 900,
            adaptive_suspend: false,
            adaptive_quality: true,
            renderer_limit: 12,
            youtube_adblock: false,
            download_dir: "D:\\descargas".to_owned(),
            language: AjusteIdioma::En,
            auto_update: false,
            update_filter_lists: false,
            column_collapsed: true,
            assistant: asistente::Ajuste::Elegido(&asistente::ASISTENTES[1]),
        };
        for key in Key::ALL {
            ajustes.save(&storage, key).unwrap();
        }
        assert_eq!(Settings::load(&storage), ajustes);
        // Guardar de nuevo sobrescribe (upsert), y solo ese campo.
        let otro = Settings {
            suspend_secs: 60,
            ..Settings::default()
        };
        otro.save(&storage, Key::SuspendSecs).unwrap();
        let leido = Settings::load(&storage);
        assert_eq!(leido.suspend_secs, 60);
        assert_eq!(leido.renderer_limit, 12);
    }

    #[test]
    fn la_nueva_pestana_lleva_el_buscador_guardado() {
        let storage = Storage::in_memory().unwrap();
        storage.set_setting("search_engine", "google").unwrap();
        let ajustes = Settings::load(&storage);
        assert_eq!(ajustes.search_template(), GOOGLE_TEMPLATE);
        for html in [
            crate::motor::paginas::newtab_html(ajustes.search_template(), Idioma::Es, None),
            crate::motor::paginas::private_html(ajustes.search_template(), Idioma::En),
        ] {
            assert!(html.contains(GOOGLE_TEMPLATE));
            assert!(!html.contains("__SEARCH__"));
            assert!(!html.contains("duckduckgo"));
        }
    }
}
