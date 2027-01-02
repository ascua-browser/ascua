//! Lo que sustituye a la página (ajustes, paleta e información del sitio) y el
//! abrir y cerrar de paneles.

use eframe::egui;
use egui::{CornerRadius, Rect, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::i18n::{Texto, t};
use crate::motor::PermisoRecordado;
use crate::ui::panel::boton;
use crate::ui::theme::{
    AJUSTES_FONDO, AJUSTES_LINEA, AJUSTES_TARJETA, BRAND_HOT, FONDO, TEXT_PRIVATE, TEXT_SOFT, VERDE,
};
use crate::util::short_host;

/// Radio de la esquina superior izquierda, el de la máscara de la página.
const RADIO_PAGINA: u8 = 10;
const ANCHO_INFO: f32 = 640.0;

impl AscuaApp {
    /// Ajustes, paleta o información del sitio llenando el área de la página,
    /// con el WebView oculto.
    pub(crate) fn draw_overlay(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let area = ui.available_rect_before_wrap();
        let esquina = CornerRadius {
            nw: RADIO_PAGINA,
            ..Default::default()
        };
        ui.painter().rect_filled(area, 0.0, FONDO);
        ui.painter().rect_filled(area, esquina, AJUSTES_FONDO);
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .id_salt("sustituye-pagina")
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        hijo.set_clip_rect(area.intersect(ui.clip_rect()));
        if self.paleta.abierta {
            self.overlay_palette(&mut hijo, area, pending);
        } else if self.show_settings {
            self.overlay_settings(&mut hijo, area);
        } else if self.show_site_info {
            self.tarjeta_info(&mut hijo, area);
        } else if self.panel.eligiendo.is_some() {
            self.overlay_elegir_asistente(&mut hijo, area, pending);
        }
        // Cerrar con Escape.
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_overlays();
        }
    }

    fn tarjeta_info(&mut self, ui: &mut egui::Ui, area: Rect) {
        let ancho = (area.width() - 32.0).clamp(0.0, ANCHO_INFO);
        let caja = Rect::from_min_size(
            pos2(area.center().x - ancho / 2.0, area.top() + 24.0),
            vec2(ancho, (area.height() - 40.0).max(0.0)),
        );
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(caja));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut hijo, |ui| {
                egui::Frame::new()
                    .fill(AJUSTES_TARJETA)
                    .stroke(egui::Stroke::new(1.0, AJUSTES_LINEA))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.overlay_site_info(ui);
                    });
            });
    }

    /// Cierra cualquier panel o menú abierto: nunca hay dos a la vez.
    pub(crate) fn close_overlays(&mut self) {
        self.tab_menu = None;
        self.group_menu = None;
        self.editing_group = None;
        self.adding_folder = false;
        self.editing_folder = None;
        self.moviendo_marcador = None;
        self.close_suggestions();
        self.show_menu = false;
        self.show_history = false;
        self.show_bookmarks = false;
        self.show_site_info = false;
        self.show_settings = false;
        self.show_downloads = false;
        self.paleta.abierta = false;
        self.lista_abierta = false;
        self.panel.eligiendo = None;
    }

    pub(crate) fn toggle_menu(&mut self) {
        let abrir = !self.show_menu;
        self.close_overlays();
        self.show_menu = abrir;
        if abrir {
            self.foco_propio();
        }
    }

    /// Abre o cierra la lista de pestañas de la ventana estrecha.
    pub(crate) fn toggle_tab_list(&mut self) {
        // Con un panel o un menú encima, el botón vuelve a la lista.
        let abrir = !self.lista_abierta || self.panel_lateral().is_some() || self.hay_contextual();
        self.close_overlays();
        self.lista_abierta = abrir;
        self.scroll_to_active = abrir;
    }

    /// Panel de información del sitio (candado): seguridad + permisos + cookies.
    fn overlay_site_info(&mut self, ui: &mut egui::Ui) {
        if self.cabecera_panel(ui, t(Texto::InformacionDelSitio)) {
            self.show_site_info = false;
        }
        let (url, is_private) = self
            .tabs
            .active_tab()
            .map(|t| (t.url.clone(), t.private))
            .unwrap_or_default();
        let host = short_host(&url);
        ui.label(egui::RichText::new(&host).size(18.0).strong());
        ui.add_space(10.0);

        // Estado de seguridad.
        if is_private {
            ui.label(
                egui::RichText::new(format!("🕶  {}", t(Texto::NavegacionPrivada)))
                    .color(TEXT_PRIVATE)
                    .size(14.0),
            );
        } else if url.starts_with("https://") {
            ui.label(
                egui::RichText::new(format!("🔒  {}", t(Texto::ConexionSegura)))
                    .color(VERDE)
                    .size(14.0),
            );
        } else if url.starts_with("http://") {
            ui.label(
                egui::RichText::new(format!("⚠  {}", t(Texto::ConexionNoSegura)))
                    .color(BRAND_HOT)
                    .size(14.0),
            );
            ui.label(
                egui::RichText::new(t(Texto::AvisoNoSegura))
                    .weak()
                    .size(12.5),
            );
        } else {
            ui.label(
                egui::RichText::new(t(Texto::PaginaInterna))
                    .weak()
                    .size(14.0),
            );
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(10.0);

        // Permisos del sitio.
        ui.label(egui::RichText::new(t(Texto::Permisos)).strong().size(15.0));
        ui.add_space(4.0);
        let perms = self
            .motor
            .as_ref()
            .map(|m| m.permisos_recordados(&host))
            .unwrap_or_default();
        if perms.is_empty() {
            nota(ui, t(Texto::SinPermisos));
        } else {
            for PermisoRecordado {
                clave,
                permiso,
                permitido: allow,
            } in &perms
            {
                ui.horizontal(|ui| {
                    let nombre = t(permiso.nombre());
                    ui.label(egui::RichText::new(nombre).size(14.0));
                    let state = t(if *allow {
                        Texto::Permitido
                    } else {
                        Texto::Bloqueado
                    });
                    let col = if *allow { VERDE } else { BRAND_HOT };
                    ui.label(egui::RichText::new(state).color(col).size(13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if boton(ui, true, t(Texto::Restablecer), true).clicked()
                            && let Some(motor) = &self.motor
                        {
                            motor.olvidar_permiso(&host, *clave);
                        }
                        let (lbl, to) = if *allow {
                            (t(Texto::Bloquear), false)
                        } else {
                            (t(Texto::Permitir), true)
                        };
                        if boton(ui, true, lbl, true).clicked()
                            && let Some(motor) = &self.motor
                        {
                            motor.recordar_permiso(&host, *clave, to);
                        }
                    });
                });
            }
        }

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(10.0);

        // Cookies y datos.
        ui.label(
            egui::RichText::new(t(Texto::CookiesYDatos))
                .strong()
                .size(15.0),
        );
        ui.add_space(4.0);
        if url.starts_with("http") {
            if boton(ui, true, t(Texto::BorrarCookies), false).clicked()
                && let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref())
            {
                vista.borrar_cookies(&url);
            }
            ui.add_space(4.0);
            nota(ui, t(Texto::SeEliminaranCookies));
        } else {
            nota(ui, t(Texto::SinDatos));
        }
    }
}

fn nota(ui: &mut egui::Ui, texto: &str) {
    ui.label(egui::RichText::new(texto).size(12.5).color(TEXT_SOFT));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abrir_un_panel_cierra_el_menu_y_los_demas() {
        let mut app = AscuaApp {
            show_menu: true,
            show_site_info: true,
            tab_menu: Some(0),
            ..Default::default()
        };
        app.toggle_history();
        assert!(app.show_history && !app.show_menu && !app.show_site_info);
        assert_eq!(app.tab_menu, None);
        app.toggle_bookmarks();
        assert!(app.show_bookmarks && !app.show_history);
        app.toggle_bookmarks();
        assert!(!app.show_bookmarks);
    }
}
