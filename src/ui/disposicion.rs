//! Disposición «Lateral» de la ventana: franja arriba, columna de pestañas a la
//! izquierda y la página a sangre en el resto. Todo puro y en píxeles lógicos;
//! el rectángulo que recibe el motor sale de aquí.

use eframe::egui::{Rect, Vec2, pos2, vec2};

pub(crate) const ALTO_FRANJA: f32 = 48.0;
pub(crate) const ANCHO_COLUMNA: f32 = 248.0;
pub(crate) const ANCHO_PLEGADA: f32 = 56.0;
/// Con un panel abierto en ella (menú, descargas, historial o marcadores).
pub(crate) const ANCHO_PANEL: f32 = 308.0;
/// Con menos ancho, la columna se muestra plegada diga lo que diga el ajuste.
pub(crate) const UMBRAL_PLEGADA: f32 = 900.0;
/// Con menos ancho, la columna desaparece.
pub(crate) const UMBRAL_OCULTA: f32 = 640.0;
/// Ancho del panel del asistente, a la derecha de la página.
pub(crate) const ANCHO_ASISTENTE: f32 = 400.0;
/// Lo que le queda a la página como poco con el panel al lado; si no llega, el
/// panel no sale.
pub(crate) const PAGINA_MINIMA: f32 = 480.0;
/// Hueco del color del fondo entre la tarjeta de la página y la del panel.
pub(crate) const SEPARACION_ASISTENTE: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ModoColumna {
    #[default]
    Desplegada,
    Plegada,
    /// Ensanchada porque enseña un panel.
    Panel,
    Oculta,
}

/// Lo que, además del tamaño y del ajuste, cambia lo que se ve.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Estado {
    /// Menú, descargas, historial o marcadores: van en la columna.
    pub(crate) panel: bool,
    /// Ajustes, paleta o información del sitio: sustituyen a la página.
    pub(crate) sustituye_pagina: bool,
    /// Menú de pestaña o de grupo: plegada, la columna no basta para leerlo.
    pub(crate) contextual: bool,
    /// Se ha abierto la lista de pestañas de la ventana estrecha.
    pub(crate) lista: bool,
    /// El panel del asistente está abierto y nada a pantalla completa.
    pub(crate) asistente: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Disposicion {
    pub(crate) modo: ModoColumna,
    pub(crate) franja: Rect,
    /// `None` con la columna oculta.
    pub(crate) columna: Option<Rect>,
    /// Área de la página: la ocupan también lo que la sustituye.
    pub(crate) pagina: Rect,
    /// La columna (lista o panel) ocupa el área de la página.
    pub(crate) columna_en_pagina: bool,
    pub(crate) pagina_visible: bool,
    /// Panel del asistente, si se ve: la página se estrecha para hacerle sitio.
    pub(crate) asistente: Option<Rect>,
}

/// Si en una ventana así caben la página y el panel del asistente.
pub(crate) fn cabe_asistente(ancho: f32, plegada: bool, estado: Estado) -> bool {
    let estado = Estado {
        asistente: true,
        sustituye_pagina: false,
        ..estado
    };
    calcular(vec2(ancho, 1.0), plegada, estado)
        .asistente
        .is_some()
}

/// Modo que toca para un ancho de ventana y el ajuste de plegado.
pub(crate) fn modo(ancho: f32, plegada: bool) -> ModoColumna {
    if ancho < UMBRAL_OCULTA {
        ModoColumna::Oculta
    } else if plegada || ancho < UMBRAL_PLEGADA {
        ModoColumna::Plegada
    } else {
        ModoColumna::Desplegada
    }
}

