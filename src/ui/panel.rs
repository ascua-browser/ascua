//! Paneles de la columna (menú, descargas, historial y marcadores) y las piezas
//! que comparten: cabecera, lista desplazable, filas y botones.
//!
//! Aquí no hay emergentes ni globos de egui: se saldrían de la columna y la
//! ventana nativa de la página los taparía.

use std::sync::atomic::Ordering;

use eframe::egui;
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, pos2, vec2};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::app::{Action, AscuaApp};
use crate::i18n::{Texto, t};
use crate::ui::dibujo;
use crate::ui::disposicion;
use crate::ui::theme::{
    BARRA_LISTA, BOTON_FONDO, BOTON_PANEL_BORDE, BOTON_PANEL_ENCIMA, ICON_CLOSE, INK,
    PESTANA_ENCIMA, TEXT_SOFT, peso_negrita,
};

pub(crate) const ALTO_CABECERA: f32 = 34.0;
const ALTO_DEGRADADO: f32 = 46.0;

/// El panel que la columna enseña en lugar de la lista de pestañas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PanelLateral {
    Menu,
    Descargas,
    Historial,
    Marcadores,
}

impl AscuaApp {
    pub(crate) fn panel_lateral(&self) -> Option<PanelLateral> {
        if self.show_menu {
            Some(PanelLateral::Menu)
        } else if self.show_downloads {
            Some(PanelLateral::Descargas)
        } else if self.show_history {
            Some(PanelLateral::Historial)
        } else if self.show_bookmarks {
            Some(PanelLateral::Marcadores)
        } else {
            None
        }
    }

    /// Menú de pestaña o de grupo, o nombre de grupo: también van en la columna.
    pub(crate) fn hay_contextual(&self) -> bool {
        self.tab_menu.is_some() || self.group_menu.is_some() || self.editing_group.is_some()
    }

    /// Lo abierto ahora, tal como lo necesita la disposición.
    pub(crate) fn estado_disposicion(&self) -> disposicion::Estado {
        disposicion::Estado {
            panel: self.panel_lateral().is_some(),
            sustituye_pagina: self.show_settings
                || self.show_site_info
                || self.paleta.abierta
                || self.panel.eligiendo.is_some(),
            // Buscar desde la columna plegada la despliega, como un menú.
            contextual: self.hay_contextual() || self.filtro.desplegar,
            lista: self.lista_abierta,
            // A pantalla completa, la página se queda el hueco.
            asistente: self.tabs.panel_abierto
                && !self
                    .tabs
                    .active_tab()
                    .is_some_and(|t| t.pantalla_completa.load(Ordering::Relaxed)),
        }
    }

    /// El teclado puede seguir en el WebView: traerlo a la interfaz.
    pub(crate) fn foco_propio(&self) {
        if let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    /// Dibuja el panel abierto llenando `zona`.
    pub(crate) fn draw_side_panel(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        panel: PanelLateral,
        pending: &mut Vec<Action>,
    ) {
        let interior = Rect::from_min_max(
            pos2(zona.left() + 6.0, zona.top() + 6.0),
            pos2(zona.right() - 6.0, zona.bottom() - 4.0),
        );
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(interior)
                .id_salt(("panel", panel as u8))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        hijo.set_clip_rect(zona.intersect(ui.clip_rect()));
        hijo.spacing_mut().item_spacing = vec2(6.0, 0.0);
        match panel {
            PanelLateral::Menu => self.panel_menu(&mut hijo, pending),
            PanelLateral::Descargas => self.panel_downloads(&mut hijo),
            PanelLateral::Historial => self.panel_history(&mut hijo, pending),
            PanelLateral::Marcadores => self.panel_bookmarks(&mut hijo, pending),
        }
    }

    /// Título y ✕. Devuelve true si se pide cerrar.
    pub(crate) fn cabecera_panel(&mut self, ui: &mut egui::Ui, titulo: &str) -> bool {
        let ancho = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_CABECERA), Sense::hover());
        let y = rect.center().y - 8.0;
        let galera = dibujo::linea(
            ui.painter(),
            titulo,
            peso_negrita(),
            19.0,
            INK,
            ancho - 32.0,
        );
        dibujo::a_la_izquierda(ui.painter(), rect.left(), y, galera, INK);
        let caja = Rect::from_center_size(pos2(rect.right() - 11.0, y), vec2(24.0, 24.0));
        let cerrar = self.boton_icono(ui, caja, "cerrar-panel", ICON_CLOSE, 9.0, Texto::Cerrar);
        ui.add_space(6.0);
        cerrar
    }

    /// Botón solo de icono, con la ayuda en la barra de direcciones.
    pub(crate) fn boton_icono(
        &mut self,
        ui: &mut egui::Ui,
        caja: Rect,
        id: impl egui::AsIdSalt,
        glifo: char,
        tamano: f32,
        ayuda: Texto,
    ) -> bool {
        let resp = ui.interact(caja, ui.id().with(id), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(ayuda)));
        let mut color = TEXT_SOFT;
        if resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(caja, 6.0, BOTON_PANEL_ENCIMA);
            color = INK;
        }
        if resp.hovered() {
            self.hover_hint = t(ayuda).to_owned();
        }
        dibujo::glifo(
            ui.painter(),
            self.icons_loaded,
            caja.center(),
            glifo,
            tamano,
            color,
        );
        resp.clicked()
    }
}

