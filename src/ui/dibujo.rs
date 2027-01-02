//! Trazos que egui no trae: degradados en rectángulos redondeados, iconos
//! finos, anillo de progreso y texto recortado.

use std::sync::Arc;

use eframe::egui;
use egui::{Color32, Pos2, Rect, Stroke, pos2, vec2};

use crate::esquina;
use crate::motor::Zona;
use crate::ui::theme::BORDE_PAGINA;

/// Las rectas del borde de una vista (izquierda, arriba y, con `derecha`, la
/// de ese lado), por fuera de ella y hasta donde empiezan las máscaras de las
/// esquinas. Todo en píxeles físicos.
fn rectas_de_borde(vista: Zona, radio: f32, grosor: f32, derecha: bool) -> Vec<Rect> {
    let (x, y) = (vista.izquierda as f32, vista.arriba as f32);
    let (x2, abajo) = (vista.derecha as f32, vista.abajo as f32);
    let fin = if derecha { x2 - radio } else { x2 };
    let lado = |desde: f32| {
        Rect::from_min_max(
            pos2(desde, y + radio),
            pos2(desde + grosor, abajo.max(y + radio)),
        )
    };
    let mut rectas = vec![
        lado(x - grosor),
        Rect::from_min_max(pos2(x + radio, y - grosor), pos2(fin.max(x + radio), y)),
    ];
    if derecha {
        rectas.push(lado(x2));
    }
    rectas
}

/// Borde fino alrededor de una vista, fuera de su rectángulo: dentro manda la
/// ventana de la vista. Los arcos los tapan las máscaras de las esquinas, que
/// dibujan el suyo; estos se ven cuando la vista está oculta (Ajustes, paleta).
/// El lado derecho solo va si no es el de la ventana.
pub(crate) fn borde_pagina(painter: &egui::Painter, vista: Zona, escala: f32, derecha: bool) {
    let (radio, grosor) = esquina::medidas(escala);
    let (radio, grosor) = (radio as f32, grosor as f32);
    for recta in rectas_de_borde(vista, radio, grosor, derecha) {
        let logica = Rect::from_min_max(
            (recta.min.to_vec2() / escala).to_pos2(),
            (recta.max.to_vec2() / escala).to_pos2(),
        );
        painter.rect_filled(logica, 0.0, BORDE_PAGINA);
    }
    let arriba = vista.arriba as f32 + radio;
    // Centro del cuarto de círculo y el ángulo, en medias vueltas, donde empieza.
    let mut arcos = vec![(vec2(vista.izquierda as f32 + radio, arriba), 1.0)];
    if derecha {
        arcos.push((vec2(vista.derecha as f32 - radio, arriba), 1.5));
    }
    let medio = radio + grosor / 2.0;
    for (centro, desde) in arcos {
        let arco: Vec<Pos2> = (0..=12)
            .map(|n| {
                let angulo = std::f32::consts::PI * (desde + n as f32 / 24.0);
                let punto = centro + medio * vec2(angulo.cos(), angulo.sin());
                (punto / escala).to_pos2()
            })
            .collect();
        painter.add(egui::Shape::line(
            arco,
            Stroke::new(grosor / escala, BORDE_PAGINA),
        ));
    }
}

