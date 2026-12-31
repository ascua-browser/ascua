//! Disposición «Lateral» de la ventana: franja arriba, columna de pestañas a la
//! izquierda y la página a sangre en el resto. Todo puro y en píxeles lógicos;
//! el rectángulo que recibe el motor sale de aquí.

use eframe::egui::{Rect, Vec2, pos2};

pub(crate) const ALTO_FRANJA: f32 = 48.0;
pub(crate) const ANCHO_COLUMNA: f32 = 248.0;
pub(crate) const ANCHO_PLEGADA: f32 = 56.0;
/// Con menos ancho, la columna se muestra plegada diga lo que diga el ajuste.
pub(crate) const UMBRAL_PLEGADA: f32 = 900.0;
/// Con menos ancho, la columna desaparece.
pub(crate) const UMBRAL_OCULTA: f32 = 640.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ModoColumna {
    #[default]
    Desplegada,
    Plegada,
    Oculta,
}

/// Lo que, además del tamaño y del ajuste, cambia lo que se ve.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Estado {
    /// Hay un panel (menú, historial…) ocupando el área de la página.
    pub(crate) panel: bool,
    /// Se ha abierto la lista de pestañas de la ventana estrecha.
    pub(crate) lista: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Disposicion {
    pub(crate) modo: ModoColumna,
    pub(crate) franja: Rect,
    /// `None` con la columna oculta.
    pub(crate) columna: Option<Rect>,
    /// Área de la página: la ocupan también los paneles y la lista estrecha.
    pub(crate) pagina: Rect,
    /// La lista de pestañas ocupa el área de la página.
    pub(crate) lista_en_pagina: bool,
    pub(crate) pagina_visible: bool,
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
    let modo = modo(ancho, plegada);
    let ancho_columna = match modo {
        ModoColumna::Desplegada => ANCHO_COLUMNA,
        ModoColumna::Plegada => ANCHO_PLEGADA,
        ModoColumna::Oculta => 0.0,
    }
    .min(ancho);
    let alto_franja = ALTO_FRANJA.min(alto);
    let franja = Rect::from_min_max(pos2(0.0, 0.0), pos2(ancho, alto_franja));
    let columna = (modo != ModoColumna::Oculta)
        .then(|| Rect::from_min_max(pos2(0.0, alto_franja), pos2(ancho_columna, alto)));
    let pagina = Rect::from_min_max(pos2(ancho_columna, alto_franja), pos2(ancho, alto));
    let lista_en_pagina = estado.lista && modo == ModoColumna::Oculta;
    Disposicion {
        modo,
        franja,
        columna,
        pagina,
        lista_en_pagina,
        pagina_visible: !estado.panel && !lista_en_pagina,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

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

    #[test]
    fn la_pagina_se_oculta_con_un_panel_o_con_la_lista_estrecha() {
        let con =
            |ancho, panel, lista| calcular(vec2(ancho, 600.0), false, Estado { panel, lista });
        assert!(con(1000.0, false, false).pagina_visible);
        assert!(!con(1000.0, true, false).pagina_visible);
        let estrecha = con(480.0, false, true);
        assert!(estrecha.lista_en_pagina && !estrecha.pagina_visible);
        // Con sitio para la columna, la lista estrecha no cuenta.
        let ancha = con(1000.0, false, true);
        assert!(!ancha.lista_en_pagina && ancha.pagina_visible);
    }
}
