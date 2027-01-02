//! El asistente en la interfaz: cuándo se abre el panel y cuándo una pestaña,
//! la cabecera del panel y la elección de asistente. La web va en su propia
//! vista, debajo de la cabecera: egui no puede pintar encima de ella.

use eframe::egui;
use egui::{Rect, Stroke, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::asistente::{ASISTENTES, Ajuste, Asistente, con_pregunta};
use crate::i18n::{Texto, t};
use crate::motor::Zona;
use crate::settings::Key;
use crate::ui::dibujo;
use crate::ui::disposicion::{self, ALTO_CABECERA_ASISTENTE};
use crate::ui::panel::fila_clicable;
use crate::ui::theme::{
    AJUSTES_ACTIVA, AJUSTES_LINEA, AJUSTES_TARJETA, FONDO, ICON_CLOSE, ICON_OPEN_OUT, ICON_SWITCH,
    INK, LINEA, TEXT_SOFT, peso_negrita,
};

/// Lo que se quería hacer cuando hubo que elegir asistente.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Intencion {
    Abrir,
    Preguntar(String),
    /// Solo cambiar: no abre nada.
    Cambiar,
}

/// Lo que la aplicación recuerda del asistente (la vista vive en `TabManager`).
#[derive(Default)]
pub(crate) struct Panel {
    /// `ASCUA_DEBUG_ASSISTANT`: pisa el ajuste hasta que se cambie.
    pub(crate) forzado: Option<Ajuste>,
    /// `ASCUA_DEBUG_ASSISTANT_URL`: página que se carga en lugar de la del
    /// asistente, para las capturas.
    pub(crate) url_depuracion: Option<String>,
    /// La elección de asistente está a la vista.
    pub(crate) eligiendo: Option<Intencion>,
    /// Dirección que el panel tiene que cargar en cuanto se vea.
    url: Option<String>,
    /// En cuanto se vea, darle el teclado.
    enfocar: bool,
    /// Crear la vista bombea mensajes: un cuadro reentrante no crea otra.
    creando: bool,
    /// `ASCUA_DEBUG_OPEN=asistente`: abrir en cuanto se sepa el ancho.
    pub(crate) abrir_al_medir: bool,
}

/// Zona de la vista, en píxeles físicos: bajo la cabecera y sin la raya que la
/// separa de la página.
fn zona_web(panel: Rect, escala: f32) -> Zona {
    let px = |v: f32| (v * escala).round() as i32;
    let arriba = (panel.top() + ALTO_CABECERA_ASISTENTE).min(panel.bottom());
    Zona {
        izquierda: px(panel.left() + 1.0),
        arriba: px(arriba),
        derecha: px(panel.right()),
        abajo: px(panel.bottom()),
    }
}

impl AscuaApp {
    pub(crate) fn asistente(&self) -> Ajuste {
        self.panel.forzado.unwrap_or(self.settings.assistant)
    }

    fn inicio_de(&self, a: &Asistente) -> String {
        self.panel
            .url_depuracion
            .clone()
            .unwrap_or_else(|| a.inicio.to_owned())
    }

    fn direccion_de(&self, a: &Asistente, pregunta: &str) -> String {
        match &self.panel.url_depuracion {
            Some(url) => {
                let union = if url.contains('?') { '&' } else { '?' };
                con_pregunta(&format!("{url}{union}q=%s"), pregunta)
            }
            None => con_pregunta(a.pregunta, pregunta),
        }
    }

    /// Si la ventana deja sitio al panel junto a la página.
    fn cabe_asistente(&self) -> bool {
        disposicion::cabe_asistente(
            self.ancho_ventana,
            self.columna_plegada(),
            self.estado_disposicion(),
        )
    }

    /// Si el panel se está viendo ahora.
    pub(crate) fn asistente_a_la_vista(&self) -> bool {
        disposicion::calcular(
            vec2(self.ancho_ventana, 1.0),
            self.columna_plegada(),
            self.estado_disposicion(),
        )
        .asistente
        .is_some()
    }

