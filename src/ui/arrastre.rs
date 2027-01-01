//! Arrastrar pestañas en la columna: dónde caería la que se lleva y cómo se
//! enseña. Todo se dibuja dentro de la columna: sobre la página taparía la
//! ventana nativa.

use std::time::Duration;

use eframe::egui;
use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::i18n;
use crate::tabs::Destino;
use crate::ui::columna::{inicial_de_sitio, pintar_sitio};
use crate::ui::dibujo;
use crate::ui::theme::{AMBAR, BRASA, FONDO, INK, peso_medio};
use crate::util::short_host;

/// Cuánto hay que mover el ratón, pulsado, para que sea un arrastre y no un
/// clic. Es la misma distancia a partir de la que egui ya no da el clic.
pub(crate) const UMBRAL_ARRASTRE: f32 = 6.0;
/// Franja de los bordes de la lista que la desplaza al arrastrar.
const BORDE_DESPLAZA: f32 = 24.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Arrastre {
    /// Pestaña que se lleva (por id: puede cerrarse alguna mientras tanto).
    pub(crate) id: u64,
    /// Donde se pulsó.
    pub(crate) desde: Pos2,
    /// Ya se ha pasado el umbral.
    pub(crate) activo: bool,
    /// Depuración (`ASCUA_DEBUG_DRAG`): el ratón se da por puesto aquí y no se
    /// suelta nunca.
    pub(crate) fijo: Option<Pos2>,
}

/// Algo de la lista sobre lo que se puede soltar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Pieza {
    /// Una celda de la rejilla de fijadas.
    Fijada(usize),
    Fila {
        indice: usize,
        grupo: Option<u32>,
    },
    /// Cabecera de grupo, con la primera y la siguiente a la última de sus
    /// pestañas.
    Cabecera {
        grupo: u32,
        primera: usize,
        tras_ultima: usize,
        plegado: bool,
    },
    /// La fila «Nueva pestaña»: el final, fuera de todo grupo.
    Final,
}

/// Lo que se ha pintado este cuadro, para saber dónde cae la pestaña.
pub(crate) struct Zonas {
    /// La columna entera: soltar fuera cancela.
    pub(crate) columna: Rect,
    /// La rejilla de fijadas, o el hueco que la sustituye si no hay ninguna.
    pub(crate) rejilla: Option<Rect>,
    /// Las fijadas van en una sola columna (columna plegada).
    pub(crate) rejilla_vertical: bool,
    pub(crate) lista: Rect,
    pub(crate) piezas: Vec<(Rect, Pieza)>,
    /// Caja de cada grupo, para resaltar el destino.
    pub(crate) grupos: Vec<(u32, Rect)>,
    pub(crate) pestanas: usize,
    pub(crate) fijadas: usize,
}

impl Default for Zonas {
    fn default() -> Self {
        Self {
            columna: Rect::NOTHING,
            rejilla: None,
            rejilla_vertical: false,
            lista: Rect::NOTHING,
            piezas: Vec::new(),
            grupos: Vec::new(),
            pestanas: 0,
            fijadas: 0,
        }
    }
}

/// Línea del punto de inserción: de un extremo a otro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Linea {
    pub(crate) desde: Pos2,
    pub(crate) hasta: Pos2,
}

fn horizontal(rect: Rect, y: f32) -> Option<Linea> {
    Some(Linea {
        desde: pos2(rect.left(), y),
        hasta: pos2(rect.right(), y),
    })
}

fn vertical(rect: Rect, x: f32) -> Option<Linea> {
    Some(Linea {
        desde: pos2(x, rect.top()),
        hasta: pos2(x, rect.bottom()),
    })
}

