//! Panel "Descargas" de la columna y las órdenes que salen de él.

use std::path::Path;

use eframe::egui;

use crate::app::AscuaApp;
use crate::downloads::{Descarga, Estado, es_peligroso, linea_estado};
use crate::i18n::{self, Texto, t};
use crate::motor::AvisoSeguridad;
use crate::shell;
use crate::ui::dibujo;
use crate::ui::disposicion::UMBRAL_OCULTA;
use crate::ui::panel::{boton, desplazable, resto};
use crate::ui::theme::{
    AMBAR, BOTON_PANEL_ENCIMA, BRAND_HOT, BRASA_OSCURA, FONDO, HUECO_ICONO, ICON_CHECK, ICON_CLOSE,
    ICON_DOWNLOAD, ICON_FOLDER, ICON_OPEN_OUT, ICON_PAUSE, ICON_PLAY, ICON_SHIELD, ICON_TRASH,
    ICON_WARNING, INK, LINEA_PANEL, SURFACE_RAISED, TEXT_PRIVATE, TEXT_SOFT, VERDE, peso_medio,
};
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
        if open {
            self.foco_propio();
        }
    }

    pub(crate) fn panel_downloads(&mut self, ui: &mut egui::Ui) {
        if self.cabecera_panel(ui, t(Texto::Descargas)) {
            self.show_downloads = false;
        }
        // Siempre activo: desactivado perdía el contorno.
        if boton(ui, true, t(Texto::VaciarLista), false).clicked() {
            self.descargas.vaciar(self.storage.as_ref());
        }
        ui.add_space(8.0);

        let mut orden: Option<(u64, Orden)> = None;
        let zona = resto(ui);
        desplazable(ui, zona, "descargas", FONDO, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.descargas.lista.is_empty() {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(t(Texto::SinDescargas)).color(TEXT_SOFT));
            }
            let con_iconos = self.icons_loaded;
            let mut ayuda = None;
            for d in &self.descargas.lista {
                let confirmando = self.descargas.confirmar == Some(d.clave);
                let pulsada = ui
                    .push_id(d.clave, |ui| {
                        tarjeta(ui, d, confirmando, con_iconos, &mut ayuda)
                    })
                    .inner;
                if let Some(o) = pulsada {
                    orden = Some((d.clave, o));
                }
                ui.add_space(8.0);
            }
            if let Some(ayuda) = ayuda {
                self.hover_hint = ayuda;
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
        // El diálogo es de la vista: en ventana estrecha hay que volver a ella.
        if self.ancho_ventana < UMBRAL_OCULTA {
            self.show_downloads = false;
        }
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

/// Lado de los botones de una tarjeta.
const LADO_BOTON: f32 = 24.0;
const HUECO_BOTONES: f32 = 2.0;

/// Un botón de icono de una tarjeta.
#[derive(Clone, Copy)]
struct Accion {
    orden: Orden,
    glifo: char,
    ayuda: Texto,
    activa: bool,
}

/// Las acciones que admite una descarga, de izquierda a derecha.
fn acciones(d: &Descarga, existe: bool) -> Vec<Accion> {
    let accion = |orden, glifo, ayuda| Accion {
        orden,
        glifo,
        ayuda,
        activa: true,
    };
    let cancelar = accion(Orden::Cancelar, ICON_CLOSE, Texto::Cancelar);
    let reanudar = accion(Orden::Reanudar, ICON_PLAY, Texto::Reanudar);
    let mut lista = Vec::new();
    match d.estado {
        Estado::EnCurso => {
            if d.puede_pedir_confirmacion() {
                lista.push(accion(Orden::VerAviso, ICON_SHIELD, Texto::VerAviso));
            }
            lista.push(accion(Orden::Pausar, ICON_PAUSE, Texto::Pausar));
            lista.push(cancelar);
        }
        Estado::Pausada => lista.extend([reanudar, cancelar]),
        Estado::Interrumpida(_) if d.reanudable => lista.push(reanudar),
        Estado::Completada => {
            for (orden, glifo, ayuda) in [
                (Orden::Abrir, ICON_OPEN_OUT, Texto::Abrir),
                (Orden::Mostrar, ICON_FOLDER, Texto::MostrarEnCarpeta),
            ] {
                lista.push(Accion {
                    activa: existe,
                    ..accion(orden, glifo, ayuda)
                });
            }
        }
        Estado::Cancelada | Estado::Interrumpida(_) => {}
    }
    if !d.estado.activa() {
        lista.push(accion(Orden::Quitar, ICON_TRASH, Texto::QuitarDeLista));
    }
    lista
}

/// Una descarga: icono, una línea de nombre con los botones a la derecha, una de
/// estado y, mientras baja, la barra de avance. Lo que no quepa sale entero en
/// la barra de direcciones al pasar el ratón (`ayuda`).
fn tarjeta(
    ui: &mut egui::Ui,
    d: &Descarga,
    confirmando: bool,
    con_iconos: bool,
    ayuda: &mut Option<String>,
) -> Option<Orden> {
    let mut orden = None;
    let existe = d.estado == Estado::Completada && Path::new(&d.ruta).is_file();
    egui::Frame::new()
        .fill(SURFACE_RAISED)
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 9.0;
                icono(ui, d, con_iconos);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 2.0);
                    let ancho = ui.available_width();

                    // Nombre y botones.
                    let lista = acciones(d, existe);
                    let n = lista.len() as f32;
                    let botones = n * LADO_BOTON + (n - 1.0).max(0.0) * HUECO_BOTONES;
                    let (fila, _) =
                        ui.allocate_exact_size(egui::vec2(ancho, LADO_BOTON), egui::Sense::hover());
                    let nombre = d.nombre();
                    let galera = dibujo::linea(
                        ui.painter(),
                        &nombre,
                        peso_medio(),
                        13.0,
                        INK,
                        ancho - botones - 4.0,
                    );
                    let cortado = galera.elided;
                    dibujo::a_la_izquierda(ui.painter(), fila.left(), fila.center().y, galera, INK);
                    if cortado && ui.rect_contains_pointer(fila) {
                        *ayuda = Some(nombre);
                    }
                    let mut x = fila.right() - botones;
                    for (i, accion) in lista.into_iter().enumerate() {
                        let caja = egui::Rect::from_min_size(
                            egui::pos2(x, fila.top()),
                            egui::vec2(LADO_BOTON, LADO_BOTON),
                        );
                        x += LADO_BOTON + HUECO_BOTONES;
                        if boton_tarjeta(ui, caja, i, accion, con_iconos, ayuda) {
                            orden = Some(accion.orden);
                        }
                    }

                    // Estado, en una línea; si falló, dos.
                    for (texto, color) in estado(d, existe) {
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            texto.clone(),
                            egui::FontId::proportional(12.0),
                            color,
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(ancho);
                        let galera = ui.painter().layout_job(job);
                        let (linea, _) = ui.allocate_exact_size(
                            egui::vec2(ancho, galera.size().y),
                            egui::Sense::hover(),
                        );
                        let cortado = galera.elided;
                        ui.painter().galley(linea.min, galera, color);
                        if cortado && ui.rect_contains_pointer(linea) {
                            *ayuda = Some(texto);
                        }
                    }

                    if d.estado.activa() {
                        ui.add_space(5.0);
                        barra(ui, d);
                    }

                    if confirmando && existe {
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(t(Texto::AvisoPeligroso))
                                    .size(12.0)
                                    .color(BRAND_HOT),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                            if boton(ui, true, t(Texto::AbrirDeTodosModos), true).clicked() {
                                orden = Some(Orden::ConfirmarApertura);
                            }
                            if boton(ui, true, t(Texto::NoAbrir), true).clicked() {
                                orden = Some(Orden::DescartarApertura);
                            }
                        });
                    }
                });
            });
        });
    orden
}

