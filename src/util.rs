//! Funciones libres sin estado de interfaz.

use std::net::Ipv6Addr;
use std::time::Duration;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

use crate::adblock;
use crate::motor;

/// `<ancho>x<alto>` de `ASCUA_DEBUG_SIZE`.
pub(crate) fn tamano_de_depuracion(texto: &str) -> Option<[f32; 2]> {
    let (ancho, alto) = texto.split_once('x')?;
    let medida = |v: &str| v.trim().parse::<u16>().ok().filter(|v| *v > 0);
    Some([f32::from(medida(ancho)?), f32::from(medida(alto)?)])
}

/// Lo que se muestra en la barra para una URL de tab (vacío en la nueva pestaña).
pub(crate) fn display_url(url: &str) -> String {
    if url == motor::NEWTAB_URL || url == motor::PRIVATE_NEWTAB_URL {
        String::new()
    } else {
        url.to_owned()
    }
}

/// Fecha y hora locales de un instante.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct Fecha {
    pub(crate) anio: i32,
    pub(crate) mes: u32,
    pub(crate) dia: u32,
    pub(crate) hora: u32,
    pub(crate) minuto: u32,
}

/// Segundos desde 1970 en la hora local de Windows (con su horario de verano de
/// entonces). Si Windows no sabe convertirlo, la fecha a cero.
pub(crate) fn fecha_local(epoch: i64) -> Fecha {
    // FILETIME: intervalos de 100 ns desde 1601.
    let tics = epoch.saturating_add(11_644_473_600).max(0) as u64 * 10_000_000;
    let fichero = FILETIME {
        dwLowDateTime: tics as u32,
        dwHighDateTime: (tics >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: todos los punteros son a estructuras locales.
    let hecho = unsafe {
        FileTimeToSystemTime(&fichero, &mut utc)
            .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &utc, &mut local))
    };
    if hecho.is_err() {
        return Fecha::default();
    }
    Fecha {
        anio: local.wYear.into(),
        mes: local.wMonth.into(),
        dia: local.wDay.into(),
        hora: local.wHour.into(),
        minuto: local.wMinute.into(),
    }
}

/// Días de calendario de `antes` a `despues`.
pub(crate) fn dias_entre(antes: &Fecha, despues: &Fecha) -> i64 {
    // Número de día juliano: los meses se cuentan desde marzo.
    let numero = |f: &Fecha| {
        let (anio, mes) = if f.mes > 2 {
            (i64::from(f.anio), i64::from(f.mes) - 3)
        } else {
            (i64::from(f.anio) - 1, i64::from(f.mes) + 9)
        };
        365 * anio + anio / 4 - anio / 100 + anio / 400 + (153 * mes + 2) / 5 + i64::from(f.dia)
    };
    numero(despues) - numero(antes)
}

/// Si la barra debe mostrar la URL de la página. Con el foco puesto solo se
/// pisa cuando la página cambia y el usuario no ha tocado el texto.
pub(crate) fn refrescar_barra(foco: bool, texto: &str, anterior: &str, cambio: bool) -> bool {
    !foco || (cambio && texto == display_url(anterior))
}

/// Decide si el texto de la barra es una URL o una búsqueda y devuelve la URL
/// final. None si no hay nada que navegar.
///
/// Con `://` se respeta tal cual; con espacios, o `@` en la autoridad, es una
/// búsqueda; localhost, las IP literales y `host:puerto` sin punto van por http;
/// lo que parece un dominio, por https; el resto se busca.
///
/// `search_template` es la URL del buscador, con `%s` donde va la consulta.
pub(crate) fn url_from_input(input: &str, search_template: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    if text.contains("://") {
        return Some(text.to_owned());
    }
    if text.contains(char::is_whitespace) {
        return Some(search_url(search_template, text));
    }
    // La autoridad (host y puerto) acaba donde empieza la ruta, consulta o fragmento.
    let authority = &text[..text.find(['/', '?', '#']).unwrap_or(text.len())];
    // Con `@` son correos o `mailto:`; en la ruta (`/@canal`) no cuenta.
    if authority.contains('@') {
        return Some(search_url(search_template, text));
    }
    let (host, port) = split_port(authority);
    Some(
        if is_localhost(text)
            || is_ipv4(host)
            || is_bracketed_ipv6(host)
            || (port.is_some() && is_dotless_host(host))
        {
            format!("http://{text}")
        } else if looks_like_domain(host) {
            format!("https://{text}")
        } else {
            search_url(search_template, text)
        },
    )
}