    /// El botón y el atajo.
    pub(crate) fn alternar_asistente(&mut self, pending: &mut Vec<Action>) {
        if self.asistente_a_la_vista() {
            self.cerrar_asistente(pending);
        } else {
            self.pedir_asistente(Intencion::Abrir, pending);
        }
    }

    fn cerrar_asistente(&mut self, pending: &mut Vec<Action>) {
        self.tabs.panel_abierto = false;
        self.panel.enfocar = false;
        pending.push(Action::FocusPage);
    }

    /// Hace lo que se pide con el asistente elegido; sin elegir, antes pregunta
    /// cuál. Con «Ninguno» no hace nada.
    pub(crate) fn pedir_asistente(&mut self, intencion: Intencion, pending: &mut Vec<Action>) {
        match self.asistente() {
            Ajuste::Ninguno => {}
            Ajuste::Elegido(a) if intencion != Intencion::Cambiar => {
                self.abrir_asistente(a, intencion, pending);
            }
            _ => {
                self.close_overlays();
                self.panel.eligiendo = Some(intencion);
                self.foco_propio();
            }
        }
    }

    /// En el panel si cabe; si no, en una pestaña normal.
    fn abrir_asistente(
        &mut self,
        a: &'static Asistente,
        intencion: Intencion,
        pending: &mut Vec<Action>,
    ) {
        let url = match intencion {
            Intencion::Preguntar(pregunta) => Some(self.direccion_de(a, &pregunta)),
            Intencion::Abrir => None,
            Intencion::Cambiar => return,
        };
        // Lo que sustituye a la página taparía el panel; los de la columna, no.
        self.paleta.abierta = false;
        self.show_settings = false;
        self.show_site_info = false;
        self.panel.eligiendo = None;
        self.lista_abierta = false;
        if self.cabe_asistente() {
            if url.is_some() {
                self.panel.url = url;
            }
            self.tabs.panel_abierto = true;
            self.panel.enfocar = true;
        } else {
            let url = url.unwrap_or_else(|| self.inicio_de(a));
            pending.push(Action::AbrirPestana(url));
        }
    }

    fn elegir_asistente(&mut self, a: &'static Asistente, pending: &mut Vec<Action>) {
        let intencion = self.panel.eligiendo.take();
        let mut ajustes = self.settings.clone();
        ajustes.assistant = Ajuste::Elegido(a);
        self.panel.forzado = None;
        self.commit_settings(ajustes, &[Key::Assistant]);
        if let Some(intencion) = intencion {
            self.abrir_asistente(a, intencion, pending);
        }
    }

    /// Lleva el ajuste vigente al motor; con «Ninguno» no queda ni la vista.
    pub(crate) fn aplicar_asistente(&mut self) {
        let ajuste = self.asistente();
        if let Some(motor) = &self.motor {
            motor.poner_asistente(ajuste.activo(), ajuste.elegido());
        }
        if !ajuste.activo() {
            self.tabs.destruir_lateral();
            self.panel.eligiendo = None;
            self.panel.url = None;
        }
    }

    /// Crea, coloca u oculta la vista del panel según `rect` (`None`: no se ve).
    pub(crate) fn sincronizar_asistente(&mut self, rect: Option<Rect>, escala: f32) {
        let (Some(a), Some(rect)) = (self.asistente().elegido(), rect) else {
            self.tabs.ocultar_lateral();
            return;
        };
        if self.panel.creando {
            return;
        }
        let inicio = self.inicio_de(a);
        let url = self.panel.url.take();
        self.panel.creando = true;
        if let (Some(motor), Some(ab)) = (&self.motor, &self.adblock) {
            self.tabs.mostrar_lateral(
                motor.as_ref(),
                zona_web(rect, escala),
                a,
                url.as_deref(),
                &inicio,
                ab,
            );
        }
        self.panel.creando = false;
        if let Some(vista) = self.tabs.vista_lateral()
            && std::mem::take(&mut self.panel.enfocar)
        {
            vista.enfocar();
        }
    }