/// Dónde caería la pestaña con el ratón en `pos`, y la línea que lo enseña.
/// `None`: ahí no se puede soltar. Las privadas (`fijable` a falso) no entran
/// en la rejilla.
pub(crate) fn destino_en(
    pos: Pos2,
    zonas: &Zonas,
    fijable: bool,
) -> Option<(Destino, Option<Linea>)> {
    if !zonas.columna.contains(pos) {
        return None;
    }
    if zonas.rejilla.is_some_and(|r| r.contains(pos)) {
        return fijable.then(|| destino_en_rejilla(pos, zonas));
    }
    if !zonas.lista.contains(pos) {
        return None;
    }
    let lejos = |r: &Rect| (r.top() - pos.y).max(pos.y - r.bottom()).max(0.0);
    let cercana = zonas
        .piezas
        .iter()
        .filter(|(_, p)| !matches!(p, Pieza::Fijada(_)))
        .min_by(|a, b| lejos(&a.0).total_cmp(&lejos(&b.0)));
    let final_de_lista = Destino {
        indice: zonas.pestanas,
        grupo: None,
        fijada: false,
    };
    let Some(&(rect, pieza)) = cercana else {
        return Some((final_de_lista, None));
    };
    let destino = |indice, grupo| Destino {
        indice,
        grupo,
        fijada: false,
    };
    Some(match pieza {
        Pieza::Fila { indice, grupo } if pos.y < rect.center().y => {
            (destino(indice, grupo), horizontal(rect, rect.top() - 1.0))
        }
        Pieza::Fila { indice, grupo } => (
            destino(indice + 1, grupo),
            horizontal(rect, rect.bottom() + 1.0),
        ),
        // La parte alta de la cabecera es «antes del grupo»; el resto, dentro.
        Pieza::Cabecera { primera, .. } if pos.y < rect.top() + rect.height() * 0.3 => {
            (destino(primera, None), horizontal(rect, rect.top() - 2.0))
        }
        Pieza::Cabecera {
            grupo,
            tras_ultima,
            plegado: true,
            ..
        } => (destino(tras_ultima, Some(grupo)), None),
        Pieza::Cabecera { grupo, primera, .. } => (
            destino(primera, Some(grupo)),
            horizontal(rect, rect.bottom() + 1.0),
        ),
        Pieza::Final | Pieza::Fijada(_) => (final_de_lista, horizontal(rect, rect.top() - 1.0)),
    })
}

/// Fijarla, antes o después de la celda más cercana.
fn destino_en_rejilla(pos: Pos2, zonas: &Zonas) -> (Destino, Option<Linea>) {
    let fijada = |indice| Destino {
        indice,
        grupo: None,
        fijada: true,
    };
    let cercana = zonas
        .piezas
        .iter()
        .filter_map(|&(r, p)| match p {
            Pieza::Fijada(i) => Some((r, i)),
            _ => None,
        })
        .min_by(|a, b| {
            a.0.distance_sq_to_pos(pos)
                .total_cmp(&b.0.distance_sq_to_pos(pos))
        });
    // Sin ninguna fijada no hay línea: se resalta el hueco entero.
    let Some((rect, i)) = cercana else {
        return (fijada(0), None);
    };
    if zonas.rejilla_vertical {
        if pos.y < rect.center().y {
            (fijada(i), horizontal(rect, rect.top() - 1.5))
        } else {
            (fijada(i + 1), horizontal(rect, rect.bottom() + 1.5))
        }
    } else if pos.x < rect.center().x {
        (fijada(i), vertical(rect, rect.left() - 2.0))
    } else {
        (fijada(i + 1), vertical(rect, rect.right() + 2.0))
    }
}

/// Cuánto hay que desplazar la lista (hacia abajo el contenido si es positivo)
/// con el ratón en `pos`.
pub(crate) fn desplazamiento(pos: Pos2, lista: Rect) -> f32 {
    if !lista.x_range().contains(pos.x) {
        0.0
    } else if pos.y < lista.top() + BORDE_DESPLAZA {
        9.0
    } else if pos.y > lista.bottom() - BORDE_DESPLAZA {
        -9.0
    } else {
        0.0
    }
}

