//! El menú, dentro de la columna.

use eframe::egui;
use egui::{Color32, Rect, Sense, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::memoria;
use crate::ui::dibujo;
use crate::ui::panel::{desplazable, fila_clicable, resto};
use crate::ui::theme::{
    AMBAR, BRAND_HOT, BRASA, BRASA_OSCURA, FONDO, ICON_ADD, ICON_COMMANDS, ICON_DOWNLOAD,
    ICON_HISTORY, ICON_OPEN_OUT, ICON_REFRESH, ICON_SETTINGS, INK, LINEA_PANEL, MENU_DESTACADO,
    PESTANA_ENCIMA, TEXT_PRIVATE, TEXT_SOFT, peso_medio,
};
use crate::update::texto_pintado;

enum Icono {
    Glifo(char),
    Antifaz,
    Marcapaginas,
}

impl AscuaApp {
    pub(crate) fn panel_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if self.cabecera_panel(ui, t(Texto::Menu)) {
            self.show_menu = false;
        }
        let zona = resto(ui);
        desplazable(ui, zona, "menu", FONDO, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.filas_menu(ui, pending);
        });
    }

    fn filas_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let con_iconos = self.icons_loaded;
        let item = |ui: &mut egui::Ui, icono: Icono, texto: &str, atajo: &str, destacado: bool| {
            fila_menu(ui, con_iconos, icono, texto, atajo, destacado)
        };
        let version_lista = self
            .actualizador
            .estado()
            .version_lista()
            .map(str::to_owned);
        if let Some(version) = &version_lista {
            let texto = i18n::reiniciar_para_actualizar(i18n::idioma(), version);
            if item(ui, Icono::Glifo(ICON_REFRESH), &texto, "", true) {
                self.reiniciar_para_actualizar(ui.ctx());
            }
            ui.add_space(3.0);
        }
        if item(
            ui,
            Icono::Glifo(ICON_COMMANDS),
            t(Texto::Comandos),
            "Ctrl+K",
            true,
        ) {
            self.open_palette();
        }
        separador(ui);
        if item(
            ui,
            Icono::Glifo(ICON_ADD),
            t(Texto::NuevaPestana),
            "Ctrl+T",
            false,
        ) {
            pending.push(Action::NewTab);
            self.show_menu = false;
        }
        if item(
            ui,
            Icono::Antifaz,
            t(Texto::NuevaPrivada),
            "Ctrl+Shift+N",
            false,
        ) {
            pending.push(Action::NewPrivateTab);
            self.show_menu = false;
        }
        separador(ui);
        if item(
            ui,
            Icono::Marcapaginas,
            t(Texto::Marcadores),
            "Ctrl+Shift+B",
            false,
        ) {
            self.toggle_bookmarks();
        }
        if item(
            ui,
            Icono::Glifo(ICON_HISTORY),
            t(Texto::Historial),
            "Ctrl+H",
            false,
        ) {
            self.toggle_history();
        }
        if item(
            ui,
            Icono::Glifo(ICON_DOWNLOAD),
            t(Texto::Descargas),
            "Ctrl+J",
            false,
        ) {
            self.toggle_downloads();
        }
        if item(
            ui,
            Icono::Glifo(ICON_SETTINGS),
            t(Texto::Ajustes),
            "Ctrl+,",
            false,
        ) {
            self.toggle_settings();
        }
        if self.navegador_externo {
            separador(ui);
            if item(
                ui,
                Icono::Glifo(ICON_OPEN_OUT),
                t(Texto::AbrirEnPredeterminado),
                "",
                false,
            ) {
                pending.push(Action::OpenInDefaultBrowser);
                self.show_menu = false;
            }
        }
        separador(ui);
        self.pie_menu(ui);
    }

    /// Suspendidas, memoria y versión.
    fn pie_menu(&mut self, ui: &mut egui::Ui) {
        let idioma = i18n::idioma();
        let usada = self.memoria_usada();
        let suspendidas = self.inactive_tab_count() as u64;
        ui.add_space(7.0);
        let mut linea = egui::text::LayoutJob::default();
        let suave = egui::TextFormat::simple(egui::FontId::proportional(12.0), TEXT_SOFT);
        let fuerte = egui::TextFormat::simple(egui::FontId::new(12.0, peso_medio()), INK);
        if suspendidas > 0 {
            let texto = i18n::pestanas_suspendidas(idioma, suspendidas);
            linea.append(&texto, 0.0, suave.clone());
        }
        if let Some(bytes) = usada {
            if suspendidas > 0 {
                linea.append(" · ", 0.0, suave.clone());
            }
            let memoria = memoria::formatear(idioma, bytes);
            linea.append(&i18n::memoria_ascua(idioma, &memoria), 0.0, fuerte);
        }
        if !linea.is_empty() {
            parrafo_job(ui, linea);
            ui.add_space(6.0);
        }

        // La barra es la memoria en uso de todo el equipo, y así se dice.
        let carga = self.mem_load;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
        let barra = rect.shrink2(vec2(10.0, 0.0));
        ui.painter().rect_filled(barra, 1.5, LINEA_PANEL);
        let hecho =
            barra.with_max_x(barra.left() + barra.width() * (carga as f32 / 100.0).min(1.0));
        dibujo::degradado(
            ui.painter(),
            hecho,
            egui::CornerRadius::same(1),
            BRASA_OSCURA,
            if memoria::aviso_equipo(carga).is_some() {
                BRAND_HOT
            } else {
                BRASA
            },
            false,
        );
        ui.add_space(5.0);
        let color = if memoria::aviso_equipo(carga).is_some() {
            BRAND_HOT
        } else {
            TEXT_SOFT
        };
        parrafo(ui, &i18n::memoria_equipo(idioma, carga), color);

        ui.add_space(8.0);
        parrafo(
            ui,
            &i18n::version_actual(idioma, env!("CARGO_PKG_VERSION")),
            TEXT_SOFT,
        );
        let estado = self.actualizador.estado();
        let auto = self.env.auto_update(&self.settings);
        ui.add_space(2.0);
        let fingido = self.actualizacion_fingida.as_ref();
        parrafo(
            ui,
            &texto_pintado(idioma, fingido, &estado, auto),
            TEXT_SOFT,
        );
        ui.add_space(8.0);
    }
}