/// Botón de icono de una tarjeta; apagado si la acción no se puede hacer.
fn boton_tarjeta(
    ui: &mut egui::Ui,
    caja: egui::Rect,
    n: usize,
    accion: Accion,
    con_iconos: bool,
    ayuda: &mut Option<String>,
) -> bool {
    let sentido = if accion.activa {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let resp = ui.interact(caja, ui.id().with(("accion", n)), sentido);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, accion.activa, t(accion.ayuda))
    });
    let mut color = TEXT_SOFT;
    if !accion.activa {
        color = TEXT_SOFT.gamma_multiply(0.4);
    } else if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(caja, 6.0, BOTON_PANEL_ENCIMA);
        color = INK;
    }
    if resp.hovered() {
        *ayuda = Some(t(accion.ayuda).to_owned());
    }
    dibujo::glifo(
        ui.painter(),
        con_iconos,
        caja.center(),
        accion.glifo,
        12.0,
        color,
    );
    accion.activa && resp.clicked()
}

/// Flecha mientras baja, marca al terminar y aviso si falló.
fn icono(ui: &mut egui::Ui, d: &Descarga, con_iconos: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
    let (glifo, color) = match d.estado {
        Estado::Completada => (ICON_CHECK, VERDE),
        Estado::Interrumpida(_) => (ICON_WARNING, TEXT_PRIVATE),
        Estado::Cancelada => (ICON_CLOSE, TEXT_SOFT),
        Estado::EnCurso | Estado::Pausada => (ICON_DOWNLOAD, AMBAR),
    };
    ui.painter().rect_filled(rect, 8.0, HUECO_ICONO);
    dibujo::glifo(ui.painter(), con_iconos, rect.center(), glifo, 12.0, color);
}