    /// La franja de egui del panel: nombre, abrir en pestaña, cambiar y cerrar.
    pub(crate) fn draw_asistente(
        &mut self,
        ui: &mut egui::Ui,
        panel: Rect,
        pending: &mut Vec<Action>,
    ) {
        let Some(a) = self.asistente().elegido() else {
            return;
        };
        ui.painter().rect_filled(panel, 0.0, FONDO);
        ui.painter()
            .vline(panel.left() + 0.5, panel.y_range(), Stroke::new(1.0, LINEA));
        let y = panel.top() + ALTO_CABECERA_ASISTENTE / 2.0;
        let galera = dibujo::linea(
            ui.painter(),
            a.nombre,
            peso_negrita(),
            14.0,
            INK,
            panel.width() - 130.0,
        );
        dibujo::a_la_izquierda(ui.painter(), panel.left() + 14.0, y, galera, INK);
        let caja = |n: f32| {
            Rect::from_center_size(pos2(panel.right() - 20.0 - 32.0 * n, y), vec2(28.0, 28.0))
        };
        if self.boton_icono(
            ui,
            caja(0.0),
            "asistente-cerrar",
            ICON_CLOSE,
            10.0,
            Texto::Cerrar,
        ) {
            self.cerrar_asistente(pending);
        }
        if self.boton_icono(
            ui,
            caja(1.0),
            "asistente-cambiar",
            ICON_SWITCH,
            12.0,
            Texto::CambiarAsistente,
        ) {
            self.pedir_asistente(Intencion::Cambiar, pending);
        }
        if self.boton_icono(
            ui,
            caja(2.0),
            "asistente-pestana",
            ICON_OPEN_OUT,
            12.0,
            Texto::AbrirEnPestana,
        ) {
            // Lo que se está viendo, con su conversación.
            let url = self
                .tabs
                .vista_lateral()
                .map(|v| v.url())
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| self.inicio_de(a));
            self.tabs.panel_abierto = false;
            pending.push(Action::AbrirPestana(url));
        }
    }

    /// La elección, en el área de la página. La primera vez no marca ninguno.
    pub(crate) fn overlay_elegir_asistente(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        pending: &mut Vec<Action>,
    ) {
        let ancho = (area.width() - 32.0).clamp(0.0, 420.0);
        let caja = Rect::from_min_size(
            pos2(area.center().x - ancho / 2.0, area.top() + 48.0),
            vec2(ancho, (area.height() - 56.0).max(0.0)),
        );
        let actual = self.asistente().elegido();
        let mut elegido = None;
        let mut cerrar = false;
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(caja));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut hijo, |ui| {
                egui::Frame::new()
                    .fill(AJUSTES_TARJETA)
                    .stroke(Stroke::new(1.0, AJUSTES_LINEA))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.set_width((ancho - 42.0).max(0.0));
                        cerrar = self.cabecera_panel(ui, t(Texto::ElegirAsistente));
                        ui.label(
                            egui::RichText::new(t(Texto::NotaAsistente))
                                .size(12.5)
                                .color(TEXT_SOFT),
                        );
                        ui.add_space(12.0);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for a in ASISTENTES {
                            let (rect, resp) =
                                fila_clicable(ui, 40.0, a.id, a.nombre, AJUSTES_ACTIVA);
                            let marcado = actual == Some(a);
                            ui.painter().rect_stroke(
                                rect,
                                8.0,
                                Stroke::new(1.0, AJUSTES_LINEA),
                                egui::StrokeKind::Inside,
                            );
                            if marcado {
                                ui.painter().rect_filled(rect, 8.0, AJUSTES_ACTIVA);
                            }
                            let galera = dibujo::linea(
                                ui.painter(),
                                a.nombre,
                                peso_negrita(),
                                14.0,
                                INK,
                                rect.width() - 28.0,
                            );
                            dibujo::a_la_izquierda(
                                ui.painter(),
                                rect.left() + 14.0,
                                rect.center().y,
                                galera,
                                INK,
                            );
                            if resp.clicked() {
                                elegido = Some(a);
                            }
                        }
                    });
            });
        if let Some(a) = elegido {
            self.elegir_asistente(a, pending);
        } else if cerrar {
            self.panel.eligiendo = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(ajuste: Ajuste, ancho: f32) -> AscuaApp {
        let mut app = AscuaApp {
            ancho_ventana: ancho,
            ..Default::default()
        };
        app.settings.assistant = ajuste;
        app
    }

    const CLAUDE: Ajuste = Ajuste::Elegido(&ASISTENTES[1]);

    #[test]
    fn sin_elegir_primero_se_pregunta_y_con_ninguno_no_pasa_nada() {
        let mut pendientes = Vec::new();
        let mut sin = app(Ajuste::SinElegir, 1200.0);
        sin.alternar_asistente(&mut pendientes);
        assert_eq!(sin.panel.eligiendo, Some(Intencion::Abrir));
        assert!(!sin.tabs.panel_abierto);

        let mut ninguno = app(Ajuste::Ninguno, 1200.0);
        ninguno.alternar_asistente(&mut pendientes);
        assert_eq!(ninguno.panel.eligiendo, None);
        assert!(!ninguno.tabs.panel_abierto);
        assert!(pendientes.is_empty());
    }

    #[test]
    fn elegir_guarda_el_ajuste_y_hace_lo_que_se_pedia() {
        let mut pendientes = Vec::new();
        let mut a = app(Ajuste::SinElegir, 1200.0);
        a.pedir_asistente(Intencion::Preguntar("a b".into()), &mut pendientes);
        a.elegir_asistente(&ASISTENTES[1], &mut pendientes);
        assert_eq!(a.settings.assistant, CLAUDE);
        assert!(a.tabs.panel_abierto);
        assert_eq!(
            a.panel.url.as_deref(),
            Some("https://claude.ai/new?q=a%20b")
        );
        assert!(pendientes.is_empty());
    }

    #[test]
    fn en_ventana_estrecha_va_a_una_pestana() {
        let mut pendientes = Vec::new();
        let mut a = app(CLAUDE, 800.0);
        a.alternar_asistente(&mut pendientes);
        assert!(!a.tabs.panel_abierto);
        assert!(matches!(
            pendientes.as_slice(),
            [Action::AbrirPestana(url)] if url == "https://claude.ai/new"
        ));
    }

    #[test]
    fn el_boton_cierra_lo_que_se_ve_y_muestra_lo_tapado() {
        let mut pendientes = Vec::new();
        let mut a = app(CLAUDE, 1200.0);
        a.alternar_asistente(&mut pendientes);
        assert!(a.tabs.panel_abierto && a.asistente_a_la_vista());
        // Con Ajustes delante no se ve: pulsar lo trae, no lo cierra.
        a.show_settings = true;
        a.alternar_asistente(&mut pendientes);
        assert!(a.tabs.panel_abierto && !a.show_settings);
        // Los paneles de la columna conviven con él.
        a.show_menu = true;
        assert!(a.asistente_a_la_vista());
        a.alternar_asistente(&mut pendientes);
        assert!(!a.tabs.panel_abierto && a.show_menu);
        assert!(matches!(pendientes.as_slice(), [Action::FocusPage]));
    }

    #[test]
    fn la_vista_va_bajo_la_cabecera_y_tras_la_raya() {
        let panel = Rect::from_min_max(pos2(800.0, 48.0), pos2(1200.0, 800.0));
        assert_eq!(
            zona_web(panel, 1.5),
            Zona {
                izquierda: 1202,
                arriba: 132,
                derecha: 1800,
                abajo: 1200
            }
        );
    }
}
