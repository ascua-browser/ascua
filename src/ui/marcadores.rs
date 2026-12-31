//! Los marcadores, dentro de la columna: carpetas plegables y sus entradas.

use eframe::egui;
use egui::{Color32, Rect, Sense, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::storage::Bookmark;
use crate::ui::dibujo;
use crate::ui::historial::inicial;
use crate::ui::panel::{boton, desplazable, fila_accion, fila_clicable, resto};
use crate::ui::theme::{
    FONDO, ICON_CLOSE, ICON_EDIT, ICON_FOLDER, ICON_MOVE, PESTANA_ENCIMA, TEXT_SOFT, TEXTO_PIE,
    field_outline, peso_medio,
};
use crate::util::short_host;

const ALTO_FILA: f32 = 31.0;

impl AscuaApp {
    pub(crate) fn panel_bookmarks(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if self.cabecera_panel(ui, t(Texto::Marcadores)) {
            self.show_bookmarks = false;
        }
        let carpetas = self
            .storage
            .as_ref()
            .map(|s| s.list_folders())
            .unwrap_or_default();
        let marcadores = self
            .storage
            .as_ref()
            .map(|s| s.list_bookmarks())
            .unwrap_or_default();

        if boton(ui, true, t(Texto::NuevaCarpeta), false).clicked() {
            self.adding_folder = true;
            self.folder_name_buf.clear();
        }
        ui.add_space(8.0);
        if self.adding_folder {
            let (aceptar, cancelar) = self.campo_carpeta(ui, Texto::Crear);
            if aceptar && !self.folder_name_buf.trim().is_empty() {
                pending.push(Action::AddFolder(self.folder_name_buf.trim().to_owned()));
                self.adding_folder = false;
            }
            if cancelar {
                self.adding_folder = false;
            }
        }

        let zona = resto(ui);
        desplazable(ui, zona, "marcadores", FONDO, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if marcadores.is_empty() && carpetas.is_empty() {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(t(Texto::SinMarcadores)).color(TEXT_SOFT));
            }
            for (id, nombre) in &carpetas {
                let dentro = marcadores.iter().filter(|b| b.folder == Some(*id));
                self.fila_carpeta(ui, *id, nombre, dentro.clone().count(), pending);
                if self.editing_folder == Some(*id) {
                    let (aceptar, cancelar) = self.campo_carpeta(ui, Texto::Aceptar);
                    if aceptar {
                        pending.push(Action::RenameFolder(
                            *id,
                            self.folder_name_buf.trim().to_owned(),
                        ));
                    }
                    if aceptar || cancelar {
                        self.editing_folder = None;
                    }
                }
                if !self.carpetas_plegadas.contains(id) {
                    for b in dentro {
                        self.fila_marcador(ui, b, &carpetas, 30.0, pending);
                    }
                }
            }
            for b in marcadores.iter().filter(|b| b.folder.is_none()) {
                self.fila_marcador(ui, b, &carpetas, 0.0, pending);
            }
        });
    }

    /// Campo de nombre de carpeta. Devuelve (aceptado, cancelado).
    fn campo_carpeta(&mut self, ui: &mut egui::Ui, aceptar: Texto) -> (bool, bool) {
        ui.add_space(2.0);
        let campo = ui.add(
            egui::TextEdit::singleline(&mut self.folder_name_buf)
                .desired_width(ui.available_width())
                .margin(egui::Margin::symmetric(8, 5))
                .hint_text(t(Texto::Nombre)),
        );
        field_outline(ui, &campo);
        if ui.memory(|m| m.focused().is_none()) {
            campo.request_focus();
        }
        let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(4.0);
        let (mut si, mut no) = (enter, false);
        ui.horizontal(|ui| {
            si |= boton(ui, true, t(aceptar), true).clicked();
            no = boton(ui, true, t(Texto::Cancelar), true).clicked();
        });
        ui.add_space(6.0);
        (si, no)
    }

    fn fila_carpeta(
        &mut self,
        ui: &mut egui::Ui,
        id: i64,
        nombre: &str,
        cuantos: usize,
        pending: &mut Vec<Action>,
    ) {
        let (rect, resp) = fila_clicable(ui, ALTO_FILA, ("carpeta", id), nombre, PESTANA_ENCIMA);
        let y = rect.center().y;
        let abierta = !self.carpetas_plegadas.contains(&id);
        dibujo::punta(
            ui.painter(),
            pos2(rect.left() + 12.0, y),
            abierta,
            TEXT_SOFT,
        );
        dibujo::glifo(
            ui.painter(),
            self.icons_loaded,
            pos2(rect.left() + 30.0, y),
            ICON_FOLDER,
            12.0,
            TEXT_SOFT,
        );
        let encima = ui.rect_contains_pointer(rect);
        let fin = rect.right() - if encima { 54.0 } else { 26.0 };
        let galera = dibujo::linea(
            ui.painter(),
            nombre,
            peso_medio(),
            13.0,
            TEXTO_PIE,
            fin - rect.left() - 43.0,
        );
        dibujo::a_la_izquierda(ui.painter(), rect.left() + 43.0, y, galera, TEXTO_PIE);
        // Los botones van después de la fila: ganan el clic sobre ella.
        let mut pulsado = false;
        if encima {
            let caja = |x: f32| Rect::from_center_size(pos2(x, y), vec2(22.0, 22.0));
            if self.boton_icono(
                ui,
                caja(rect.right() - 36.0),
                ("renombrar", id),
                ICON_EDIT,
                10.0,
                Texto::Renombrar,
            ) {
                self.editing_folder = Some(id);
                self.folder_name_buf = nombre.to_owned();
                pulsado = true;
            }
            if self.boton_icono(
                ui,
                caja(rect.right() - 13.0),
                ("borrar-carpeta", id),
                ICON_CLOSE,
                8.0,
                Texto::Borrar,
            ) {
                pending.push(Action::DeleteFolder(id));
                pulsado = true;
            }
        } else {
            ui.painter().text(
                pos2(rect.right() - 8.0, y),
                egui::Align2::RIGHT_CENTER,
                cuantos,
                egui::FontId::proportional(11.5),
                TEXT_SOFT,
            );
        }
        if resp.clicked() && !pulsado && !self.carpetas_plegadas.remove(&id) {
            self.carpetas_plegadas.insert(id);
        }
    }

    fn fila_marcador(
        &mut self,
        ui: &mut egui::Ui,
        b: &Bookmark,
        carpetas: &[(i64, String)],
        sangria: f32,
        pending: &mut Vec<Action>,
    ) {
        let titulo = if b.title.trim().is_empty() {
            b.url.clone()
        } else {
            b.title.replace(['\n', '\r'], " ")
        };
        let (rect, resp) =
            fila_clicable(ui, ALTO_FILA, ("marcador", b.id), &titulo, PESTANA_ENCIMA);
        let y = rect.center().y;
        let host = short_host(&b.url);
        inicial(
            ui.painter(),
            pos2(rect.left() + 16.0 + sangria, y),
            &host,
            &titulo,
        );
        let encima = ui.rect_contains_pointer(rect);
        let moviendo = self.moviendo_marcador == Some(b.id);
        let con_botones = encima || moviendo;
        let x = rect.left() + 33.0 + sangria;
        let fin = rect.right() - if con_botones { 52.0 } else { 8.0 };
        let galera = dibujo::linea(
            ui.painter(),
            &titulo,
            egui::FontFamily::Proportional,
            13.0,
            TEXTO_PIE,
            fin - x,
        );
        dibujo::a_la_izquierda(ui.painter(), x, y, galera, TEXTO_PIE);
        if encima {
            self.hover_hint = b.url.clone();
        }
        let mut pulsado = false;
        if con_botones {
            let caja = |x: f32| Rect::from_center_size(pos2(x, y), vec2(22.0, 22.0));
            if self.boton_icono(
                ui,
                caja(rect.right() - 36.0),
                ("mover", b.id),
                ICON_MOVE,
                10.0,
                Texto::Mover,
            ) {
                self.moviendo_marcador = (!moviendo).then_some(b.id);
                pulsado = true;
            }
            if self.boton_icono(
                ui,
                caja(rect.right() - 13.0),
                ("borrar", b.id),
                ICON_CLOSE,
                8.0,
                Texto::Borrar,
            ) {
                pending.push(Action::DeleteBookmark(b.id));
                pulsado = true;
            }
        }
        if resp.clicked() && !pulsado {
            pending.push(Action::NavigateTo(b.url.clone()));
        }
        if moviendo {
            self.destinos(ui, b, carpetas, pending);
        }
    }

    /// Carpetas a las que se puede mover, desplegadas bajo la fila.
    fn destinos(
        &mut self,
        ui: &mut egui::Ui,
        b: &Bookmark,
        carpetas: &[(i64, String)],
        pending: &mut Vec<Action>,
    ) {
        let idioma = i18n::idioma();
        let raiz = b.folder.map(|_| (None, t(Texto::Raiz).to_owned()));
        let otras = carpetas
            .iter()
            .filter(|(id, _)| Some(*id) != b.folder)
            .map(|(id, nombre)| (Some(*id), nombre.clone()));
        let destinos: Vec<(Option<i64>, String)> = raiz.into_iter().chain(otras).collect();
        egui::Frame::new()
            .fill(PESTANA_ENCIMA)
            .corner_radius(8)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if destinos.is_empty() {
                    ui.add(egui::Label::new(
                        egui::RichText::new(t(Texto::SinCarpetas))
                            .size(12.0)
                            .color(TEXT_SOFT),
                    ));
                }
                for (destino, nombre) in &destinos {
                    let texto = i18n::mover_a(idioma, nombre);
                    if fila_accion(ui, &texto, Color32::WHITE) {
                        pending.push(Action::MoveBookmark(b.id, *destino));
                        self.moviendo_marcador = None;
                    }
                }
            });
        let _ = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    }
}