/// Lo que se dice de una descarga bajo su nombre.
fn estado(d: &Descarga, existe: bool) -> Vec<(String, egui::Color32)> {
    let mut texto = linea_estado(i18n::idioma(), &d.estado, d.recibidos, d.total);
    if d.retenida() {
        texto = t(Texto::PendienteConfirmacion).to_owned();
    }
    if d.estado == Estado::Completada && !existe {
        texto.push_str(" · ");
        texto.push_str(t(Texto::ArchivoNoEncontrado));
    }
    let fallida = matches!(d.estado, Estado::Interrumpida(_));
    lineas_estado(short_host(&d.url), texto, fallida)
}

/// «host · estado» en una línea; si se interrumpió, el host en la suya y el
/// motivo en rojo debajo, para que un motivo largo no se coma el host.
fn lineas_estado(host: String, texto: String, fallida: bool) -> Vec<(String, egui::Color32)> {
    if fallida {
        vec![(host, TEXT_SOFT), (texto, TEXT_PRIVATE)]
    } else {
        vec![(format!("{host} · {texto}"), TEXT_SOFT)]
    }
}

/// Barra fina de avance; si no se conoce el total, un tramo que va y viene.
fn barra(ui: &mut egui::Ui, d: &Descarga) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, LINEA_PANEL);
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
    dibujo::degradado(
        ui.painter(),
        tramo,
        egui::CornerRadius::same(2),
        BRASA_OSCURA,
        AMBAR,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_fallida_separa_el_host_del_motivo() {
        let host = || "github.com".to_owned();
        assert_eq!(
            lineas_estado(host(), "Interrumpida: disco lleno".to_owned(), true),
            [
                (host(), TEXT_SOFT),
                ("Interrumpida: disco lleno".to_owned(), TEXT_PRIVATE),
            ]
        );
        assert_eq!(
            lineas_estado(host(), "Cancelada".to_owned(), false),
            [("github.com · Cancelada".to_owned(), TEXT_SOFT)]
        );
    }
}
