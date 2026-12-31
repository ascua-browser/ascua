//! El historial, dentro de la columna: búsqueda y entradas por día.

use eframe::egui;
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::fuzzy::resaltado;
use crate::i18n::{self, Texto, t};
use crate::ui::columna::inicial_de_sitio;
use crate::ui::dibujo;
use crate::ui::panel::{desplazable, fila_clicable, resto};
use crate::ui::theme::{
    AMBAR, BRASA, FONDO, ICON_CLOSE, ICON_SEARCH, INK, PESTANA_ENCIMA, TEXT_SOFT, URL_BORDE,
    URL_FONDO, peso_medio, peso_negrita,
};
use crate::util::{Fecha, dias_entre, fecha_local, short_host};

const MAXIMO: usize = 300;

impl AscuaApp {
    pub(crate) fn panel_history(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if self.cabecera_panel(ui, t(Texto::Historial)) {
            self.show_history = false;
        }
        self.campo_historial(ui);
        ui.add_space(4.0);

        let termino = self.history_query.trim().to_owned();
        let filas = self
            .storage
            .as_ref()
            .map(|s| s.history_list(&termino, MAXIMO))
            .unwrap_or_default();
        let ahora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let hoy = fecha_local(ahora);
        let mut navegar = None;
        let zona = resto(ui);
        desplazable(ui, zona, "historial", FONDO, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if filas.is_empty() {
                ui.add_space(14.0);
                ui.label(egui::RichText::new(t(Texto::HistorialVacio)).color(TEXT_SOFT));
            }
            let mut dia: Option<(i32, u32, u32)> = None;
            for (i, (url, titulo, visita)) in filas.iter().enumerate() {
                let fecha = fecha_local(*visita);
                let este = (fecha.anio, fecha.mes, fecha.dia);
                if dia != Some(este) {
                    dia = Some(este);
                    rotulo(ui, &nombre_de_dia(&fecha, &hoy));
                }
                if fila(ui, i, url, titulo, &fecha, &termino) {
                    navegar = Some(url.clone());
                }
            }
        });
        if let Some(url) = navegar {
            pending.push(Action::NavigateTo(url));
            self.show_history = false;
        }
    }

    fn campo_historial(&mut self, ui: &mut egui::Ui) {
        let ancho = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, 30.0), Sense::hover());
        let fondo = ui.painter().add(egui::Shape::Noop);
        dibujo::glifo(
            ui.painter(),
            self.icons_loaded,
            pos2(rect.left() + 15.0, rect.center().y),
            ICON_SEARCH,
            11.0,
            TEXT_SOFT,
        );
        let campo = Rect::from_min_max(
            pos2(rect.left() + 29.0, rect.center().y - 9.0),
            pos2(rect.right() - 28.0, rect.center().y + 9.0),
        );
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(campo));
        let resp = hijo.add(
            egui::TextEdit::singleline(&mut self.history_query)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .desired_width(campo.width())
                .font(egui::FontId::proportional(13.0))
                .hint_text(t(Texto::BuscarEnHistorial)),
        );
        if std::mem::take(&mut self.history_focus) {
            resp.request_focus();
        }
        let borde = if resp.has_focus() { BRASA } else { URL_BORDE };
        ui.painter().set(
            fondo,
            egui::epaint::RectShape::new(
                rect,
                9.0,
                URL_FONDO,
                Stroke::new(1.0, borde),
                StrokeKind::Inside,
            ),
        );
        if !self.history_query.is_empty() {
            let caja = Rect::from_center_size(
                pos2(rect.right() - 15.0, rect.center().y),
                vec2(20.0, 20.0),
            );
            if self.boton_icono(ui, caja, "limpiar", ICON_CLOSE, 8.0, Texto::Borrar) {
                self.history_query.clear();
            }
        }
    }
}

/// «Hoy», «Ayer» o la fecha.
fn nombre_de_dia(fecha: &Fecha, hoy: &Fecha) -> String {
    match dias_entre(fecha, hoy) {
        0 => t(Texto::Hoy).to_owned(),
        1 => t(Texto::Ayer).to_owned(),
        _ => i18n::fecha_dia(
            i18n::idioma(),
            fecha.dia,
            fecha.mes,
            (fecha.anio != hoy.anio).then_some(fecha.anio),
        ),
    }
}

fn rotulo(ui: &mut egui::Ui, texto: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    ui.painter().text(
        rect.left_bottom() + vec2(8.0, -4.0),
        egui::Align2::LEFT_BOTTOM,
        texto,
        egui::FontId::new(11.5, peso_medio()),
        TEXT_SOFT,
    );
}

/// Inicial del sitio en su cuadrado de color (no se guardan favicons).
pub(crate) fn inicial(pintor: &egui::Painter, centro: egui::Pos2, host: &str, titulo: &str) {
    let (letra, [r, g, b]) = inicial_de_sitio(host, titulo);
    let caja = Rect::from_center_size(centro, vec2(16.0, 16.0));
    pintor.rect_filled(caja, 4.0, Color32::from_rgb(r, g, b));
    pintor.text(
        centro,
        egui::Align2::CENTER_CENTER,
        letra,
        egui::FontId::new(10.0, peso_negrita()),
        FONDO,
    );
}

fn fila(
    ui: &mut egui::Ui,
    i: usize,
    url: &str,
    titulo: &str,
    fecha: &Fecha,
    termino: &str,
) -> bool {
    let titulo = if titulo.trim().is_empty() {
        url
    } else {
        titulo
    };
    let titulo = titulo.replace(['\n', '\r'], " ");
    let (rect, resp) = fila_clicable(ui, 38.0, ("visita", i), &titulo, PESTANA_ENCIMA);
    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }
    let host = short_host(url);
    let pintor = ui.painter();
    inicial(
        pintor,
        pos2(rect.left() + 16.0, rect.center().y),
        &host,
        &titulo,
    );

    let hora = pintor.layout_no_wrap(
        format!("{:02}:{:02}", fecha.hora, fecha.minuto),
        egui::FontId::monospace(11.0),
        TEXT_SOFT,
    );
    let x = rect.left() + 34.0;
    let ancho = rect.right() - 8.0 - hora.size().x - 8.0 - x;
    pintor.galley(
        pos2(
            rect.right() - 8.0 - hora.size().x,
            rect.center().y - hora.size().y / 2.0,
        ),
        hora,
        TEXT_SOFT,
    );

    let mut job = egui::text::LayoutJob::default();
    let fuente = egui::FontId::proportional(13.0);
    let mut hecho = 0;
    for tramo in resaltado(termino, &titulo) {
        job.append(
            &titulo[hecho..tramo.start],
            0.0,
            egui::TextFormat::simple(fuente.clone(), INK),
        );
        job.append(
            &titulo[tramo.clone()],
            0.0,
            egui::TextFormat::simple(egui::FontId::new(13.0, peso_negrita()), AMBAR),
        );
        hecho = tramo.end;
    }
    job.append(&titulo[hecho..], 0.0, egui::TextFormat::simple(fuente, INK));
    job.wrap = egui::text::TextWrapping::truncate_at_width(ancho.max(0.0));
    let galera = pintor.layout_job(job);
    dibujo::a_la_izquierda(pintor, x, rect.center().y - 7.0, galera, INK);
    let host = dibujo::linea(
        pintor,
        &host,
        egui::FontFamily::Proportional,
        11.0,
        TEXT_SOFT,
        ancho,
    );
    dibujo::a_la_izquierda(pintor, x, rect.center().y + 9.0, host, TEXT_SOFT);
    resp.clicked()
}