/// Si `url_from_input` mandaría `input` al buscador en vez de tomarlo como
/// dirección.
pub(crate) fn es_busqueda(input: &str, search_template: &str) -> bool {
    url_from_input(input, search_template) == Some(search_url(search_template, input.trim()))
}

/// Separa el `:puerto` final (1-5 dígitos) del host, si lo hay.
fn split_port(authority: &str) -> (&str, Option<&str>) {
    match authority.rsplit_once(':') {
        Some((host, port))
            if (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (host, Some(port))
        }
        _ => (authority, None),
    }
}

/// `localhost`, solo o seguido de puerto, ruta, consulta o fragmento.
fn is_localhost(text: &str) -> bool {
    const NAME: &str = "localhost";
    text.get(..NAME.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(NAME))
        && matches!(
            text.as_bytes().get(NAME.len()),
            None | Some(b':' | b'/' | b'?' | b'#')
        )
}

/// Cuatro números 0-255 separados por puntos.
fn is_ipv4(host: &str) -> bool {
    host.split('.').count() == 4
        && host
            .split('.')
            .all(|n| n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u8>().is_ok())
}

/// IPv6 literal entre corchetes.
fn is_bracketed_ipv6(host: &str) -> bool {
    host.strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .is_some_and(|h| h.parse::<Ipv6Addr>().is_ok())
}

/// Nombre de máquina sin punto (intranet), como `miservidor`. Empieza por letra
/// para que `16:9` o `12:30` se busquen.
fn is_dotless_host(host: &str) -> bool {
    host.starts_with(char::is_alphabetic)
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// Tiene un punto interior y su última etiqueta parece un TLD: 2 o más letras
/// ASCII, o un TLD internacionalizado en punycode (`xn--`). Se tolera un punto
/// final (dominio absoluto).
fn looks_like_domain(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    if host.starts_with('.') {
        return false;
    }
    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };
    let punycode = tld.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("xn--"));
    punycode || (tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic()))
}

fn search_url(template: &str, query: &str) -> String {
    template.replacen("%s", &encode_query(query), 1)
}

/// Codifica un valor de query string: letras, dígitos y `-_.~` se quedan, el
/// espacio pasa a `+` y el resto va como `%XX` sobre sus bytes UTF-8.
fn encode_query(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for b in query.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b));
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Carga de memoria del sistema en % (0-100), vía GlobalMemoryStatusEx.
pub(crate) fn memory_load() -> u32 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        if GlobalMemoryStatusEx(&mut s).is_ok() {
            s.dwMemoryLoad
        } else {
            0
        }
    }
}

/// Umbral de suspensión adaptativo: relajado cuando sobra RAM, agresivo bajo
/// presión (como el bitrate de streaming se adapta al ancho de banda). `base`
/// es el umbral relajado (config del usuario); `load` es el % de RAM en uso.
/// Factor de calidad de render según la presión de RAM (1.0 = nítido). Bajo
/// presión, menos escala = menos memoria de GPU, algo más borroso.
pub(crate) fn quality_factor(load: u32) -> f64 {
    match load {
        0..=69 => 1.0,
        70..=84 => 0.85,
        85..=91 => 0.75,
        _ => 0.65,
    }
}

pub(crate) fn adaptive_threshold(base: Duration, load: u32) -> Duration {
    let base = base.as_secs().max(2);
    let secs = match load {
        0..=59 => base,                // RAM de sobra: no molestar
        60..=74 => (base / 3).max(60), // empieza a apretar
        75..=84 => 45,                 // presión media
        85..=91 => 15,                 // presión alta
        _ => 5,                        // crítico: suspender casi ya
    };
    Duration::from_secs(secs)
}