/// Lista con la barra fina y el degradado de abajo, como la de pestañas.
pub(crate) fn desplazable(
    ui: &mut egui::Ui,
    zona: Rect,
    salt: impl egui::AsIdSalt,
    fondo: Color32,
    contenido: impl FnOnce(&mut egui::Ui),
) {
    desplazable_con_rueda(ui, zona, salt, fondo, true, contenido);
}

/// `desplazable` que, con `rueda` a falso, se queda donde está.
pub(crate) fn desplazable_con_rueda(
    ui: &mut egui::Ui,
    zona: Rect,
    salt: impl egui::AsIdSalt,
    fondo: Color32,
    rueda: bool,
    contenido: impl FnOnce(&mut egui::Ui),
) {
    let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(zona));
    hijo.set_clip_rect(zona.expand2(vec2(1.0, 0.0)).intersect(ui.clip_rect()));
    let salida = egui::ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .scroll_source(if rueda {
            egui::scroll_area::ScrollSource::MOUSE_WHEEL
        } else {
            egui::scroll_area::ScrollSource::NONE
        })
        .show(&mut hijo, contenido);

    let sobra = salida.content_size.y - salida.inner_rect.height();
    if sobra <= 0.5 {
        return;
    }
    let caja = salida.inner_rect;
    let desplazado = salida.state.offset.y;
    if sobra - desplazado > 0.5 {
        let velo = Rect::from_min_max(
            pos2(caja.left(), caja.bottom() - ALTO_DEGRADADO),
            caja.right_bottom(),
        );
        dibujo::degradado(
            ui.painter(),
            velo,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(fondo.r(), fondo.g(), fondo.b(), 0),
            fondo,
            true,
        );
    }
    let alto = (caja.height() * caja.height() / salida.content_size.y).max(24.0);
    let arriba = caja.top() + (caja.height() - alto) * (desplazado / sobra).clamp(0.0, 1.0);
    let barra = Rect::from_min_size(pos2(caja.right() + 3.0, arriba), vec2(3.0, alto));
    ui.painter().rect_filled(barra, 1.5, BARRA_LISTA);
}

/// Lo que queda de `ui` por debajo del cursor.
pub(crate) fn resto(ui: &egui::Ui) -> Rect {
    let r = ui.available_rect_before_wrap();
    Rect::from_min_max(r.min, pos2(r.right(), r.bottom().max(r.top())))
}

/// Fila clicable de `alto`, con fondo al pasar el ratón o con el foco.
pub(crate) fn fila_clicable(
    ui: &mut egui::Ui,
    alto: f32,
    id: impl egui::AsIdSalt,
    nombre: &str,
    encima: Color32,
) -> (Rect, egui::Response) {
    let ancho = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(ancho, alto), Sense::hover());
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, nombre));
    if ui.rect_contains_pointer(rect) || resp.has_focus() {
        ui.painter().rect_filled(rect, 8.0, encima);
    }
    (rect, resp)
}

/// Fila de acción con texto a la izquierda y color propio (menús contextuales).
pub(crate) fn fila_accion(ui: &mut egui::Ui, texto: &str, color: Color32) -> bool {
    let (rect, resp) = fila_clicable(ui, 32.0, texto, texto, PESTANA_ENCIMA);
    let galera = dibujo::linea(
        ui.painter(),
        texto,
        egui::FontFamily::Proportional,
        13.0,
        color,
        rect.width() - 20.0,
    );
    dibujo::a_la_izquierda(
        ui.painter(),
        rect.left() + 10.0,
        rect.center().y,
        galera,
        color,
    );
    resp.clicked()
}

/// Botón con contorno de los paneles y las bandas.
pub(crate) fn boton(ui: &mut egui::Ui, activo: bool, texto: &str, pequeno: bool) -> egui::Response {
    let (margen, tamano) = if pequeno {
        (vec2(8.0, 3.0), 11.5)
    } else {
        (vec2(11.0, 5.0), 12.5)
    };
    // Se toca el estilo y se repone, sin `ui.scope`: dentro de un ui hijo la
    // fila no pasaría los botones que no caben a la siguiente.
    let antes = ui.style().clone();
    ui.spacing_mut().button_padding = margen;
    ui.spacing_mut().interact_size.y = 0.0;
    estilo_botones(ui);
    // Entero: si no cabe en la fila, pasa a la siguiente.
    let resp = ui.add_enabled(
        activo,
        egui::Button::new(egui::RichText::new(texto).size(tamano))
            .wrap_mode(egui::TextWrapMode::Extend),
    );
    ui.set_style(antes);
    resp
}

pub(crate) fn estilo_botones(ui: &mut egui::Ui) {
    let w = &mut ui.visuals_mut().widgets;
    for (estado, fondo) in [
        (&mut w.noninteractive, BOTON_FONDO),
        (&mut w.inactive, BOTON_FONDO),
        (&mut w.hovered, BOTON_PANEL_ENCIMA),
        (&mut w.active, BOTON_PANEL_ENCIMA),
    ] {
        estado.weak_bg_fill = fondo;
        estado.bg_fill = fondo;
        estado.bg_stroke = Stroke::new(1.0, BOTON_PANEL_BORDE);
        estado.corner_radius = 7.into();
        estado.expansion = 0.0;
    }
}
