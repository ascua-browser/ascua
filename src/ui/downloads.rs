//! Panel "Descargas" y las órdenes que salen de él.

use std::path::Path;

use eframe::egui;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;

use crate::app::AscuaApp;
use crate::downloads::{Descarga, Estado, es_peligroso, linea_estado};
use crate::i18n::{self, Texto, t};
use crate::motor::AvisoSeguridad;
use crate::shell;
use crate::ui::theme::{BORDER, BRAND_HOT, BRAND_PRIMARY, SURFACE_RAISED, TEXT_SOFT};
use crate::util::short_host;

/// Lo que se ha pulsado en una fila.
#[derive(Clone, Copy)]
enum Orden {
    Pausar,
    Reanudar,
    Cancelar,
    Abrir,
    ConfirmarApertura,
    DescartarApertura,
    Mostrar,
    Quitar,
    VerAviso,
}

impl AscuaApp {
    pub(crate) fn toggle_downloads(&mut self) {
        let open = !self.show_downloads;
        self.close_overlays();
        self.show_downloads = open;
        if open && let Some(hwnd) = self.hwnd {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    pub(crate) fn overlay_downloads(&mut self, ui: &mut egui::Ui) {
        if Self::overlay_header(ui, t(Texto::Descargas)) {
            self.show_downloads = false;
        }
        ui.scope(|ui| {
            outline_buttons(ui);
            // Siempre activo: desactivado perdía el contorno.
            if ui.button(t(Texto::VaciarLista)).clicked() {
                self.descargas.vaciar(self.storage.as_ref());
            }
        });
        ui.add_space(10.0);

        let mut orden: Option<(u64, Orden)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.descargas.lista.is_empty() {
                    ui.add_space(20.0);
                    ui.weak(t(Texto::SinDescargas));
                }
                for d in &self.descargas.lista {
                    let confirmando = self.descargas.confirmar == Some(d.clave);
                    if let Some(o) = fila(ui, d, confirmando) {
                        orden = Some((d.clave, o));
                    }
                    ui.add_space(8.0);
                }
            });
        if let Some((clave, orden)) = orden {
            self.ordenar_descarga(clave, orden);
            ui.ctx().request_repaint();
        }
    }

    fn ordenar_descarga(&mut self, clave: u64, orden: Orden) {
        let Some(d) = self.descargas.por_clave(clave) else {
            return;
        };
        let (motor, ruta, nombre) = (d.motor, d.ruta.clone(), d.nombre());
        let privada = d.privada;
        let storage = self.storage.as_ref();
        match orden {
            Orden::Pausar => {
                if motor
                    .is_some_and(|id| self.motor.as_ref().is_some_and(|m| m.pausar_descarga(id)))
                {
                    self.descargas.marcar(clave, Estado::Pausada, storage);
                }
            }
            Orden::Reanudar => {
                if motor
                    .is_some_and(|id| self.motor.as_ref().is_some_and(|m| m.reanudar_descarga(id)))
                {
                    self.descargas.marcar(clave, Estado::EnCurso, storage);
                } else {
                    self.set_notice(t(Texto::NoSeReanuda));
                }
            }
            Orden::Cancelar => {
                if motor
                    .is_some_and(|id| self.motor.as_ref().is_some_and(|m| m.cancelar_descarga(id)))
                {
                    self.descargas.marcar(clave, Estado::Cancelada, storage);
                }
            }
            Orden::Abrir if es_peligroso(&nombre) => self.descargas.confirmar = Some(clave),
            Orden::Abrir | Orden::ConfirmarApertura => {
                self.descargas.confirmar = None;
                if !shell::abrir_archivo(&ruta) {
                    self.set_notice(t(Texto::NoSeAbrioArchivo));
                }
            }
            Orden::DescartarApertura => self.descargas.confirmar = None,
            Orden::Mostrar => {
                if !shell::mostrar_en_carpeta(&ruta) {
                    self.set_notice(t(Texto::NoSeAbrioCarpeta));
                }
            }
            Orden::Quitar => self.descargas.quitar(clave, storage),
            Orden::VerAviso => self.ver_aviso(clave, motor, privada),
        }
    }
}

impl AscuaApp {
    fn ver_aviso(&mut self, clave: u64, motor: Option<u64>, privada: bool) {
        // El diálogo es de la vista: hay que volver a la página.
        self.show_downloads = false;
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        // Cada perfil ve solo sus descargas.
        if tab.private != privada {
            self.set_notice(t(if privada {
                Texto::AvisoEnPrivada
            } else {
                Texto::AvisoEnNormal
            }));
            return;
        }
        let hecho = tab
            .live
            .as_ref()
            .zip(motor)
            .and_then(|(vista, id)| vista.mostrar_aviso_descarga(id));
        match hecho {
            // La repetida entra como descarga nueva: sobra la fila anterior.
            Some(AvisoSeguridad::Repetida) => self.descargas.quitar(clave, self.storage.as_ref()),
            Some(AvisoSeguridad::Abierto) => {}
            None => self.set_notice(t(Texto::NoSeMuestraAviso)),
        }
    }
}

