//! Buscador de pestañas de la columna: el campo de arriba, qué pestañas
//! coinciden y cómo se elige una con el teclado.

use eframe::egui;
use egui::{Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::fuzzy::contiene;
use crate::i18n::{self, Idioma, Texto, t};
use crate::motor;
use crate::tabs::Tab;
use crate::ui::dibujo;
use crate::ui::disposicion::{UMBRAL_OCULTA, UMBRAL_PLEGADA};
use crate::ui::theme::{
    BRASA, BUSCADOR_BORDE, BUSCADOR_FONDO, ICON_CLOSE, ICON_SEARCH, INK, TEXT_DORMANT, TEXT_SOFT,
};

pub(crate) const ALTO_BUSCADOR: f32 = 30.0;
/// Entre el campo y lo que va debajo.
pub(crate) const HUECO_BUSCADOR: f32 = 8.0;
const ATAJO: &str = "Ctrl+Shift+A";

#[derive(Default)]
pub(crate) struct Buscador {
    pub(crate) texto: String,
    /// Posición de la elegida dentro de las coincidencias.
    pub(crate) seleccion: usize,
    /// En el próximo cuadro: poner el foco en el campo.
    pub(crate) enfocar: bool,
    /// El campo tenía el foco en el último cuadro.
    pub(crate) con_foco: bool,
    /// La columna plegada se despliega mientras se busca.
    pub(crate) desplegar: bool,
    pub(crate) llevar_a_la_seleccion: bool,
}

impl Buscador {
    /// Si la lista tiene que enseñar solo coincidencias.
    pub(crate) fn filtrando(&self) -> bool {
        !self.texto.trim().is_empty()
    }

    /// Deja de buscar: sin texto y con la columna como estaba.
    pub(crate) fn terminar(&mut self) {
        *self = Self::default();
    }
}

/// Si una pestaña con ese título y esa dirección responde a la consulta, sin
/// distinguir mayúsculas ni tildes. Una consulta en blanco vale para todas.
pub(crate) fn coincide(consulta: &str, titulo: &str, url: &str) -> bool {
    let consulta = consulta.trim();
    contiene(consulta, titulo) || contiene(consulta, url)
}

/// Índices, en el orden de la columna, de las pestañas que coinciden. Entran
/// todas: fijadas, suspendidas, privadas y las de grupos plegados.
pub(crate) fn coincidencias(tabs: &[Tab], consulta: &str, idioma: Idioma) -> Vec<usize> {
    tabs.iter()
        .enumerate()
        .filter(|(_, t)| {
            // La dirección de las páginas internas no se ve en ningún sitio.
            let interna = t.url == motor::NEWTAB_URL || t.url == motor::PRIVATE_NEWTAB_URL;
            let url = if interna { "" } else { &t.url };
            coincide(consulta, t.titulo_visible(idioma), url)
        })
        .map(|(i, _)| i)
        .collect()
}

/// La elegida tras una flecha, dando la vuelta.
pub(crate) fn mover_seleccion(actual: usize, cuantas: usize, abajo: bool) -> usize {
    if cuantas == 0 {
        return 0;
    }
    let actual = actual.min(cuantas - 1);
    if abajo {
        (actual + 1) % cuantas
    } else {
        (actual + cuantas - 1) % cuantas
    }
}

pub(crate) fn id_buscador() -> egui::Id {
    egui::Id::new("buscador-pestanas")
}

impl AscuaApp {
    /// Lleva el teclado al buscador, enseñando la columna si no se ve el campo.
    pub(crate) fn buscar_pestanas(&mut self) {
        self.close_overlays();
        if self.ancho_ventana > 0.0 && self.ancho_ventana < UMBRAL_OCULTA {
            self.lista_abierta = true;
        } else {
            self.filtro.desplegar = self.columna_plegada() || self.ancho_ventana < UMBRAL_PLEGADA;
        }
        self.filtro.enfocar = true;
        // Si el foco estaba en la página, el teclado sigue en el WebView.
        self.foco_propio();
    }

    /// El campo, arriba de `zona`. Devuelve lo que queda para las pestañas.
    /// `inerte`: se pinta pero no responde (hay un menú encima).
    pub(crate) fn draw_search(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        inerte: bool,
        pending: &mut Vec<Action>,
    ) -> Rect {
        let caja = Rect::from_min_size(zona.min, vec2(zona.width(), ALTO_BUSCADOR));
        let id = id_buscador();
        let tenia_foco = std::mem::take(&mut self.filtro.con_foco);
        if !inerte {
            self.teclas_del_buscador(ui, tenia_foco, pending);
        }
        // Clic en cualquier hueco de la caja: a escribir. Va debajo de lo demás.
        if !inerte
            && ui
                .interact(caja, ui.id().with("caja-buscador"), Sense::click())
                .clicked()
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let fondo = ui.painter().add(egui::Shape::Noop);
        let y = caja.center().y;
        dibujo::glifo(
            ui.painter(),
            self.icons_loaded,
            pos2(caja.left() + 16.0, y),
            ICON_SEARCH,
            12.0,
            TEXT_SOFT,
        );

        let con_texto = !self.filtro.texto.is_empty();
        let mut derecha = caja.right() - 9.0;
        if con_texto {
            let aspa = Rect::from_center_size(pos2(caja.right() - 15.0, y), vec2(20.0, 20.0));
            derecha = aspa.left() - 4.0;
            let sentido = if inerte {
                Sense::hover()
            } else {
                Sense::click()
            };
            let resp = ui.interact(aspa, ui.id().with("borrar-busqueda"), sentido);
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::BorrarBusqueda))
            });
            let mut color = TEXT_SOFT;
            if resp.hovered() && !inerte {
                self.hover_hint = t(Texto::BorrarBusqueda).to_owned();
                color = INK;
            }
            dibujo::glifo(
                ui.painter(),
                self.icons_loaded,
                aspa.center(),
                ICON_CLOSE,
                8.0,
                color,
            );
            if resp.clicked() {
                self.filtro.texto.clear();
                ui.memory_mut(|m| m.request_focus(id));
            }
        }

        let mut izquierda = caja.left() + 31.0;
        if !con_texto {
            // La pista y, si sobra sitio, el atajo a la derecha.
            let atajo = ui.painter().layout_no_wrap(
                ATAJO.to_owned(),
                egui::FontId::monospace(10.0),
                TEXT_DORMANT,
            );
            let pista = dibujo::linea(
                ui.painter(),
                t(Texto::BuscarPestanas),
                egui::FontFamily::Proportional,
                12.5,
                TEXT_SOFT,
                derecha - izquierda,
            );
            let x_atajo = derecha - atajo.size().x;
            if izquierda + pista.size().x + 8.0 <= x_atajo {
                dibujo::a_la_izquierda(ui.painter(), x_atajo, y, atajo, TEXT_DORMANT);
            }
            dibujo::a_la_izquierda(ui.painter(), izquierda, y, pista, TEXT_SOFT);
        }
        izquierda = izquierda.min(derecha);
        let campo = Rect::from_min_max(pos2(izquierda, y - 9.0), pos2(derecha, y + 9.0));
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(campo));
        let resp = hijo.add(
            egui::TextEdit::singleline(&mut self.filtro.texto)
                .id(id)
                .interactive(!inerte)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .desired_width(campo.width())
                .text_color(INK)
                .font(egui::FontId::proportional(13.0)),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, t(Texto::BuscarPestanas))
        });
        if resp.changed() {
            self.filtro.seleccion = 0;
            self.filtro.llevar_a_la_seleccion = true;
        }
        if std::mem::take(&mut self.filtro.enfocar) {
            resp.request_focus();
        }
        self.filtro.con_foco = resp.has_focus();
        // Se desplegó solo para buscar: sin texto ni foco, ya no hace falta.
        if self.filtro.desplegar && !self.filtro.con_foco && self.filtro.texto.is_empty() {
            self.filtro.desplegar = false;
            ui.ctx().request_repaint();
        }
        let borde = if self.filtro.con_foco {
            BRASA
        } else {
            BUSCADOR_BORDE
        };
        ui.painter().set(
            fondo,
            egui::epaint::RectShape::new(
                caja,
                9.0,
                BUSCADOR_FONDO,
                Stroke::new(1.0, borde),
                StrokeKind::Inside,
            ),
        );
        zona.with_min_y((caja.bottom() + HUECO_BUSCADOR).min(zona.bottom()))
    }

    /// Flechas, Enter y Esc. Antes de dibujar el campo, para que no se quede él
    /// con las teclas.
    fn teclas_del_buscador(
        &mut self,
        ui: &mut egui::Ui,
        tenia_foco: bool,
        pending: &mut Vec<Action>,
    ) {
        // egui quita el foco con Esc antes de empezar el cuadro: vale el del
        // anterior.
        if tenia_foco && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.filtro.terminar();
            ui.memory_mut(|m| m.surrender_focus(id_buscador()));
            pending.push(Action::FocusPage);
            return;
        }
        if !ui.memory(|m| m.has_focus(id_buscador())) || !self.filtro.filtrando() {
            return;
        }
        let (abajo, arriba, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        if !(abajo || arriba || enter) {
            return;
        }
        let halladas = coincidencias(&self.tabs.tabs, &self.filtro.texto, i18n::idioma());
        if abajo || arriba {
            self.filtro.seleccion = mover_seleccion(self.filtro.seleccion, halladas.len(), abajo);
            self.filtro.llevar_a_la_seleccion = true;
        }
        if enter {
            let elegida = halladas.get(self.filtro.seleccion.min(halladas.len().saturating_sub(1)));
            if let Some(&i) = elegida {
                self.filtro.terminar();
                ui.memory_mut(|m| m.surrender_focus(id_buscador()));
                pending.push(Action::ActivateTab(i));
                pending.push(Action::FocusPage);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincide_por_titulo_o_por_direccion_sin_mayusculas_ni_tildes() {
        let url = "https://docs.ejemplo.com/guia-de-WebView2";
        for consulta in [
            "guía",
            "GUIA",
            "rendimiento",
            "webview2",
            "ejemplo.com",
            "  ",
        ] {
            assert!(coincide(consulta, "Guía de rendimiento", url), "{consulta}");
        }
        assert!(!coincide("servo", "Guía de rendimiento", url));
        assert!(!coincide("ano", "Un año", ""));
    }

    #[test]
    fn las_coincidencias_incluyen_fijadas_grupos_plegados_y_suspendidas() {
        let mut tabs: Vec<Tab> = [
            ("https://a.es/rust", "Uno"),
            ("https://b.es/", "Rust dos"),
            ("https://c.es/", "Tres"),
            ("https://d.es/", "RÚST cuatro"),
        ]
        .iter()
        .map(|(u, t)| Tab::restored(u, t))
        .collect();
        tabs[0].pinned = true;
        tabs[1].group = Some(0);
        tabs[3].suspended = true;
        assert_eq!(coincidencias(&tabs, "rust", Idioma::Es), [0, 1, 3]);
        assert!(coincidencias(&tabs, "nada", Idioma::Es).is_empty());
    }

    #[test]
    fn la_pagina_interna_se_busca_por_su_titulo_visible_no_por_su_direccion() {
        let tabs = [Tab::restored(motor::NEWTAB_URL, "")];
        assert_eq!(coincidencias(&tabs, "nueva", Idioma::Es), [0]);
        assert!(coincidencias(&tabs, "ascua", Idioma::Es).is_empty());
    }

    #[test]
    fn las_flechas_dan_la_vuelta() {
        assert_eq!(mover_seleccion(0, 3, true), 1);
        assert_eq!(mover_seleccion(2, 3, true), 0);
        assert_eq!(mover_seleccion(0, 3, false), 2);
        // La lista ha menguado desde que se eligió.
        assert_eq!(mover_seleccion(9, 3, false), 1);
        assert_eq!(mover_seleccion(0, 0, true), 0);
    }
}