impl AscuaApp {
    /// Apunta la pestaña sobre la que se acaba de pulsar: si el ratón se mueve
    /// lo bastante sin soltarse, se arrastra.
    pub(crate) fn vigilar_pulsacion(&mut self, ui: &egui::Ui, resp: &egui::Response, id: u64) {
        if !resp.is_pointer_button_down_on() {
            return;
        }
        let (pulsado, origen) =
            ui.input(|i| (i.pointer.primary_pressed(), i.pointer.press_origin()));
        if pulsado && let Some(desde) = origen {
            self.arrastre = Some(Arrastre {
                id,
                desde,
                activo: false,
                fijo: None,
            });
        }
    }

    /// Si se está llevando una pestaña que se podría fijar.
    pub(crate) fn arrastra_una_fijable(&self) -> bool {
        self.arrastre
            .filter(|a| a.activo)
            .and_then(|a| self.tabs.index_of(a.id))
            .is_some_and(|i| self.tabs.tabs[i].fijable())
    }

    /// Con la columna ya pintada: avanza el arrastre, suelta o dibuja dónde
    /// caería.
    pub(crate) fn seguir_arrastre(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(mut arrastre) = self.arrastre else {
            return;
        };
        let (raton, pulsado, soltado) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
            )
        });
        let Some(idx) = self.tabs.index_of(arrastre.id) else {
            self.arrastre = None;
            return;
        };
        let raton = arrastre.fijo.or(raton);
        if !arrastre.activo {
            if !pulsado {
                self.arrastre = None;
            } else if raton.is_some_and(|p| p.distance(arrastre.desde) > UMBRAL_ARRASTRE) {
                arrastre.activo = true;
                self.arrastre = Some(arrastre);
                // Para que Esc llegue aquí y no a la página.
                self.foco_propio();
                ui.ctx().request_repaint();
            }
            return;
        }
        let fijable = self.tabs.tabs[idx].fijable();
        let destino = raton.and_then(|p| destino_en(p, &self.zonas, fijable));
        if arrastre.fijo.is_none() && !pulsado {
            // Sin haberlo visto soltar, se da por cancelado.
            if soltado && let Some((destino, _)) = destino {
                pending.push(Action::MoveTab(arrastre.id, destino));
            }
            self.arrastre = None;
            ui.ctx().request_repaint();
            return;
        }
        ui.ctx().set_cursor_icon(if destino.is_some() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::NotAllowed
        });
        self.dibujar_arrastre(ui, idx, raton, destino);
        if let Some(p) = raton
            && arrastre.fijo.is_none()
            && desplazamiento(p, self.zonas.lista) != 0.0
        {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }

    fn dibujar_arrastre(
        &mut self,
        ui: &egui::Ui,
        idx: usize,
        raton: Option<Pos2>,
        destino: Option<(Destino, Option<Linea>)>,
    ) {
        let pintor = ui.painter().clone();
        let lista = pintor.with_clip_rect(self.zonas.lista.expand(2.0).intersect(ui.clip_rect()));

        // El sitio del que sale, apagado.
        let origen = self.zonas.piezas.iter().find(|(_, p)| match *p {
            Pieza::Fijada(i) => i == idx,
            Pieza::Fila { indice, .. } => indice == idx,
            _ => false,
        });
        if let Some(&(rect, pieza)) = origen {
            let pintor = if matches!(pieza, Pieza::Fijada(_)) {
                &pintor
            } else {
                &lista
            };
            pintor.rect_filled(rect, 9.0, FONDO.gamma_multiply(0.65));
            let esquinas = [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
                rect.left_top(),
            ];
            pintor.extend(egui::Shape::dashed_line(
                &esquinas,
                Stroke::new(1.0, AMBAR.gamma_multiply(0.45)),
                4.0,
                3.0,
            ));
        }

        // Antes que las marcas: ellas van encima y no se pierden debajo.
        if let Some(raton) = raton {
            self.dibujar_fantasma(ui, idx, raton);
        }

        if let Some((destino, linea)) = destino {
            if let Some(id) = destino.grupo
                && let Some(&(_, caja)) = self.zonas.grupos.iter().find(|g| g.0 == id)
                && let Some(g) = self.tabs.group(id)
            {
                let [r, v, a] = g.color;
                let color = Color32::from_rgb(r, v, a);
                lista.rect(
                    caja,
                    11.0,
                    color.gamma_multiply(0.18),
                    Stroke::new(1.5, color),
                    StrokeKind::Inside,
                );
            }
            // Sin fijadas, se enciende el hueco que las recibe.
            if destino.fijada
                && self.zonas.fijadas == 0
                && let Some(hueco) = self.zonas.rejilla
            {
                pintor.rect(
                    hueco,
                    9.0,
                    BRASA.gamma_multiply(0.18),
                    Stroke::new(1.5, AMBAR),
                    StrokeKind::Inside,
                );
            }
            if let Some(Linea { desde, hasta }) = linea {
                let pintor = if destino.fijada { &pintor } else { &lista };
                pintor.line_segment([desde, hasta], Stroke::new(2.0, BRASA));
                // El punto, un poco metido: en el borde se recortaría.
                let hacia = (hasta - desde).normalized() * 2.0;
                pintor.circle(desde + hacia, 3.0, FONDO, Stroke::new(2.0, AMBAR));
            }
        }
    }

    /// La pestaña que se lleva, junto al ratón y sin salirse de la columna.
    fn dibujar_fantasma(&mut self, ui: &egui::Ui, idx: usize, raton: Pos2) {
        let idioma = i18n::idioma();
        let tab = &self.tabs.tabs[idx];
        let titulo = tab.titulo_visible(idioma).to_owned();
        let host = short_host(&tab.url);
        let favicon = tab.favicon.clone();
        let privada = tab.private;

        let columna = self.zonas.columna;
        let estrecha = self.zonas.rejilla_vertical;
        let ancho = if estrecha {
            32.0
        } else {
            (columna.width() - 40.0).clamp(0.0, 200.0)
        };
        let medidas = vec2(ancho, 30.0);
        let esquina = pos2(
            (raton.x + 10.0)
                .min(columna.right() - medidas.x - 4.0)
                .max(columna.left() + 4.0),
            (raton.y + 18.0)
                .min(columna.bottom() - medidas.y - 4.0)
                .max(columna.top() + 4.0),
        );
        let caja = Rect::from_min_size(esquina, medidas);
        let pintor = ui.painter();
        let sombra = egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(160),
        };
        pintor.add(sombra.as_shape(caja, 9));
        pintor.rect(
            caja,
            CornerRadius::same(9),
            Color32::from_rgb(0x35, 0x27, 0x1d),
            Stroke::new(1.0, Color32::from_rgb(0x6a, 0x4a, 0x32)),
            StrokeKind::Inside,
        );
        let centro = if estrecha {
            caja.center()
        } else {
            pos2(caja.left() + 17.0, caja.center().y)
        };
        if privada {
            dibujo::antifaz(pintor, centro, INK);
        } else if favicon.is_some() || inicial_de_sitio(&host, &titulo).0 != '·' {
            pintar_sitio(pintor, centro, favicon.as_ref(), &host, &titulo, false);
        }
        if !estrecha {
            let x = caja.left() + 33.0;
            let texto = dibujo::linea(
                pintor,
                &titulo,
                peso_medio(),
                12.5,
                INK,
                caja.right() - 9.0 - x,
            );
            dibujo::a_la_izquierda(pintor, x, caja.center().y, texto, INK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fila(y: f32) -> Rect {
        Rect::from_min_size(pos2(8.0, y), vec2(232.0, 34.0))
    }

    /// Dos fijadas arriba; en la lista, una suelta (2), un grupo desplegado
    /// (3 y 4), uno plegado (5 y 6) y la fila de nueva pestaña.
    fn zonas() -> Zonas {
        let celda = |x: f32| Rect::from_min_size(pos2(x, 10.0), vec2(55.0, 34.0));
        let cabecera = |grupo, primera, tras_ultima, plegado| Pieza::Cabecera {
            grupo,
            primera,
            tras_ultima,
            plegado,
        };
        let en_grupo = |indice| Pieza::Fila {
            indice,
            grupo: Some(1),
        };
        Zonas {
            columna: Rect::from_min_max(pos2(0.0, 0.0), pos2(248.0, 600.0)),
            rejilla: Some(Rect::from_min_max(pos2(8.0, 10.0), pos2(240.0, 44.0))),
            rejilla_vertical: false,
            lista: Rect::from_min_max(pos2(8.0, 60.0), pos2(240.0, 500.0)),
            piezas: vec![
                (celda(8.0), Pieza::Fijada(0)),
                (celda(67.0), Pieza::Fijada(1)),
                (
                    fila(60.0),
                    Pieza::Fila {
                        indice: 2,
                        grupo: None,
                    },
                ),
                (fila(100.0), cabecera(1, 3, 5, false)),
                (fila(136.0), en_grupo(3)),
                (fila(172.0), en_grupo(4)),
                (fila(212.0), cabecera(2, 5, 7, true)),
                (fila(252.0), Pieza::Final),
            ],
            grupos: Vec::new(),
            pestanas: 7,
            fijadas: 2,
        }
    }

    fn en(x: f32, y: f32) -> Option<(usize, Option<u32>, bool)> {
        destino_en(pos2(x, y), &zonas(), true).map(|(d, _)| (d.indice, d.grupo, d.fijada))
    }

    #[test]
    fn cada_mitad_de_una_fila_es_antes_o_despues_en_su_grupo() {
        assert_eq!(en(100.0, 65.0), Some((2, None, false)));
        assert_eq!(en(100.0, 90.0), Some((3, None, false)));
        assert_eq!(en(100.0, 140.0), Some((3, Some(1), false)));
        assert_eq!(en(100.0, 200.0), Some((5, Some(1), false)));
    }

    #[test]
    fn la_cabecera_mete_en_el_grupo_salvo_por_arriba() {
        assert_eq!(en(100.0, 104.0), Some((3, None, false)));
        assert_eq!(en(100.0, 125.0), Some((3, Some(1), false)));
        // Plegado, al final del grupo y sin línea.
        let (destino, linea) = destino_en(pos2(100.0, 235.0), &zonas(), true).unwrap();
        assert_eq!((destino.indice, destino.grupo), (7, Some(2)));
        assert_eq!(linea, None);
        assert_eq!(en(100.0, 215.0), Some((5, None, false)));
    }

    #[test]
    fn por_debajo_de_todo_es_el_final_sin_grupo() {
        assert_eq!(en(100.0, 260.0), Some((7, None, false)));
        assert_eq!(en(100.0, 480.0), Some((7, None, false)));
    }

    #[test]
    fn la_rejilla_fija_a_un_lado_u_otro_de_la_celda() {
        assert_eq!(en(20.0, 20.0), Some((0, None, true)));
        assert_eq!(en(55.0, 20.0), Some((1, None, true)));
        assert_eq!(en(200.0, 20.0), Some((2, None, true)));
        // Las privadas no.
        assert!(destino_en(pos2(20.0, 20.0), &zonas(), false).is_none());
    }

    #[test]
    fn fuera_de_la_columna_o_de_las_zonas_no_se_suelta() {
        for (x, y) in [(300.0, 90.0), (100.0, -5.0), (100.0, 550.0), (100.0, 52.0)] {
            assert_eq!(en(x, y), None, "{x},{y}");
        }
    }

    #[test]
    fn cerca_de_los_bordes_la_lista_se_desplaza() {
        let lista = zonas().lista;
        assert!(desplazamiento(pos2(100.0, 65.0), lista) > 0.0);
        assert!(desplazamiento(pos2(100.0, 495.0), lista) < 0.0);
        assert_eq!(desplazamiento(pos2(100.0, 250.0), lista), 0.0);
        assert_eq!(desplazamiento(pos2(400.0, 65.0), lista), 0.0);
    }
}
