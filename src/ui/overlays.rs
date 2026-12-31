use eframe::egui;

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::motor::PermisoRecordado;
use crate::storage;
use crate::ui::palette::ANCHO_PALETA;
use crate::ui::theme::{
    BRAND_ACCENT, BRAND_HOT, SURFACE_OVERLAY, SURFACE_RAISED, TEXT_PRIVATE, TEXT_SOFT,
    field_outline,
};
use crate::util::{short_host, suspended_summary};

impl AscuaApp {
    /// Dibuja el overlay a pantalla completa (menú / historial / marcadores) en el
    /// flujo, llenando el área de contenido, con el WebView oculto.
    pub(crate) fn draw_overlay(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let bg = SURFACE_OVERLAY;
        let avail = ui.available_size();
        egui::Frame::new()
            .fill(bg)
            .inner_margin(egui::Margin::symmetric(0, 18))
            .show(ui, |ui| {
                ui.set_min_size(avail);
                // Columna centrada con ancho máximo (look de "página").
                let maxw = if self.paleta.abierta {
                    ANCHO_PALETA
                } else {
                    880.0
                };
                let colw = avail.x.min(maxw);
                ui.vertical_centered(|ui| {
                    ui.allocate_ui(egui::vec2(colw, avail.y - 36.0), |ui| {
                        if self.paleta.abierta {
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                self.overlay_palette(ui, pending);
                            });
                        } else if self.show_menu {
                            self.overlay_menu(ui, pending);
                        } else if self.show_history {
                            self.overlay_history(ui, pending);
                        } else if self.show_bookmarks {
                            self.overlay_bookmarks(ui, pending);
                        } else if self.show_site_info {
                            // La columna centra; este panel se lee alineado a la
                            // izquierda, como historial y marcadores.
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                self.overlay_site_info(ui, pending);
                            });
                        } else if self.show_settings {
                            self.overlay_settings(ui);
                        } else if self.show_downloads {
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                self.overlay_downloads(ui);
                            });
                        }
                    });
                });
            });
        // Cerrar con Escape.
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_overlays();
        }
    }

    /// Cierra cualquier panel o menú abierto: nunca hay dos a la vez.
    pub(crate) fn close_overlays(&mut self) {
        self.tab_menu = None;
        self.group_menu = None;
        self.close_suggestions();
        self.show_menu = false;
        self.show_history = false;
        self.show_bookmarks = false;
        self.show_site_info = false;
        self.show_settings = false;
        self.show_downloads = false;
        self.paleta.abierta = false;
        self.lista_abierta = false;
    }

    pub(crate) fn toggle_menu(&mut self) {
        let abrir = !self.show_menu;
        self.close_overlays();
        self.show_menu = abrir;
    }

    /// Abre o cierra la lista de pestañas de la ventana estrecha.
    pub(crate) fn toggle_tab_list(&mut self) {
        let abrir = !self.lista_abierta;
        self.close_overlays();
        self.lista_abierta = abrir;
        self.scroll_to_active = abrir;
    }

    /// Panel de información del sitio (candado): seguridad + permisos + cookies.
    fn overlay_site_info(&mut self, ui: &mut egui::Ui, _pending: &mut [Action]) {
        if Self::overlay_header(ui, t(Texto::InformacionDelSitio)) {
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
                    .color(egui::Color32::from_rgb(0x9e, 0xce, 0x6a))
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
            ui.weak(t(Texto::SinPermisos));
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
                    let col = if *allow {
                        egui::Color32::from_rgb(0x9e, 0xce, 0x6a)
                    } else {
                        BRAND_HOT
                    };
                    ui.label(egui::RichText::new(state).color(col).size(13.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(t(Texto::Restablecer)).clicked()
                            && let Some(motor) = &self.motor
                        {
                            motor.olvidar_permiso(&host, *clave);
                        }
                        let (lbl, to) = if *allow {
                            (t(Texto::Bloquear), false)
                        } else {
                            (t(Texto::Permitir), true)
                        };
                        if ui.small_button(lbl).clicked()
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
            if ui
                .button(format!("🗑  {}", t(Texto::BorrarCookies)))
                .clicked()
                && let Some(vista) = self.tabs.active_tab().and_then(|t| t.live.as_ref())
            {
                vista.borrar_cookies(&url);
            }
            ui.add_space(4.0);
            ui.weak(t(Texto::SeEliminaranCookies));
        } else {
            ui.weak(t(Texto::SinDatos));
        }
    }

    /// Cabecera de un overlay: título grande + botón cerrar. Devuelve true si se cerró.
    pub(crate) fn overlay_header(ui: &mut egui::Ui, title: &str) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new(title).size(26.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(egui::RichText::new("✕").size(16.0)).frame(false))
                    .clicked()
                {
                    close = true;
                }
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(10.0);
        close
    }

    fn overlay_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if Self::overlay_header(ui, t(Texto::Menu)) {
            self.show_menu = false;
        }
        let item = |ui: &mut egui::Ui, icon: &str, texto: Texto| -> bool {
            let label = format!("{icon}   {}", t(texto));
            ui.add_sized(
                [ui.available_width(), 40.0],
                egui::Button::new(egui::RichText::new(label).size(15.0)).fill(SURFACE_RAISED),
            )
            .clicked()
        };
        if let Some(version) = self.actualizador.estado().version_lista() {
            let label = i18n::reiniciar_para_actualizar(i18n::idioma(), version);
            let boton = egui::Button::new(
                egui::RichText::new(format!("↻   {label}"))
                    .size(15.0)
                    .color(BRAND_ACCENT),
            )
            .fill(SURFACE_RAISED);
            if ui.add_sized([ui.available_width(), 40.0], boton).clicked() {
                self.reiniciar_para_actualizar(ui.ctx());
            }
            ui.add_space(8.0);
        }
        if item(ui, "⌨", Texto::Comandos) {
            self.open_palette();
        }
        ui.add_space(8.0);
        if item(ui, "+", Texto::NuevaPestana) {
            pending.push(Action::NewTab);
            self.show_menu = false;
        }
        if item(ui, "🕶", Texto::NuevaPrivada) {
            pending.push(Action::NewPrivateTab);
            self.show_menu = false;
        }
        ui.add_space(8.0);
        if item(ui, "☆", Texto::Marcadores) {
            self.show_menu = false;
            self.show_bookmarks = true;
        }
        if item(ui, "🕘", Texto::Historial) {
            self.show_menu = false;
            self.show_history = true;
        }
        if item(ui, "⬇", Texto::Descargas) {
            self.toggle_downloads();
            self.show_downloads = true;
        }
        if item(ui, "⚙", Texto::Ajustes) {
            self.toggle_settings();
        }
        if self.navegador_externo {
            ui.add_space(8.0);
            if item(ui, "↗", Texto::AbrirEnPredeterminado) {
                pending.push(Action::OpenInDefaultBrowser);
                self.show_menu = false;
            }
        }
        ui.add_space(12.0);
        let usada = self.memoria_usada();
        let (resumen, aviso) = suspended_summary(
            i18n::idioma(),
            self.inactive_tab_count(),
            usada,
            self.mem_load,
        );
        let soft = ui.visuals().weak_text_color();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut line = egui::text::LayoutJob::default();
        line.append(&resumen, 0.0, egui::TextFormat::simple(font.clone(), soft));
        if let Some(aviso) = aviso {
            line.append(&aviso, 0.0, egui::TextFormat::simple(font, BRAND_HOT));
        }
        ui.label(line);
    }

    fn overlay_history(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if Self::overlay_header(ui, t(Texto::Historial)) {
            self.show_history = false;
        }
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.history_query)
                .desired_width(ui.available_width())
                .hint_text(t(Texto::BuscarEnHistorial)),
        );
        field_outline(ui, &search);
        ui.add_space(12.0);
        let rows = self
            .storage
            .as_ref()
            .map(|s| s.history_list(self.history_query.trim(), 300))
            .unwrap_or_default();
        let mut navigate: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.add_space(20.0);
                    ui.weak(t(Texto::HistorialVacio));
                }
                for (url, title) in &rows {
                    ui.horizontal(|ui| {
                        let t = if title.trim().is_empty() {
                            url.clone()
                        } else {
                            title.clone()
                        };
                        if ui
                            .selectable_label(false, egui::RichText::new(t).size(14.0))
                            .clicked()
                        {
                            navigate = Some(url.clone());
                        }
                        ui.label(
                            egui::RichText::new(short_host(url))
                                .size(12.0)
                                .color(TEXT_SOFT),
                        );
                    });
                }
            });
        if let Some(url) = navigate {
            pending.push(Action::NavigateTo(url));
            self.show_history = false;
        }
    }

    fn overlay_bookmarks(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let close = Self::overlay_header(ui, t(Texto::Marcadores));
        let folders = self
            .storage
            .as_ref()
            .map(|s| s.list_folders())
            .unwrap_or_default();
        let bookmarks = self
            .storage
            .as_ref()
            .map(|s| s.list_bookmarks())
            .unwrap_or_default();

        ui.horizontal(|ui| {
            if ui
                .button(format!("+  {}", t(Texto::NuevaCarpeta)))
                .clicked()
            {
                self.adding_folder = true;
                self.folder_name_buf.clear();
            }
        });

        if self.adding_folder {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(t(Texto::Nombre));
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.folder_name_buf).desired_width(220.0),
                );
                field_outline(ui, &resp);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button(t(Texto::Crear)).clicked() || enter)
                    && !self.folder_name_buf.trim().is_empty()
                {
                    pending.push(Action::AddFolder(self.folder_name_buf.trim().to_owned()));
                    self.adding_folder = false;
                }
                if ui.button(t(Texto::Cancelar)).clicked() {
                    self.adding_folder = false;
                }
            });
        }

        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if bookmarks.is_empty() {
                    ui.add_space(20.0);
                    ui.weak(t(Texto::SinMarcadores));
                }
                // Marcadores en la raíz (sin carpeta).
                Self::draw_bookmark_rows(ui, &bookmarks, None, &folders, pending);
                // Cada carpeta con sus marcadores.
                for (fid, fname) in &folders {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("📁  {fname}"))
                                .strong()
                                .size(15.0),
                        );
                        if ui.small_button(t(Texto::Renombrar)).clicked() {
                            self.editing_folder = Some(*fid);
                            self.folder_name_buf = fname.clone();
                        }
                        if ui.small_button(t(Texto::Borrar)).clicked() {
                            pending.push(Action::DeleteFolder(*fid));
                        }
                    });
                    if self.editing_folder == Some(*fid) {
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.folder_name_buf)
                                    .desired_width(200.0),
                            );
                            field_outline(ui, &resp);
                            let enter =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button(t(Texto::Aceptar)).clicked() || enter {
                                pending.push(Action::RenameFolder(
                                    *fid,
                                    self.folder_name_buf.trim().to_owned(),
                                ));
                                self.editing_folder = None;
                            }
                        });
                    }
                    Self::draw_bookmark_rows(ui, &bookmarks, Some(*fid), &folders, pending);
                }
            });
        if close {
            self.show_bookmarks = false;
        }
    }

    /// Filas de marcadores de una carpeta (o raíz si folder=None).
    fn draw_bookmark_rows(
        ui: &mut egui::Ui,
        bookmarks: &[storage::Bookmark],
        folder: Option<i64>,
        folders: &[(i64, String)],
        pending: &mut Vec<Action>,
    ) {
        for b in bookmarks.iter().filter(|b| b.folder == folder) {
            ui.horizontal(|ui| {
                ui.add_space(if folder.is_some() { 16.0 } else { 4.0 });
                let label = if b.title.trim().is_empty() {
                    b.url.clone()
                } else {
                    format!("{}  —  {}", b.title, b.url)
                };
                if ui.selectable_label(false, label).clicked() {
                    pending.push(Action::NavigateTo(b.url.clone()));
                }
                ui.menu_button(t(Texto::Mover), |ui| {
                    if folder.is_some() && ui.button(format!("↑ {}", t(Texto::Raiz))).clicked() {
                        pending.push(Action::MoveBookmark(b.id, None));
                        ui.close();
                    }
                    for (fid, fname) in folders {
                        if Some(*fid) != folder && ui.button(fname).clicked() {
                            pending.push(Action::MoveBookmark(b.id, Some(*fid)));
                            ui.close();
                        }
                    }
                });
                if ui.small_button("✕").clicked() {
                    pending.push(Action::DeleteBookmark(b.id));
                }
            });
        }
    }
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
