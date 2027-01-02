//! Páginas internas (nueva pestaña normal y privada): direcciones, HTML y los
//! scripts que las actualizan sin recargar. No dependen de ningún motor.

use std::sync::OnceLock;

use crate::asistente::Asistente;
use crate::i18n::{self, Idioma, Texto};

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

/// Texto apto para ir dentro de HTML (contenido o atributo).
fn escapar_html(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Como `escapar_html`, convirtiendo además `**así**` en negrita.
fn html_con_negritas(texto: &str) -> String {
    escapar_html(texto)
        .split("**")
        .enumerate()
        .map(|(i, tramo)| {
            if i % 2 == 1 {
                format!("<b>{tramo}</b>")
            } else {
                tramo.to_owned()
            }
        })
        .collect()
}

/// Textos visibles de una página interna: (marcador, texto). El marcador es el
/// `__T_…__` de la plantilla y el `data-t` del elemento que lo muestra.
fn textos_de_pagina(privada: bool) -> &'static [(&'static str, Texto)] {
    if privada {
        &[
            ("encabezado", Texto::NavegacionPrivada),
            ("intro", Texto::PrivadaIntro),
            ("titulo_lista", Texto::PrivadaTitulo),
            ("no_registra", Texto::PrivadaNoRegistra),
            ("no_conserva", Texto::PrivadaNoConserva),
            ("bloquea", Texto::PrivadaBloquea),
            ("no_oculta", Texto::PrivadaNoOculta),
        ]
    } else {
        &[]
    }
}

/// Título de la página, pista del campo de búsqueda y etiqueta del botón.
fn textos_de_formulario(privada: bool) -> (Texto, Texto, Texto) {
    if privada {
        (
            Texto::NavegacionPrivada,
            Texto::PrivadaPista,
            Texto::PaginaIr,
        )
    } else {
        (Texto::NuevaPestana, Texto::PaginaPista, Texto::PaginaIr)
    }
}

/// Rellena los marcadores de texto de una plantilla.
fn traducir_pagina(plantilla: &str, privada: bool, idioma: Idioma) -> String {
    let (titulo, pista, ir) = textos_de_formulario(privada);
    let fijo = |texto| escapar_html(i18n::en_idioma(idioma, texto));
    let mut html = plantilla
        .replace("__LANG__", idioma.codigo())
        .replace("__T_titulo__", &fijo(titulo))
        .replace("__T_pista__", &fijo(pista))
        .replace("__T_ir__", &fijo(ir));
    for &(marca, texto) in textos_de_pagina(privada) {
        html = html.replace(
            &format!("__T_{marca}__"),
            &html_con_negritas(i18n::en_idioma(idioma, texto)),
        );
    }
    html
}

/// HTML de la nueva pestaña con el buscador y el idioma vigentes. Logo y fuente
/// se embeben una vez; lo demás se sustituye en cada petición.
pub fn newtab_html(search_template: &str, idioma: Idioma, asistente: Option<&Asistente>) -> String {
    static HTML: OnceLock<String> = OnceLock::new();
    let base = HTML.get_or_init(|| {
        include_str!("../../assets/newtab.html")
            .replace(
                "__LOGO__",
                &include_str!("../../assets/brand/ascua-mark.svg").replacen(
                    "<svg ",
                    r#"<svg class="logo" role="img" aria-label="Ascua" "#,
                    1,
                ),
            )
            .replace(
                "__FONT__",
                include_str!("../../assets/spacegrotesk.b64").trim(),
            )
    });
    let acceso = match asistente {
        Some(a) => format!(
            r#"<a id="asistente" href="{}">{}</a>"#,
            escapar_html(a.inicio),
            escapar_html(a.nombre)
        ),
        None => r#"<a id="asistente" hidden></a>"#.to_owned(),
    };
    // La plantilla del usuario, al final: no se interpreta como marcador.
    traducir_pagina(base, false, idioma)
        .replace("__ASISTENTE__", &acceso)
        .replace("__SEARCH__", &js_string(search_template))
}

/// Script que pone o quita el acceso al asistente en una nueva pestaña abierta.
pub fn js_de_asistente(asistente: Option<&Asistente>) -> String {
    let (oculto, inicio, nombre) = match asistente {
        Some(a) => (false, a.inicio, a.nombre),
        None => (true, "", ""),
    };
    format!(
        "(function(a){{if(!a)return;a.hidden={oculto};a.href={};a.textContent={};}})\
         (document.getElementById('asistente'));",
        js_string(inicio),
        js_string(nombre),
    )
}