/// Texto de una línea, cortado con «…» si pasa de `ancho`.
pub(crate) fn linea(
    painter: &egui::Painter,
    texto: &str,
    familia: egui::FontFamily,
    tamano: f32,
    color: Color32,
    ancho: f32,
) -> Arc<egui::Galley> {
    let fuente = egui::FontId::new(tamano, familia);
    let mut job = egui::text::LayoutJob::simple_singleline(texto.to_owned(), fuente, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(ancho.max(0.0));
    painter.layout_job(job)
}

/// Pinta `galley` con su borde izquierdo en `x`, centrado en vertical en `y`.
pub(crate) fn a_la_izquierda(
    painter: &egui::Painter,
    x: f32,
    y: f32,
    galley: Arc<egui::Galley>,
    color: Color32,
) {
    let alto = galley.size().y;
    painter.galley(pos2(x, y - alto / 2.0), galley, color);
}

/// Glifo de la fuente de iconos del sistema; sin ella, un punto.
pub(crate) fn glifo(
    painter: &egui::Painter,
    con_iconos: bool,
    centro: Pos2,
    glifo: char,
    tamano: f32,
    color: Color32,
) {
    if con_iconos {
        painter.text(
            centro,
            egui::Align2::CENTER_CENTER,
            glifo,
            egui::FontId::new(tamano, egui::FontFamily::Name("icons".into())),
            color,
        );
    } else {
        painter.circle_filled(centro, 2.0, color);
    }
}

/// Degradado lineal de `desde` a `hasta` sobre un rectángulo de esquinas
/// redondeadas, a lo ancho o a lo alto.
pub(crate) fn degradado(
    painter: &egui::Painter,
    rect: Rect,
    radios: egui::CornerRadius,
    desde: Color32,
    hasta: Color32,
    vertical: bool,
) {
    const PASOS: usize = 6;
    let maximo = rect.width().min(rect.height()) / 2.0;
    let radio = |r: u8| f32::from(r).min(maximo);
    // En el sentido de las agujas del reloj desde la esquina superior izquierda.
    let esquinas = [
        (rect.left_top(), radio(radios.nw), vec2(1.0, 1.0), 180.0f32),
        (rect.right_top(), radio(radios.ne), vec2(-1.0, 1.0), 270.0),
        (rect.right_bottom(), radio(radios.se), vec2(-1.0, -1.0), 0.0),
        (rect.left_bottom(), radio(radios.sw), vec2(1.0, -1.0), 90.0),
    ];
    let color_en = |p: Pos2| {
        let t = if vertical {
            (p.y - rect.top()) / rect.height().max(1.0)
        } else {
            (p.x - rect.left()) / rect.width().max(1.0)
        };
        desde.lerp_to_gamma(hasta, t.clamp(0.0, 1.0))
    };
    let mut malla = egui::Mesh::default();
    malla.colored_vertex(rect.center(), color_en(rect.center()));
    for (esquina, r, hacia, inicio) in esquinas {
        let centro = esquina + hacia * r;
        for paso in 0..=PASOS {
            let angulo = (inicio + 90.0 * paso as f32 / PASOS as f32).to_radians();
            let p = centro + r * vec2(angulo.cos(), angulo.sin());
            malla.colored_vertex(p, color_en(p));
        }
    }
    let borde = malla.vertices.len() as u32 - 1;
    for i in 1..=borde {
        malla.add_triangle(0, i, if i == borde { 1 } else { i + 1 });
    }
    painter.add(egui::Shape::mesh(malla));
}

/// Línea incandescente: de transparente a brasa (al 55 %) y a casi blanco, con
/// un halo suave.
pub(crate) fn linea_incandescente(
    painter: &egui::Painter,
    rect: Rect,
    brasa: Color32,
    clara: Color32,
) {
    let halo = rect.shrink2(vec2(rect.width() * 0.2, 0.0));
    for (margen, alfa) in [(3.0, 14), (2.0, 24), (1.0, 40)] {
        painter.rect_filled(
            halo.expand2(vec2(margen, margen)),
            margen + 1.0,
            Color32::from_rgba_unmultiplied(0xff, 0x78, 0x1f, alfa),
        );
    }
    let medio = rect.left() + rect.width() * 0.55;
    let mut izquierda = rect;
    izquierda.max.x = medio;
    let mut derecha = rect;
    derecha.min.x = medio;
    let radios = egui::CornerRadius::ZERO;
    degradado(
        painter,
        izquierda,
        radios,
        Color32::TRANSPARENT,
        brasa,
        false,
    );
    degradado(painter, derecha, radios, brasa, clara, false);
}

/// Aspa de cerrar, de `lado` píxeles.
pub(crate) fn aspa(painter: &egui::Painter, centro: Pos2, lado: f32, color: Color32) {
    let caja = Rect::from_center_size(centro, vec2(lado, lado));
    let trazo = Stroke::new(1.1, color);
    painter.line_segment([caja.left_top(), caja.right_bottom()], trazo);
    painter.line_segment([caja.right_top(), caja.left_bottom()], trazo);
}

/// Signo «+» de `lado` píxeles.
pub(crate) fn mas(painter: &egui::Painter, centro: Pos2, lado: f32, color: Color32) {
    let trazo = Stroke::new(1.2, color);
    let medio = lado / 2.0;
    painter.line_segment(
        [centro - vec2(medio, 0.0), centro + vec2(medio, 0.0)],
        trazo,
    );
    painter.line_segment(
        [centro - vec2(0.0, medio), centro + vec2(0.0, medio)],
        trazo,
    );
}

/// Antifaz de la navegación privada (la fuente de iconos no trae uno).
pub(crate) fn antifaz(painter: &egui::Painter, centro: Pos2, color: Color32) {
    let trazo = Stroke::new(1.2, color);
    let contorno = [
        vec2(-7.0, -2.0),
        vec2(-5.0, -3.5),
        vec2(-2.0, -3.0),
        vec2(0.0, -2.0),
        vec2(2.0, -3.0),
        vec2(5.0, -3.5),
        vec2(7.0, -2.0),
        vec2(6.0, 2.0),
        vec2(3.5, 3.5),
        vec2(1.5, 2.5),
        vec2(0.0, 1.0),
        vec2(-1.5, 2.5),
        vec2(-3.5, 3.5),
        vec2(-6.0, 2.0),
    ];
    painter.add(egui::Shape::closed_line(
        contorno.iter().map(|&d| centro + d).collect(),
        trazo,
    ));
    for x in [-3.2, 3.2] {
        painter.circle_filled(centro + vec2(x, -0.2), 1.2, color);
    }
}

/// Altavoz del sonido de una pestaña, con dos ondas o tachado; a `escala` 1
/// ocupa unos 13×11 píxeles.
pub(crate) fn altavoz(
    painter: &egui::Painter,
    centro: Pos2,
    tachado: bool,
    color: Color32,
    escala: f32,
) {
    let trazo = Stroke::new(1.2 * escala.max(0.85), color);
    let en = |x: f32, y: f32| centro + vec2(x, y) * escala;
    let cuerpo = [
        (-6.0, -2.0),
        (-3.5, -2.0),
        (-0.5, -5.0),
        (-0.5, 5.0),
        (-3.5, 2.0),
        (-6.0, 2.0),
    ];
    painter.add(egui::Shape::closed_line(
        cuerpo.iter().map(|&(x, y)| en(x, y)).collect(),
        trazo,
    ));
    if tachado {
        painter.line_segment([en(2.0, -2.5), en(7.0, 2.5)], trazo);
        painter.line_segment([en(7.0, -2.5), en(2.0, 2.5)], trazo);
        return;
    }
    for radio in [3.5, 6.5] {
        let onda = (0..=8)
            .map(|n| {
                let angulo = (n as f32 / 8.0 - 0.5) * std::f32::consts::FRAC_PI_2;
                en(0.5 + radio * angulo.cos(), radio * angulo.sin())
            })
            .collect();
        painter.add(egui::Shape::line(onda, trazo));
    }
}

/// Cinta de marcapáginas.
pub(crate) fn marcapaginas(painter: &egui::Painter, centro: Pos2, color: Color32) {
    let puntos = [
        vec2(-4.0, -6.0),
        vec2(4.0, -6.0),
        vec2(4.0, 6.0),
        vec2(0.0, 2.8),
        vec2(-4.0, 6.0),
    ];
    painter.add(egui::Shape::closed_line(
        puntos.iter().map(|&d| centro + d).collect(),
        Stroke::new(1.1, color),
    ));
}

/// Punta de flecha de una sección: hacia abajo si está abierta.
pub(crate) fn punta(painter: &egui::Painter, centro: Pos2, abierta: bool, color: Color32) {
    let puntos = if abierta {
        [vec2(-3.0, -1.5), vec2(0.0, 1.5), vec2(3.0, -1.5)]
    } else {
        [vec2(-1.5, -3.0), vec2(1.5, 0.0), vec2(-1.5, 3.0)]
    };
    painter.line(
        puntos.iter().map(|&d| centro + d).collect(),
        Stroke::new(1.2, color),
    );
}

/// Icono del botón de plegar: una ventana con su columna.
pub(crate) fn icono_columna(painter: &egui::Painter, centro: Pos2, color: Color32) {
    let caja = Rect::from_center_size(centro, vec2(12.0, 11.0));
    let trazo = Stroke::new(1.2, color);
    painter.rect_stroke(caja, 2.0, trazo, egui::StrokeKind::Middle);
    let x = caja.left() + 4.0;
    painter.line_segment([pos2(x, caja.top()), pos2(x, caja.bottom())], trazo);
}

/// Las dos zetas de una pestaña dormida, con su borde derecho en `x`.
pub(crate) fn zetas(painter: &egui::Painter, x: f32, y: f32, color: Color32) {
    for (dx, dy, tamano) in [(-7.0, 2.0, 10.0), (-2.0, -3.0, 8.0)] {
        painter.text(
            pos2(x + dx, y + dy),
            egui::Align2::CENTER_CENTER,
            "z",
            egui::FontId::proportional(tamano),
            color,
        );
    }
}

/// Anillo de progreso: pista completa y arco de la parte hecha desde arriba.
pub(crate) fn anillo(
    painter: &egui::Painter,
    centro: Pos2,
    radio: f32,
    parte: f32,
    pista: Color32,
    color: Color32,
) {
    painter.circle_stroke(centro, radio, Stroke::new(2.0, pista));
    let parte = parte.clamp(0.0, 1.0);
    let pasos = (parte * 48.0).ceil() as usize;
    if pasos == 0 {
        return;
    }
    let arco: Vec<Pos2> = (0..=pasos)
        .map(|i| {
            let angulo = std::f32::consts::TAU * (parte * i as f32 / pasos as f32 - 0.25);
            centro + radio * vec2(angulo.cos(), angulo.sin())
        })
        .collect();
    painter.line(arco, Stroke::new(2.0, color));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_borde_de_la_pagina_va_por_fuera_de_ella() {
        let pagina = Zona {
            izquierda: 248,
            arriba: 48,
            derecha: 1200,
            abajo: 760,
        };
        let rectas = rectas_de_borde(pagina, 10.0, 1.0, false);
        let [izquierda, arriba] = rectas[..] else {
            panic!("{rectas:?}");
        };
        assert_eq!(
            izquierda,
            Rect::from_min_max(pos2(247.0, 58.0), pos2(248.0, 760.0))
        );
        assert_eq!(
            arriba,
            Rect::from_min_max(pos2(258.0, 47.0), pos2(1200.0, 48.0))
        );
        // Con el panel al lado la página cierra también por la derecha.
        let rectas = rectas_de_borde(pagina, 10.0, 1.0, true);
        assert_eq!(rectas[1].right(), 1190.0);
        assert_eq!(
            rectas[2],
            Rect::from_min_max(pos2(1200.0, 58.0), pos2(1201.0, 760.0))
        );
    }
}