fn parrafo(ui: &mut egui::Ui, texto: &str, color: Color32) {
    let job = egui::text::LayoutJob::simple(
        texto.to_owned(),
        egui::FontId::proportional(12.0),
        color,
        0.0,
    );
    parrafo_job(ui, job);
}

/// Texto del pie, con la sangría de las filas y cortado por palabras.
fn parrafo_job(ui: &mut egui::Ui, mut job: egui::text::LayoutJob) {
    let ancho = ui.available_width();
    job.wrap.max_width = (ancho - 20.0).max(0.0);
    let galera = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(vec2(ancho, galera.size().y), Sense::hover());
    ui.painter()
        .galley(rect.min + vec2(10.0, 0.0), galera, TEXT_SOFT);
}

fn separador(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 11.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        egui::Stroke::new(1.0, LINEA_PANEL),
    );
}

fn fila_menu(
    ui: &mut egui::Ui,
    con_iconos: bool,
    icono: Icono,
    texto: &str,
    atajo: &str,
    destacado: bool,
) -> bool {
    let atajo =
        ui.painter()
            .layout_no_wrap(atajo.to_owned(), egui::FontId::monospace(11.0), TEXT_SOFT);
    let hueco = ui.available_width() - 36.0 - atajo.size().x - 12.0;
    let galera = ui.painter().layout(
        texto.to_owned(),
        egui::FontId::proportional(13.5),
        INK,
        hueco.max(0.0),
    );
    let alto = (galera.size().y + 16.0).max(33.0);
    let encima = if destacado {
        MENU_DESTACADO
    } else {
        PESTANA_ENCIMA
    };
    let (rect, resp) = fila_clicable(ui, alto, texto, texto, encima);
    if destacado {
        ui.painter().rect_filled(rect, 8.0, MENU_DESTACADO);
    }
    let y = rect.center().y;
    let centro = pos2(rect.left() + 17.0, y);
    let color = if destacado { AMBAR } else { TEXT_SOFT };
    match icono {
        Icono::Glifo(glifo) => dibujo::glifo(ui.painter(), con_iconos, centro, glifo, 12.0, color),
        Icono::Antifaz => dibujo::antifaz(ui.painter(), centro, TEXT_PRIVATE),
        Icono::Marcapaginas => dibujo::marcapaginas(ui.painter(), centro, color),
    }
    dibujo::a_la_izquierda(ui.painter(), rect.left() + 36.0, y, galera, INK);
    let x = rect.right() - 8.0 - atajo.size().x;
    let caja = Rect::from_min_size(pos2(x, y - atajo.size().y / 2.0), atajo.size());
    ui.painter().galley(caja.min, atajo, TEXT_SOFT);
    resp.clicked()
}