/// HTML de la nueva pestaña privada.
pub fn private_html(search_template: &str, idioma: Idioma) -> String {
    static HTML: OnceLock<String> = OnceLock::new();
    let base = HTML.get_or_init(|| {
        include_str!("../../assets/private.html").replace(
            "__FONT__",
            include_str!("../../assets/spacegrotesk.b64").trim(),
        )
    });
    traducir_pagina(base, true, idioma).replace("__SEARCH__", &js_string(search_template))
}

/// Script que cambia el buscador de una página interna ya abierta.
pub fn js_de_buscador(search_template: &str) -> String {
    format!("window.ascuaBuscador={};", js_string(search_template))
}

/// Script que pone en otro idioma los textos de una página interna abierta.
pub fn js_de_idioma(privada: bool, idioma: Idioma) -> String {
    let (titulo, pista, ir) = textos_de_formulario(privada);
    let textos: serde_json::Map<String, serde_json::Value> = textos_de_pagina(privada)
        .iter()
        .map(|&(marca, texto)| {
            let html = html_con_negritas(i18n::en_idioma(idioma, texto));
            (marca.to_owned(), html.into())
        })
        .collect();
    format!(
        "(function(t){{document.documentElement.lang={};document.title={};\
         document.getElementById('q').placeholder={};\
         document.querySelector('.go').setAttribute('aria-label',{});\
         document.querySelectorAll('[data-t]').forEach(function(e){{\
         e.innerHTML=t[e.getAttribute('data-t')];}});}})({});",
        js_string(idioma.codigo()),
        js_string(i18n::en_idioma(idioma, titulo)),
        js_string(i18n::en_idioma(idioma, pista)),
        js_string(i18n::en_idioma(idioma, ir)),
        serde_json::Value::Object(textos),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_paginas_internas_salen_completas_en_cada_idioma() {
        for idioma in [Idioma::Es, Idioma::En] {
            for html in [
                newtab_html("https://a.es/?q=%s", idioma, None),
                private_html("https://a.es/?q=%s", idioma),
            ] {
                assert!(html.contains(&format!("<html lang=\"{}\">", idioma.codigo())));
                assert!(!html.contains("__T_"));
                assert!(!html.contains("**no"));
            }
        }
        let nueva = newtab_html("https://a.es/?q=%s", Idioma::Es, None);
        assert!(nueva.contains("<svg class=\"logo\""));
        let privada = private_html("https://a.es/?q=%s", Idioma::En);
        assert!(privada.contains("<title>Private browsing</title>"));
        assert!(privada.contains("<b>doesn&#39;t save</b>"));
    }

    #[test]
    fn la_nueva_pestana_solo_enlaza_al_asistente_elegido() {
        use crate::asistente::ASISTENTES;
        let sin = newtab_html("https://a.es/?q=%s", Idioma::Es, None);
        assert!(sin.contains(r#"<a id="asistente" hidden></a>"#));
        assert!(!sin.contains("claude.ai") && !sin.contains("__ASISTENTE__"));
        let grok = newtab_html("https://a.es/?q=%s", Idioma::Es, Some(&ASISTENTES[2]));
        assert!(grok.contains(r#"<a id="asistente" href="https://grok.com/">Grok</a>"#));
        let js = js_de_asistente(Some(&ASISTENTES[0]));
        assert!(js.contains("a.hidden=false") && js.contains("\"ChatGPT\""));
        assert!(js_de_asistente(None).contains("a.hidden=true"));
    }

    #[test]
    fn el_texto_insertado_en_html_se_escapa() {
        assert_eq!(
            html_con_negritas("a <i> & \"b\" **c'**"),
            "a &lt;i&gt; &amp; &quot;b&quot; <b>c&#39;</b>"
        );
    }

    #[test]
    fn el_script_de_idioma_lleva_un_texto_por_elemento_marcado() {
        let js = js_de_idioma(true, Idioma::En);
        let plantilla = include_str!("../../assets/private.html");
        assert_eq!(
            plantilla.matches("data-t=\"").count(),
            textos_de_pagina(true).len()
        );
        for (marca, _) in textos_de_pagina(true) {
            assert!(
                plantilla.contains(&format!("data-t=\"{marca}\"")),
                "{marca}"
            );
            assert!(js.contains(&format!("\"{marca}\":")), "{marca}");
        }
        if let Ok(ruta) = std::env::var("ASCUA_DUMP_JS") {
            std::fs::write(ruta, js).unwrap();
        }
    }
}