pub(crate) fn calcular(ventana: Vec2, plegada: bool, estado: Estado) -> Disposicion {
    let ancho = ventana.x.max(0.0);
    let alto = ventana.y.max(0.0);
    let base = modo(ancho, plegada);
    let modo = match base {
        ModoColumna::Oculta => base,
        _ if estado.panel => ModoColumna::Panel,
        ModoColumna::Plegada if estado.contextual => ModoColumna::Desplegada,
        _ => base,
    };
    let ancho_columna = match modo {
        ModoColumna::Desplegada => ANCHO_COLUMNA,
        ModoColumna::Plegada => ANCHO_PLEGADA,
        ModoColumna::Panel => ANCHO_PANEL,
        ModoColumna::Oculta => 0.0,
    }
    .min(ancho);
    let alto_franja = ALTO_FRANJA.min(alto);
    let franja = Rect::from_min_max(pos2(0.0, 0.0), pos2(ancho, alto_franja));
    let columna = (modo != ModoColumna::Oculta)
        .then(|| Rect::from_min_max(pos2(0.0, alto_franja), pos2(ancho_columna, alto)));
    let mut pagina = Rect::from_min_max(pos2(ancho_columna, alto_franja), pos2(ancho, alto));
    let columna_en_pagina = modo == ModoColumna::Oculta && (estado.lista || estado.panel);
    let pagina_visible = !estado.sustituye_pagina && !columna_en_pagina;
    let cabe = pagina.width() - ANCHO_ASISTENTE - SEPARACION_ASISTENTE >= PAGINA_MINIMA;
    let asistente = (estado.asistente && pagina_visible && cabe).then(|| {
        Rect::from_min_max(
            pos2(ancho - ANCHO_ASISTENTE, alto_franja),
            pos2(ancho, alto),
        )
    });
    if let Some(panel) = asistente {
        pagina.max.x = panel.left() - SEPARACION_ASISTENTE;
    }
    Disposicion {
        modo,
        franja,
        columna,
        pagina,
        columna_en_pagina,
        pagina_visible,
        asistente,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en(ancho: f32, plegada: bool) -> Disposicion {
        calcular(vec2(ancho, 800.0), plegada, Estado::default())
    }

    #[test]
    fn umbrales_de_900_y_640() {
        assert_eq!(en(1280.0, false).modo, ModoColumna::Desplegada);
        assert_eq!(en(900.0, false).modo, ModoColumna::Desplegada);
        assert_eq!(en(899.0, false).modo, ModoColumna::Plegada);
        assert_eq!(en(640.0, false).modo, ModoColumna::Plegada);
        assert_eq!(en(639.0, false).modo, ModoColumna::Oculta);
        // El ajuste pliega, pero no saca la columna de una ventana estrecha.
        assert_eq!(en(1280.0, true).modo, ModoColumna::Plegada);
        assert_eq!(en(480.0, true).modo, ModoColumna::Oculta);
    }

    #[test]
    fn la_pagina_va_a_sangre_bajo_la_franja_y_junto_a_la_columna() {
        for (ancho, plegada, izquierda) in [
            (1280.0, false, ANCHO_COLUMNA),
            (1280.0, true, ANCHO_PLEGADA),
            (480.0, false, 0.0),
        ] {
            let d = en(ancho, plegada);
            assert_eq!(d.pagina.min, pos2(izquierda, ALTO_FRANJA));
            assert_eq!(d.pagina.max, pos2(ancho, 800.0));
            assert_eq!(d.columna.map_or(0.0, |c| c.width()), izquierda);
            assert_eq!(d.franja.width(), ancho);
        }
    }

    #[test]
    fn la_pagina_nunca_queda_con_medidas_negativas() {
        for ancho in [-10.0, 0.0, 30.0, 55.0, 247.0, 639.0, 700.0, 950.0] {
            for alto in [-10.0, 0.0, 20.0, 48.0, 600.0] {
                for plegada in [false, true] {
                    let d = calcular(vec2(ancho, alto), plegada, Estado::default());
                    assert!(d.pagina.width() >= 0.0, "{ancho}x{alto}");
                    assert!(d.pagina.height() >= 0.0, "{ancho}x{alto}");
                }
            }
        }
    }

    fn con(ancho: f32, plegada: bool, estado: Estado) -> Disposicion {
        calcular(vec2(ancho, 600.0), plegada, estado)
    }

    const PANEL: Estado = Estado {
        panel: true,
        sustituye_pagina: false,
        contextual: false,
        lista: false,
        asistente: false,
    };

    #[test]
    fn un_panel_ensancha_la_columna_y_estrecha_la_pagina() {
        for (ancho, plegada) in [(1280.0, false), (1280.0, true), (700.0, false)] {
            let d = con(ancho, plegada, PANEL);
            assert_eq!(d.modo, ModoColumna::Panel);
            assert_eq!(d.columna.map(|c| c.width()), Some(ANCHO_PANEL));
            assert_eq!(d.pagina.left(), ANCHO_PANEL);
            assert!(d.pagina_visible && !d.columna_en_pagina);
            // Al cerrarlo vuelve a como estaba.
            assert_eq!(
                con(ancho, plegada, Estado::default()),
                en_600(ancho, plegada)
            );
        }
    }

    fn en_600(ancho: f32, plegada: bool) -> Disposicion {
        calcular(vec2(ancho, 600.0), plegada, Estado::default())
    }

    #[test]
    fn en_ventana_estrecha_el_panel_y_la_lista_ocupan_la_pagina() {
        let lista = Estado {
            lista: true,
            ..Default::default()
        };
        for estado in [PANEL, lista] {
            let d = con(480.0, false, estado);
            assert_eq!(d.columna, None);
            assert!(d.columna_en_pagina && !d.pagina_visible);
        }
        // Con sitio para la columna, la lista estrecha no cuenta.
        let ancha = con(1000.0, false, lista);
        assert!(!ancha.columna_en_pagina && ancha.pagina_visible);
    }

    #[test]
    fn lo_que_sustituye_a_la_pagina_no_mueve_la_columna() {
        let estado = Estado {
            sustituye_pagina: true,
            ..Default::default()
        };
        let d = con(1280.0, false, estado);
        assert_eq!(d.modo, ModoColumna::Desplegada);
        assert!(!d.pagina_visible);
    }

    const ASISTENTE: Estado = Estado {
        panel: false,
        sustituye_pagina: false,
        contextual: false,
        lista: false,
        asistente: true,
    };

    #[test]
    fn el_asistente_estrecha_la_pagina_por_la_derecha() {
        let d = con(1200.0, false, ASISTENTE);
        let panel = d.asistente.unwrap();
        assert_eq!(panel.width(), ANCHO_ASISTENTE);
        assert_eq!(panel.max, pos2(1200.0, 600.0));
        assert_eq!(panel.top(), ALTO_FRANJA);
        assert_eq!(d.pagina.right(), panel.left() - SEPARACION_ASISTENTE);
        // Las dos tarjetas empiezan y acaban a la misma altura.
        assert_eq!(d.pagina.y_range(), panel.y_range());
        assert_eq!(d.pagina.left(), ANCHO_COLUMNA);
        // Al cerrarlo recupera su ancho.
        assert_eq!(en(1200.0, false).pagina.right(), 1200.0);
    }

    #[test]
    fn el_umbral_depende_de_lo_que_ocupe_la_columna() {
        let cabe = |ancho, plegada| cabe_asistente(ancho, plegada, Estado::default());
        let sobra = SEPARACION_ASISTENTE + ANCHO_ASISTENTE + PAGINA_MINIMA;
        let justo = ANCHO_COLUMNA + sobra;
        assert_eq!(justo, 1136.0);
        assert!(cabe(justo, false));
        assert!(!cabe(justo - 1.0, false));
        assert!(cabe(justo - 1.0, true));
        assert!(cabe(ANCHO_PLEGADA + sobra, true));
        assert!(!cabe(ANCHO_PLEGADA + sobra - 1.0, true));
        assert!(!cabe(480.0, false));
        // Un panel en la columna también cuenta.
        assert!(!cabe_asistente(1150.0, false, PANEL));
    }

    #[test]
    fn el_asistente_no_sale_si_la_pagina_no_se_ve() {
        let tapada = Estado {
            sustituye_pagina: true,
            ..ASISTENTE
        };
        let d = con(1400.0, false, tapada);
        assert_eq!(d.asistente, None);
        assert_eq!(d.pagina.right(), 1400.0);
    }

    #[test]
    fn el_menu_contextual_despliega_la_columna_plegada() {
        let estado = Estado {
            contextual: true,
            ..Default::default()
        };
        assert_eq!(con(1280.0, true, estado).modo, ModoColumna::Desplegada);
        assert_eq!(con(700.0, false, estado).modo, ModoColumna::Desplegada);
        assert_eq!(con(1280.0, false, estado).modo, ModoColumna::Desplegada);
        assert_eq!(con(480.0, false, estado).modo, ModoColumna::Oculta);
    }
}