/// Una descarga: nombre, origen y estado, barra de avance y acciones.
fn fila(ui: &mut egui::Ui, d: &Descarga, confirmando: bool) -> Option<Orden> {
    let mut orden = None;
    let completada = d.estado == Estado::Completada;
    let existe = completada && Path::new(&d.ruta).is_file();
    egui::Frame::new()
        .fill(SURFACE_RAISED)
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(egui::RichText::new(d.nombre()).size(15.0)).truncate());

            let mut estado = linea_estado(i18n::idioma(), &d.estado, d.recibidos, d.total);
            if d.retenida() {
                estado = t(Texto::PendienteConfirmacion).to_owned();
            }
            if completada && !existe {
                estado.push_str(" · ");
                estado.push_str(t(Texto::ArchivoNoEncontrado));
            }
            let color = match d.estado {
                Estado::Interrumpida(_) => BRAND_HOT,
                _ => TEXT_SOFT,
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!("{}  ·", short_host(&d.url)))
                        .size(12.5)
                        .color(TEXT_SOFT),
                );
                ui.label(egui::RichText::new(estado).size(12.5).color(color));
            });

            if d.estado.activa() {
                barra(ui, d);
            }

            ui.horizontal_wrapped(|ui| {
                outline_buttons(ui);
                let mut boton = |ui: &mut egui::Ui, activo: bool, texto: &str, o: Orden| {
                    if ui.add_enabled(activo, egui::Button::new(texto)).clicked() {
                        orden = Some(o);
                    }
                };
                match d.estado {
                    Estado::EnCurso => {
                        boton(ui, true, t(Texto::Pausar), Orden::Pausar);
                        boton(ui, true, t(Texto::Cancelar), Orden::Cancelar);
                        if d.puede_pedir_confirmacion() {
                            boton(ui, true, t(Texto::VerAviso), Orden::VerAviso);
                        }
                    }
                    Estado::Pausada => {
                        boton(ui, true, t(Texto::Reanudar), Orden::Reanudar);
                        boton(ui, true, t(Texto::Cancelar), Orden::Cancelar);
                    }
                    Estado::Interrumpida(_) if d.reanudable => {
                        boton(ui, true, t(Texto::Reanudar), Orden::Reanudar);
                    }
                    Estado::Completada => {
                        boton(ui, existe, t(Texto::Abrir), Orden::Abrir);
                        boton(ui, existe, t(Texto::MostrarEnCarpeta), Orden::Mostrar);
                    }
                    Estado::Cancelada | Estado::Interrumpida(_) => {}
                }
                if !d.estado.activa() {
                    boton(ui, true, t(Texto::QuitarDeLista), Orden::Quitar);
                }
            });

            if confirmando && existe {
                ui.add_space(4.0);
                ui.colored_label(BRAND_HOT, t(Texto::AvisoPeligroso));
                ui.horizontal(|ui| {
                    outline_buttons(ui);
                    if ui.button(t(Texto::AbrirDeTodosModos)).clicked() {
                        orden = Some(Orden::ConfirmarApertura);
                    }
                    if ui.button(t(Texto::NoAbrir)).clicked() {
                        orden = Some(Orden::DescartarApertura);
                    }
                });
            }
        });
    orden
}

/// Sobre el fondo de la fila, un botón sin contorno no se distingue del texto.
fn outline_buttons(ui: &mut egui::Ui) {
    ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER);
}

/// Barra fina de avance; si no se conoce el total, un tramo que va y viene.
fn barra(ui: &mut egui::Ui, d: &Descarga) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, BORDER);
    let (inicio, fin) = match d.total.filter(|t| *t > 0) {
        Some(total) => (0.0, d.recibidos.min(total) as f32 / total as f32),
        None => {
            let t = if d.estado == Estado::EnCurso {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
                ui.input(|i| i.time)
            } else {
                0.0
            };
            // De 0 a 1 y vuelta cada 2 s.
            let fase = ((t / 2.0).fract() * 2.0 - 1.0).abs() as f32;
            let inicio = (1.0 - fase) * 0.75;
            (inicio, inicio + 0.25)
        }
    };
    let tramo = egui::Rect::from_min_max(
        egui::pos2(rect.left() + rect.width() * inicio, rect.top()),
        egui::pos2(rect.left() + rect.width() * fin, rect.bottom()),
    );
    ui.painter().rect_filled(tramo, 2.0, BRAND_PRIMARY);
}