/// Host corto de una URL para mostrar (sin esquema ni www).
pub(crate) fn short_host(url: &str) -> String {
    adblock::host_of(url)
        .map(|h| h.to_owned())
        .unwrap_or_else(|| url.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{
        BING_TEMPLATE, BRAVE_TEMPLATE, DUCKDUCKGO_TEMPLATE, GOOGLE_TEMPLATE, STARTPAGE_TEMPLATE,
    };

    /// `url_from_input` con el buscador por defecto.
    fn buscar(entrada: &str) -> Option<String> {
        url_from_input(entrada, DUCKDUCKGO_TEMPLATE)
    }

    #[test]
    fn url_from_input_usa_la_plantilla_de_cada_buscador() {
        for (plantilla, esperada) in [
            (DUCKDUCKGO_TEMPLATE, "https://duckduckgo.com/?q=a+b%26c"),
            (GOOGLE_TEMPLATE, "https://www.google.com/search?q=a+b%26c"),
            (BING_TEMPLATE, "https://www.bing.com/search?q=a+b%26c"),
            (BRAVE_TEMPLATE, "https://search.brave.com/search?q=a+b%26c"),
            (
                STARTPAGE_TEMPLATE,
                "https://www.startpage.com/sp/search?query=a+b%26c",
            ),
            (
                "http://mi.buscador/%s/resultados?l=es",
                "http://mi.buscador/a+b%26c/resultados?l=es",
            ),
        ] {
            assert_eq!(
                url_from_input("a b&c", plantilla).as_deref(),
                Some(esperada)
            );
            // Una dirección no pasa por el buscador.
            assert_eq!(
                url_from_input("example.com", plantilla).as_deref(),
                Some("https://example.com")
            );
        }
        // La consulta no puede introducir otro marcador.
        assert_eq!(
            url_from_input("100%s", "https://b.es/?q=%s").as_deref(),
            Some("https://b.es/?q=100%25s")
        );
    }

    #[test]
    fn dias_de_calendario_entre_fechas() {
        let f = |anio, mes, dia| Fecha {
            anio,
            mes,
            dia,
            ..Default::default()
        };
        assert_eq!(dias_entre(&f(2026, 12, 31), &f(2026, 12, 31)), 0);
        assert_eq!(dias_entre(&f(2026, 12, 31), &f(2027, 1, 1)), 1);
        assert_eq!(dias_entre(&f(2026, 2, 28), &f(2026, 3, 1)), 1);
        assert_eq!(dias_entre(&f(2028, 2, 28), &f(2028, 3, 1)), 2);
        assert_eq!(dias_entre(&f(2025, 12, 31), &f(2026, 12, 31)), 365);
    }

    #[test]
    fn la_hora_local_sale_de_la_de_windows() {
        // A mediodía UTC, la fecha local es la misma o la de al lado.
        let fecha = fecha_local(1_798_718_400);
        assert_eq!(fecha.anio, 2026);
        assert!(
            fecha.mes == 12 && (30..=31).contains(&fecha.dia),
            "{fecha:?}"
        );
    }

    #[test]
    fn url_from_input_con_esquema_se_respeta() {
        assert_eq!(
            buscar("http://example.com/a?b=1").as_deref(),
            Some("http://example.com/a?b=1")
        );
        assert_eq!(buscar("ascua://newtab").as_deref(), Some("ascua://newtab"));
        // Solo se recortan los extremos; los espacios internos se quedan.
        assert_eq!(
            buscar("  https://a.b/c d  ").as_deref(),
            Some("https://a.b/c d")
        );
    }

    /// Comprueba que cada entrada se abre anteponiéndole `esquema`.
    fn va_a(esquema: &str, entradas: &[&str]) {
        for entrada in entradas {
            assert_eq!(
                buscar(entrada),
                Some(format!("{esquema}{entrada}")),
                "{entrada}"
            );
        }
    }

    /// Comprueba que ninguna entrada se toma por dirección.
    fn se_busca(entradas: &[&str]) {
        for entrada in entradas {
            assert_eq!(
                buscar(entrada),
                Some(search_url(DUCKDUCKGO_TEMPLATE, entrada)),
                "{entrada}"
            );
        }
    }

    #[test]
    fn url_from_input_dominio_sin_esquema() {
        assert_eq!(
            buscar(" example.com ").as_deref(),
            Some("https://example.com")
        );
        va_a(
            "https://",
            &[
                "example.com",
                "EXAMPLE.COM",
                "docs.rs/serde",
                "a.b.co.uk:8443/x",
                "example.com?q=1.5",
                "example.com#seccion",
                "mañana.es",
                "ejemplo.xn--p1ai",
                "localhost.example.com",
                "example.com.",
                "example.com./ruta",
                // `txt` son letras: sin lista de TLD no se distingue de un dominio.
                "archivo.txt",
            ],
        );
    }

    #[test]
    fn url_from_input_sin_pinta_de_dominio_se_busca() {
        se_busca(&[
            "1.5",
            "3.14",
            "v1.2",
            "hola.",
            ".com",
            "a.b",
            "archivo.mp3",
            "example.com..",
            "1.2.3.4.",
            "example.com:abc",
            "ruta/example.com",
        ]);
    }

    #[test]
    fn url_from_input_localhost() {
        va_a(
            "http://",
            &[
                "localhost",
                "LOCALHOST:3000",
                "localhost:3000",
                "localhost/ruta",
                "Localhost?q=1",
                "localhost#x",
            ],
        );
        se_busca(&["localhosts", "localhost-dev", "milocalhost"]);
    }

    #[test]
    fn url_from_input_ip_literal() {
        va_a(
            "http://",
            &[
                "192.168.1.10",
                "192.168.1.10:8080/x",
                "0.0.0.0/ruta",
                "255.255.255.255?a",
                "[::1]",
                "[::1]:3000",
                "[2001:db8::1]:8080/x",
            ],
        );
        se_busca(&[
            "256.1.1.1",
            "256.1.1.1:80",
            "1.2.3",
            "1.2.3.4.5",
            "1.2.3.+4",
            "::1",
            "[hola]",
            "[::1]x",
        ]);
    }

    #[test]
    fn url_from_input_host_con_puerto() {
        va_a(
            "http://",
            &["miservidor:8080", "mi-nas_2:80/panel", "intranet:65535?a=1"],
        );
        se_busca(&[
            "miservidor:",
            "miservidor:http",
            "miservidor:123456",
            ":8080",
            "about:blank",
            "a:1:2",
            "16:9",
            "12:30",
            "3com:80",
            "_nas:80",
        ]);
    }

    #[test]
    fn url_from_input_con_arroba_se_busca() {
        se_busca(&[
            "usuario@example.com",
            "mailto:x@y.com",
            "usuario:clave@example.com/x",
        ]);
        va_a(
            "https://",
            &[
                "youtube.com/@canal",
                "medium.com/@autor",
                "unpkg.com/paquete@1.0",
            ],
        );
        va_a("", &["https://usuario@example.com/x"]);
    }

    #[test]
    fn url_from_input_busqueda() {
        assert_eq!(
            buscar("hola mundo").as_deref(),
            Some("https://duckduckgo.com/?q=hola+mundo")
        );
        assert_eq!(
            buscar("  hola ").as_deref(),
            Some("https://duckduckgo.com/?q=hola")
        );
        // Con pinta de dirección pero con espacios: búsqueda.
        assert_eq!(
            buscar("example.com precios").as_deref(),
            Some("https://duckduckgo.com/?q=example.com+precios")
        );
        assert_eq!(
            buscar("example.com/ruta con espacio").as_deref(),
            Some("https://duckduckgo.com/?q=example.com%2Fruta+con+espacio")
        );
        se_busca(&["localhost 3000", "example.com\tx"]);
        assert_eq!(
            buscar("c++ & c#").as_deref(),
            Some("https://duckduckgo.com/?q=c%2B%2B+%26+c%23")
        );
        assert_eq!(
            buscar("¿qué?").as_deref(),
            Some("https://duckduckgo.com/?q=%C2%BFqu%C3%A9%3F")
        );
    }

    #[test]
    fn encode_query_respeta_los_no_reservados() {
        assert_eq!(encode_query("aZ09-_.~"), "aZ09-_.~");
        assert_eq!(encode_query(""), "");
    }

    #[test]
    fn encode_query_codifica_el_resto() {
        assert_eq!(encode_query("a b"), "a+b");
        assert_eq!(encode_query("+&=#%/?:"), "%2B%26%3D%23%25%2F%3F%3A");
        assert_eq!(encode_query("\t\n"), "%09%0A");
        assert_eq!(encode_query("ñ€"), "%C3%B1%E2%82%AC");
    }

    #[test]
    fn url_from_input_vacio() {
        assert_eq!(buscar(""), None);
        assert_eq!(buscar("  \t\n "), None);
    }

    #[test]
    fn tamano_de_depuracion_solo_con_dos_medidas() {
        assert_eq!(tamano_de_depuracion("800x600"), Some([800.0, 600.0]));
        for malo in ["", "800", "800x", "x600", "0x600", "-1x600", "800X600"] {
            assert_eq!(tamano_de_depuracion(malo), None, "{malo}");
        }
    }

    #[test]
    fn display_url_oculta_las_paginas_de_nueva_pestana() {
        assert_eq!(display_url(motor::NEWTAB_URL), "");
        assert_eq!(display_url(motor::PRIVATE_NEWTAB_URL), "");
        assert_eq!(display_url("https://example.com/"), "https://example.com/");
        assert_eq!(display_url(""), "");
    }

    #[test]
    fn la_barra_sigue_a_la_pagina_salvo_si_se_esta_editando() {
        let anterior = "https://a.es/";
        assert!(refrescar_barra(false, "lo que sea", anterior, false));
        // Con foco pero sin tocar: sigue al historial.
        assert!(refrescar_barra(true, anterior, anterior, true));
        assert!(refrescar_barra(true, "", motor::NEWTAB_URL, true));
        // Editando, o sin cambio de página: no se pisa.
        assert!(!refrescar_barra(true, "https://a.es/b", anterior, true));
        assert!(!refrescar_barra(true, anterior, anterior, false));
    }

    #[test]
    fn short_host_quita_esquema_www_puerto_y_ruta() {
        assert_eq!(short_host("https://www.example.com/a?b"), "example.com");
        assert_eq!(short_host("http://sub.host:8080/x"), "sub.host");
        assert_eq!(short_host("ascua://newtab"), "newtab");
        // Sin host reconocible se devuelve la entrada tal cual.
        assert_eq!(short_host("example.com/a"), "example.com/a");
        assert_eq!(short_host("https:///ruta"), "https:///ruta");
        assert_eq!(short_host(""), "");
    }

    #[test]
    fn quality_factor_por_tramos() {
        for (load, factor) in [
            (0, 1.0),
            (69, 1.0),
            (70, 0.85),
            (84, 0.85),
            (85, 0.75),
            (91, 0.75),
            (92, 0.65),
            (100, 0.65),
        ] {
            assert_eq!(quality_factor(load), factor, "load={load}");
        }
    }

    #[test]
    fn adaptive_threshold_por_tramos() {
        let base = Duration::from_secs(300);
        for (load, secs) in [
            (0, 300),
            (59, 300),
            (60, 100),
            (74, 100),
            (75, 45),
            (84, 45),
            (85, 15),
            (91, 15),
            (92, 5),
            (100, 5),
        ] {
            assert_eq!(
                adaptive_threshold(base, load),
                Duration::from_secs(secs),
                "load={load}"
            );
        }
    }

    #[test]
    fn adaptive_threshold_con_base_corta() {
        let secs = |base, load| adaptive_threshold(Duration::from_secs(base), load).as_secs();
        // La base nunca baja de 2 s.
        assert_eq!(secs(0, 0), 2);
        // El tramo 60-74 tiene un suelo de 60 s, aunque la base sea menor.
        assert_eq!(secs(90, 60), 60);
        assert_eq!(secs(2, 60), 60);
        // Los tramos fijos no dependen de la base.
        assert_eq!(secs(2, 75), 45);
    }
}
