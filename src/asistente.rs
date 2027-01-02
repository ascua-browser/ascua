//! Acceso a asistentes de IA. Ascua no integra ninguno ni envía nada por su
//! cuenta: solo abre la web del que elija el usuario, con la sesión que ya tenga
//! en ella, como una pestaña. Aquí está la tabla, la construcción de las
//! direcciones y lo que decide qué se ofrece; todo puro.

/// Un asistente web.
#[derive(PartialEq, Eq, Debug)]
pub struct Asistente {
    /// Con el que se guarda el ajuste.
    pub id: &'static str,
    pub nombre: &'static str,
    /// Página de inicio.
    pub inicio: &'static str,
    /// Dirección con la pregunta ya escrita: `%s` es la pregunta codificada. Son
    /// parámetros sin documentar: cada web decide si la envía o solo la deja
    /// escrita.
    pub pregunta: &'static str,
}

const fn fila(
    id: &'static str,
    nombre: &'static str,
    inicio: &'static str,
    pregunta: &'static str,
) -> Asistente {
    Asistente {
        id,
        nombre,
        inicio,
        pregunta,
    }
}

/// Los que se ofrecen, en orden alfabético.
#[rustfmt::skip]
pub const ASISTENTES: &[Asistente] = &[
    fila("chatgpt", "ChatGPT", "https://chatgpt.com/", "https://chatgpt.com/?q=%s"),
    fila("claude", "Claude", "https://claude.ai/new", "https://claude.ai/new?q=%s"),
    fila("grok", "Grok", "https://grok.com/", "https://grok.com/?q=%s"),
];

/// Caracteres de una pregunta que viajan en la dirección; el resto se corta.
pub const MAX_PREGUNTA: usize = 2000;

/// Lo que el usuario ha decidido sobre el asistente.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ajuste {
    /// Todavía nada: se pregunta la primera vez que se use.
    #[default]
    SinElegir,
    /// No quiere ninguno: ni botón, ni atajo, ni comandos, ni panel.
    Ninguno,
    Elegido(&'static Asistente),
}

impl Ajuste {
    /// Identificador con el que se guarda; vacío mientras no se elija.
    pub fn id(self) -> &'static str {
        match self {
            Self::SinElegir => "",
            Self::Ninguno => "none",
            Self::Elegido(a) => a.id,
        }
    }

    pub fn desde_id(id: &str) -> Option<Self> {
        match id {
            "" => Some(Self::SinElegir),
            "none" => Some(Self::Ninguno),
            _ => ASISTENTES.iter().find(|a| a.id == id).map(Self::Elegido),
        }
    }

    /// Si hay que enseñar algo del asistente.
    pub fn activo(self) -> bool {
        self != Self::Ninguno
    }

    pub fn elegido(self) -> Option<&'static Asistente> {
        match self {
            Self::Elegido(a) => Some(a),
            _ => None,
        }
    }
}

/// Codificación porcentual de UTF-8: solo quedan tal cual los caracteres no
/// reservados de RFC 3986.
fn codificar(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    for &byte in texto.as_bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            salida.push(char::from(byte));
        } else {
            salida.push_str(&format!("%{byte:02X}"));
        }
    }
    salida
}

/// `plantilla` con la pregunta (recortada a `MAX_PREGUNTA`) en lugar de `%s`.
pub fn con_pregunta(plantilla: &str, pregunta: &str) -> String {
    let corte = pregunta
        .char_indices()
        .nth(MAX_PREGUNTA)
        .map_or(pregunta.len(), |(i, _)| i);
    plantilla.replacen("%s", &codificar(&pregunta[..corte]), 1)
}

/// La pregunta sobre una página: solo su dirección, sin usuario ni contraseña,
/// y dos saltos de línea para seguir escribiendo.
pub fn pregunta_sobre(url: &str) -> String {
    let limpia = url.split_once("://").map(|(esquema, resto)| {
        let fin = resto.find(['/', '?', '#']).unwrap_or(resto.len());
        let (autoridad, detras) = resto.split_at(fin);
        let host = autoridad.rsplit_once('@').map_or(autoridad, |(_, h)| h);
        format!("{esquema}://{host}{detras}")
    });
    format!("{}\n\n", limpia.as_deref().unwrap_or(url))
}

/// Si se puede preguntar sobre la página: solo web, nunca en privado.
pub fn admite_pagina(url: &str, privada: bool) -> bool {
    !privada && (url.starts_with("https://") || url.starts_with("http://"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_tabla_va_en_orden_alfabetico_y_con_plantillas_validas() {
        let nombres: Vec<String> = ASISTENTES.iter().map(|a| a.nombre.to_lowercase()).collect();
        assert!(nombres.is_sorted(), "{nombres:?}");
        assert_eq!(nombres.len(), 3);
        for a in ASISTENTES {
            assert!(a.inicio.starts_with("https://"), "{}", a.id);
            assert!(a.pregunta.starts_with("https://"), "{}", a.id);
            assert_eq!(a.pregunta.matches("%s").count(), 1, "{}", a.id);
        }
    }

    #[test]
    fn la_pregunta_se_codifica_en_los_tres() {
        let pregunta = "¿Qué tal? a&b=c #1 100% +";
        let codificada = "%C2%BFQu%C3%A9%20tal%3F%20a%26b%3Dc%20%231%20100%25%20%2B";
        let direcciones: Vec<String> = ASISTENTES
            .iter()
            .map(|a| con_pregunta(a.pregunta, pregunta))
            .collect();
        assert_eq!(
            direcciones,
            [
                format!("https://chatgpt.com/?q={codificada}"),
                format!("https://claude.ai/new?q={codificada}"),
                format!("https://grok.com/?q={codificada}"),
            ]
        );
        assert_eq!(con_pregunta("x?q=%s", "a\nb"), "x?q=a%0Ab");
    }

    #[test]
    fn una_pregunta_larga_se_corta_sin_partir_caracteres() {
        let larga = "ñ".repeat(MAX_PREGUNTA + 50);
        let url = con_pregunta("?q=%s", &larga);
        assert_eq!(url.len(), 3 + MAX_PREGUNTA * "%C3%B1".len());
    }

    #[test]
    fn la_pregunta_sobre_una_pagina_solo_lleva_su_direccion() {
        assert_eq!(
            pregunta_sobre("https://a.es/x?y=1#z"),
            "https://a.es/x?y=1#z\n\n"
        );
        assert_eq!(
            pregunta_sobre("https://yo:clave@a.es/x@y"),
            "https://a.es/x@y\n\n"
        );
    }

    #[test]
    fn solo_se_pregunta_por_paginas_web_no_privadas() {
        assert!(admite_pagina("https://a.es/", false));
        assert!(admite_pagina("http://localhost:3000", false));
        assert!(!admite_pagina("https://a.es/", true));
        for url in ["ascua://newtab", "file:///C:/x.html", "about:blank", ""] {
            assert!(!admite_pagina(url, false), "{url}");
        }
    }

    #[test]
    fn el_ajuste_va_y_vuelve_por_su_identificador() {
        for ajuste in [Ajuste::SinElegir, Ajuste::Ninguno]
            .into_iter()
            .chain(ASISTENTES.iter().map(Ajuste::Elegido))
        {
            assert_eq!(Ajuste::desde_id(ajuste.id()), Some(ajuste));
        }
        assert_eq!(Ajuste::desde_id("ChatGPT"), None);
        assert!(Ajuste::SinElegir.activo() && !Ajuste::Ninguno.activo());
    }
}
