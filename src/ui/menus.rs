//! Menús de pestaña y de grupo y nombre de grupo (una tarjeta en la columna,
//! junto a la fila que la abrió) y las bandas que van encima de la página, empujándola:
//! permisos y sugerencias. Así la ventana nativa del WebView nunca las tapa.

use eframe::egui;
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::tabs::{self, TabGroup};
use crate::ui::dibujo;
use crate::ui::panel::{boton, fila_clicable};
use crate::ui::theme::{
    BRASA, FONDO, ICON_ADD, ICON_CLOSE, ICON_EDIT, ICON_MOVE, ICON_PIN, ICON_PLAY, ICON_REMOVE,
    ICON_SLEEP, ICON_UNDO, INK, LINEA_PANEL, PALETA_BORDE, PALETA_FONDO, PESTANA_ENCIMA,
    TEXT_PRIVATE, TEXT_SOFT, URL_BORDE, URL_FONDO, field_outline, peso_negrita,
};

const ALTO_SUGERENCIA: f32 = 30.0;
/// Página que las sugerencias dejan siempre a la vista.
const PAGINA_MINIMA: f32 = 120.0;
const MARGEN_SUGERENCIAS: f32 = 6.0;

/// Cuántas sugerencias caben en `alto` sin comerse la página.
pub(crate) fn sugerencias_que_caben(alto: f32) -> usize {
    let libre = alto - PAGINA_MINIMA - 2.0 * MARGEN_SUGERENCIAS;
    (libre / ALTO_SUGERENCIA).floor().max(1.0) as usize
}

/// Ancho máximo de la tarjeta de un menú contextual.
const ANCHO_TARJETA: f32 = 260.0;
const ALTO_TITULO: f32 = 30.0;
const ALTO_OPCION: f32 = 30.0;
const ALTO_ROTULO: f32 = 22.0;
const ALTO_COLORES: f32 = 34.0;
const ALTO_SEPARADOR: f32 = 9.0;
/// Margen interior de la tarjeta.
const RELLENO: f32 = 6.0;
/// Alto del contenido del editor de nombre: campo, hueco y botones.
const ALTO_EDITOR: f32 = 68.0;

/// Lo que hace una fila de un menú contextual.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum OrdenMenu {
    Suspender,
    Reanudar,
    Mover(u32),
    NuevoGrupo,
    Sacar,
    Silenciar,
    Fijar,
    Cerrar,
    Renombrar,
    Plegar,
    Deshacer,
}

/// Una línea de la tarjeta, de arriba abajo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Entrada {
    Accion(OrdenMenu, Texto),
    /// Grupo de destino, con su nombre y su color.
    Grupo(u32, String, [u8; 3]),
    Rotulo(Texto),
    /// Las muestras de color, con la vigente marcada.
    Colores([u8; 3]),
    Separador,
}

impl Entrada {
    fn alto(&self) -> f32 {
        match self {
            Self::Accion(..) | Self::Grupo(..) => ALTO_OPCION,
            Self::Rotulo(_) => ALTO_ROTULO,
            Self::Colores(_) => ALTO_COLORES,
            Self::Separador => ALTO_SEPARADOR,
        }
    }
}

/// De una pestaña, lo que decide qué ofrece su menú.
#[derive(Clone, Copy, Default)]
pub(crate) struct EstadoPestana {
    /// `None` si no se puede suspender ni reanudar (la activa, o una sin cargar).
    pub(crate) suspendida: Option<bool>,
    pub(crate) grupo: Option<u32>,
    /// `None` si no se puede fijar (privada).
    pub(crate) fijada: Option<bool>,
    /// `None` si no se puede silenciar (motor sin soporte).
    pub(crate) silenciada: Option<bool>,
}

/// Menú de una pestaña.
pub(crate) fn entradas_pestana(pestana: EstadoPestana, grupos: &[TabGroup]) -> Vec<Entrada> {
    let EstadoPestana {
        suspendida,
        grupo,
        fijada,
        silenciada,
    } = pestana;
    let mut lista = Vec::new();
    if let Some(suspendida) = suspendida {
        lista.push(if suspendida {
            Entrada::Accion(OrdenMenu::Reanudar, Texto::Reanudar)
        } else {
            Entrada::Accion(OrdenMenu::Suspender, Texto::Suspender)
        });
    }
    if let Some(silenciada) = silenciada {
        let texto = if silenciada {
            Texto::QuitarSilencio
        } else {
            Texto::SilenciarPestana
        };
        lista.push(Entrada::Accion(OrdenMenu::Silenciar, texto));
    }
    if let Some(fijada) = fijada {
        let texto = if fijada {
            Texto::DesfijarPestana
        } else {
            Texto::FijarPestana
        };
        lista.push(Entrada::Accion(OrdenMenu::Fijar, texto));
    }
    if !lista.is_empty() {
        lista.push(Entrada::Separador);
    }
    // Una fijada no va en grupos.
    if fijada != Some(true) {
        lista.push(Entrada::Rotulo(Texto::MoverAGrupo));
        lista.extend(
            grupos
                .iter()
                .filter(|g| Some(g.id) != grupo)
                .map(|g| Entrada::Grupo(g.id, g.name.clone(), g.color)),
        );
        lista.push(Entrada::Accion(OrdenMenu::NuevoGrupo, Texto::NuevoGrupo));
        if grupo.is_some() {
            lista.push(Entrada::Accion(OrdenMenu::Sacar, Texto::QuitarDelGrupo));
        }
        lista.push(Entrada::Separador);
    }
    lista.push(Entrada::Accion(OrdenMenu::Cerrar, Texto::CerrarPestana));
    lista
}

/// Menú de un grupo.
pub(crate) fn entradas_grupo(grupo: &TabGroup) -> Vec<Entrada> {
    let plegar = if grupo.collapsed {
        Texto::DesplegarGrupo
    } else {
        Texto::PlegarGrupo
    };
    vec![
        Entrada::Accion(OrdenMenu::Renombrar, Texto::Renombrar),
        Entrada::Colores(grupo.color),
        Entrada::Accion(OrdenMenu::Plegar, plegar),
        Entrada::Separador,
        Entrada::Accion(OrdenMenu::Deshacer, Texto::DeshacerGrupo),
    ]
}

/// Dónde va la tarjeta dentro de `zona`: bajo la fila que la abrió; si no cabe,
/// encima; y si tampoco, pegada al borde de abajo. Nunca se sale de la zona.
pub(crate) fn colocar_tarjeta(ancla: Option<Rect>, alto: f32, zona: Rect) -> Rect {
    let alto = alto.min(zona.height()).max(0.0);
    let ancho = (zona.width() - 4.0).clamp(0.0, ANCHO_TARJETA);
    let arriba = ancla.map_or(zona.top(), |fila| {
        let debajo = fila.bottom() + 3.0;
        let encima = fila.top() - 3.0 - alto;
        if debajo + alto <= zona.bottom() || encima < zona.top() {
            debajo
        } else {
            encima
        }
    });
    let arriba = arriba.min(zona.bottom() - alto).max(zona.top());
    Rect::from_min_size(pos2(zona.left() + 2.0, arriba), vec2(ancho, alto))
}

impl AscuaApp {
    /// Lo contextual que esté abierto: una tarjeta sobre la lista de `zona`,
    /// que se atenúa. Pinchar fuera de la tarjeta o pulsar Escape la cierra.
    pub(crate) fn draw_contextual(
        &mut self,
        ui: &mut egui::Ui,
        zona: Rect,
        pending: &mut Vec<Action>,
    ) {
        let entradas = if self.editing_group.is_some() {
            Some(Vec::new())
        } else if let Some(idx) = self.tab_menu {
            self.tabs.tabs.get(idx).map(|tab| {
                let puede = idx != self.tabs.active && tab.live.is_some();
                let estado = EstadoPestana {
                    suspendida: puede.then_some(tab.suspended),
                    grupo: tab.group,
                    fijada: tab.fijable().then_some(tab.pinned),
                    silenciada: tab.puede_silenciar().then_some(tab.muted),
                };
                entradas_pestana(estado, &self.tabs.groups)
            })
        } else {
            self.group_menu
                .and_then(|id| self.tabs.group(id))
                .map(entradas_grupo)
        };
        let Some(entradas) = entradas else {
            self.cerrar_contextual();
            return;
        };

        let velo = ui.interact(zona, ui.id().with("velo-contextual"), Sense::click());
        ui.painter()
            .rect_filled(zona, 0.0, FONDO.gamma_multiply(0.6));

        let contenido = if self.editing_group.is_some() {
            ALTO_EDITOR
        } else {
            entradas.iter().map(Entrada::alto).sum()
        };
        let caja = colocar_tarjeta(
            self.ancla_menu,
            ALTO_TITULO + contenido + 2.0 * RELLENO,
            zona,
        );
        // Para que los huecos de la tarjeta no dejen pasar el clic al velo.
        ui.interact(caja, ui.id().with("tarjeta-contextual"), Sense::click());
        let sombra = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(130),
        };
        ui.painter().add(sombra.as_shape(caja, 12));
        ui.painter().rect(
            caja,
            12.0,
            PALETA_FONDO,
            Stroke::new(1.0, PALETA_BORDE),
            StrokeKind::Inside,
        );

        let interior = caja.shrink(RELLENO);
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(interior)
                .id_salt("contextual")
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        hijo.set_clip_rect(interior.intersect(ui.clip_rect()));
        hijo.spacing_mut().item_spacing = vec2(6.0, 0.0);
        self.cabecera_contextual(&mut hijo);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut hijo, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                if self.editing_group.is_some() {
                    self.draw_group_name(ui, pending);
                } else {
                    for entrada in &entradas {
                        self.draw_entrada(ui, entrada, pending);
                    }
                }
            });

        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if velo.clicked() || velo.secondary_clicked() || escape {
            self.cerrar_contextual();
        }
    }

    pub(crate) fn cerrar_contextual(&mut self) {
        self.tab_menu = None;
        self.group_menu = None;
        self.editing_group = None;
    }

    /// Título de la tarjeta (con el color del grupo, si es de uno) y su ✕.
    fn cabecera_contextual(&mut self, ui: &mut egui::Ui) {
        let (titulo, color) = if self.editing_group.is_some() {
            (t(Texto::NombreDelGrupo).to_owned(), None)
        } else if let Some(tab) = self.tab_menu.and_then(|i| self.tabs.tabs.get(i)) {
            (tab.titulo_visible(i18n::idioma()).to_owned(), None)
        } else if let Some(g) = self.group_menu.and_then(|id| self.tabs.group(id)) {
            (i18n::titulo_grupo(i18n::idioma(), &g.name), Some(g.color))
        } else {
            return;
        };
        let ancho = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, ALTO_TITULO), Sense::hover());
        let y = rect.center().y - 1.0;
        let mut x = rect.left() + 8.0;
        if let Some([r, g, b]) = color {
            ui.painter()
                .circle_filled(pos2(x + 5.0, y), 5.0, Color32::from_rgb(r, g, b));
            x += 17.0;
        }
        let galera = dibujo::linea(
            ui.painter(),
            &titulo,
            peso_negrita(),
            13.0,
            INK,
            rect.right() - 28.0 - x,
        );
        dibujo::a_la_izquierda(ui.painter(), x, y, galera, INK);
        let caja = Rect::from_center_size(pos2(rect.right() - 12.0, y), vec2(22.0, 22.0));
        if self.boton_icono(ui, caja, "cerrar-menu", ICON_CLOSE, 8.0, Texto::CerrarMenu) {
            self.cerrar_contextual();
        }
    }

    fn draw_entrada(&mut self, ui: &mut egui::Ui, entrada: &Entrada, pending: &mut Vec<Action>) {
        let con_iconos = self.icons_loaded;
        let orden = match entrada {
            Entrada::Accion(orden, texto) => {
                let color = if *orden == OrdenMenu::Cerrar {
                    TEXT_PRIVATE
                } else {
                    INK
                };
                let (rect, pulsada) = opcion(ui, t(*texto), *orden, color);
                let centro = pos2(rect.left() + 16.0, rect.center().y);
                let tono = if *orden == OrdenMenu::Cerrar {
                    TEXT_PRIVATE
                } else {
                    TEXT_SOFT
                };
                match orden {
                    OrdenMenu::Plegar => {
                        let plegado = *texto == Texto::DesplegarGrupo;
                        dibujo::punta(ui.painter(), centro, plegado, tono);
                    }
                    OrdenMenu::Silenciar => {
                        let tachado = *texto == Texto::SilenciarPestana;
                        dibujo::altavoz(ui.painter(), centro, tachado, tono, 0.9);
                    }
                    _ => dibujo::glifo(
                        ui.painter(),
                        con_iconos,
                        centro,
                        icono_de(*orden),
                        12.0,
                        tono,
                    ),
                }
                pulsada.then_some(*orden)
            }
            Entrada::Grupo(id, nombre, [r, g, b]) => {
                let (rect, pulsada) = opcion(ui, nombre, ("grupo", *id), INK);
                let centro = pos2(rect.left() + 16.0, rect.center().y);
                ui.painter()
                    .circle_filled(centro, 5.0, Color32::from_rgb(*r, *g, *b));
                pulsada.then_some(OrdenMenu::Mover(*id))
            }
            Entrada::Rotulo(texto) => {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ALTO_ROTULO), Sense::hover());
                let galera = dibujo::linea(
                    ui.painter(),
                    t(*texto),
                    egui::FontFamily::Proportional,
                    11.5,
                    TEXT_SOFT,
                    rect.width() - 16.0,
                );
                dibujo::a_la_izquierda(
                    ui.painter(),
                    rect.left() + 9.0,
                    rect.center().y + 2.0,
                    galera,
                    TEXT_SOFT,
                );
                None
            }
            Entrada::Colores(actual) => {
                self.draw_colores(ui, *actual, pending);
                None
            }
            Entrada::Separador => {
                linea(ui);
                None
            }
        };
        let Some(orden) = orden else { return };
        if let Some(idx) = self.tab_menu {
            pending.extend(match orden {
                OrdenMenu::Suspender => Some(Action::SuspendTab(idx)),
                OrdenMenu::Reanudar => Some(Action::ResumeTab(idx)),
                OrdenMenu::Mover(grupo) => Some(Action::AddToGroup(idx, grupo)),
                OrdenMenu::NuevoGrupo => Some(Action::NewGroup(idx)),
                OrdenMenu::Sacar => Some(Action::UngroupTab(idx)),
                OrdenMenu::Fijar => Some(Action::TogglePin(idx)),
                OrdenMenu::Silenciar => Some(Action::ToggleMute(idx)),
                OrdenMenu::Cerrar => Some(Action::CloseTab(idx)),
                OrdenMenu::Renombrar | OrdenMenu::Plegar | OrdenMenu::Deshacer => None,
            });
        } else if let Some(gid) = self.group_menu {
            pending.extend(match orden {
                OrdenMenu::Renombrar => Some(Action::BeginRenameGroup(gid)),
                OrdenMenu::Plegar => Some(Action::ToggleGroup(gid)),
                OrdenMenu::Deshacer => Some(Action::DeleteGroup(gid)),
                _ => None,
            });
        }
        self.tab_menu = None;
        self.group_menu = None;
    }

    fn draw_colores(&mut self, ui: &mut egui::Ui, actual: [u8; 3], pending: &mut Vec<Action>) {
        let Some(gid) = self.group_menu else { return };
        let (fila, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), ALTO_COLORES), Sense::hover());
        for (n, c) in tabs::GROUP_COLORS.iter().enumerate() {
            let centro = pos2(fila.left() + 16.0 + n as f32 * 28.0, fila.center().y);
            let rect = Rect::from_center_size(centro, vec2(24.0, 24.0));
            let resp = ui.interact(rect, ui.id().with(("color", n)), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t(Texto::Color))
            });
            let muestra = Color32::from_rgb(c[0], c[1], c[2]);
            ui.painter().circle_filled(centro, 8.0, muestra);
            if *c == actual || resp.hovered() || resp.has_focus() {
                ui.painter()
                    .circle_stroke(centro, 11.0, Stroke::new(1.5, INK));
            }
            if resp.clicked() {
                pending.push(Action::RecolorGroup(gid, *c));
                self.group_menu = None;
            }
        }
    }

    /// Editor del nombre de un grupo.
    fn draw_group_name(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(gid) = self.editing_group else {
            return;
        };
        ui.add_space(2.0);
        let campo = ui.add(
            egui::TextEdit::singleline(&mut self.group_name_buf)
                .desired_width(ui.available_width())
                .margin(egui::Margin::symmetric(8, 5)),
        );
        field_outline(ui, &campo);
        if ui.memory(|m| m.focused().is_none()) {
            campo.request_focus();
        }
        let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if boton(ui, true, t(Texto::Aceptar), false).clicked() || enter {
                pending.push(Action::RenameGroup(gid, self.group_name_buf.clone()));
                self.editing_group = None;
            }
            if boton(ui, true, t(Texto::Cancelar), false).clicked() {
                self.editing_group = None;
            }
        });
    }

    /// Prompt de permiso (ubicación, cámara, micro, notificaciones): banda bajo
    /// la franja, nunca tapada por el WebView.
    pub(crate) fn draw_permission_prompt(&mut self, ui: &mut egui::Ui) {
        let pending = self
            .motor
            .as_ref()
            .map(|m| m.permisos_pendientes())
            .unwrap_or_default();
        let Some(req) = pending.first() else {
            return;
        };
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(URL_FONDO)
                    .stroke(Stroke::new(1.0, BRASA.gamma_multiply(0.6)))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // Texto, casilla y botones a la misma altura.
                        ui.spacing_mut().interact_size.y = 28.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.visuals_mut().widgets.inactive.bg_stroke =
                                Stroke::new(1.0, TEXT_SOFT);
                            ui.label(
                                egui::RichText::new(i18n::pregunta_permiso(
                                    i18n::idioma(),
                                    &req.origen,
                                    req.permiso,
                                ))
                                .size(13.0),
                            );
                            ui.add_space(8.0);
                            ui.checkbox(
                                &mut self.perm_remember,
                                egui::RichText::new(t(Texto::Recordar))
                                    .size(12.5)
                                    .color(TEXT_SOFT),
                            );
                            if boton(ui, true, t(Texto::Permitir), false).clicked()
                                && let Some(motor) = &self.motor
                            {
                                motor.resolver_permiso(req.id, true, self.perm_remember);
                            }
                            if boton(ui, true, t(Texto::Bloquear), false).clicked()
                                && let Some(motor) = &self.motor
                            {
                                motor.resolver_permiso(req.id, false, self.perm_remember);
                            }
                        });
                    });
            });
        ui.ctx().request_repaint();
    }

    /// La pregunta antes de actualizar con otro Ascua abierto. Va en una franja
    /// sobre la página, como los permisos: así la vista no la tapa.
    pub(crate) fn draw_aviso_reinicio(&mut self, ui: &mut egui::Ui) {
        if !self.confirmar_reinicio {
            return;
        }
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(URL_FONDO)
                    .stroke(Stroke::new(1.0, BRASA.gamma_multiply(0.6)))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().interact_size.y = 28.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.visuals_mut().widgets.inactive.bg_stroke =
                                Stroke::new(1.0, TEXT_SOFT);
                            ui.label(
                                egui::RichText::new(t(Texto::OtraVentanaAlActualizar)).size(13.0),
                            );
                            ui.add_space(8.0);
                            if boton(ui, true, t(Texto::ReiniciarYActualizar), false).clicked() {
                                self.aplicar_actualizacion(ui.ctx());
                            }
                            if boton(ui, true, t(Texto::Cancelar), false).clicked() {
                                self.confirmar_reinicio = false;
                            }
                        });
                    });
            });
    }

    pub(crate) fn draw_suggestions(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        if !self.suggestions_open || self.suggestions.is_empty() {
            return;
        }
        let mut clicked_any = false;
        let mut hovered_any = false;
        let disponible = ui.available_rect_before_wrap();
        let caben = sugerencias_que_caben(disponible.height()).min(self.suggestions.len());
        let alto = caben as f32 * ALTO_SUGERENCIA + 2.0 * MARGEN_SUGERENCIAS;
        let (banda, _) = ui.allocate_exact_size(vec2(disponible.width(), alto), Sense::hover());
        // Alineadas con la píldora, que está arriba; estrecha, a todo lo ancho.
        let (izquierda, derecha) = match self.barra_rect {
            // Con el panel del asistente, la banda acaba antes que la píldora.
            Some(barra) if barra.width() >= 360.0 => {
                (barra.left(), barra.right().min(banda.right() - 8.0))
            }
            _ => (banda.left() + 8.0, banda.right() - 8.0),
        };
        let caja = Rect::from_min_max(
            pos2(izquierda, banda.top() + 2.0),
            pos2(derecha, banda.bottom() - 2.0),
        );
        ui.painter().rect(
            caja,
            10.0,
            URL_FONDO,
            Stroke::new(1.0, URL_BORDE),
            StrokeKind::Inside,
        );
        // Con menos sitio que sugerencias, la ventana sigue a la elegida.
        let primera = self
            .suggestion_selected
            .map_or(0, |s| (s + 1).saturating_sub(caben));
        for (n, (i, (url, title))) in self
            .suggestions
            .iter()
            .enumerate()
            .skip(primera)
            .take(caben)
            .enumerate()
        {
            let fila = Rect::from_min_size(
                pos2(
                    caja.left() + 4.0,
                    banda.top() + MARGEN_SUGERENCIAS + n as f32 * ALTO_SUGERENCIA,
                ),
                vec2(caja.width() - 8.0, ALTO_SUGERENCIA),
            );
            let resp = ui.interact(fila, ui.id().with(("sugerencia", i)), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, url.clone())
            });
            if self.suggestion_selected == Some(i) || resp.hovered() {
                ui.painter().rect_filled(fila, 7.0, PESTANA_ENCIMA);
            }
            let mut job = egui::text::LayoutJob::default();
            let formato =
                |tamano, color| egui::TextFormat::simple(egui::FontId::proportional(tamano), color);
            let titulo = title.replace(['\n', '\r'], " ");
            if !titulo.trim().is_empty() {
                job.append(&titulo, 0.0, formato(13.0, INK));
                job.append(url, 10.0, formato(12.0, TEXT_SOFT));
            } else {
                job.append(url, 0.0, formato(13.0, INK));
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(fila.width() - 20.0);
            let galera = ui.painter().layout_job(job);
            dibujo::a_la_izquierda(
                ui.painter(),
                fila.left() + 10.0,
                fila.center().y,
                galera,
                INK,
            );
            if resp.hovered() {
                hovered_any = true;
            }
            if resp.clicked() {
                pending.push(Action::NavigateTo(url.clone()));
                clicked_any = true;
            }
        }
        if clicked_any || (!self.bar_has_focus && !hovered_any) {
            self.close_suggestions();
        }
    }

    pub(crate) fn close_suggestions(&mut self) {
        self.suggestions_open = false;
        self.suggestions.clear();
        self.suggestion_selected = None;
    }
}

fn icono_de(orden: OrdenMenu) -> char {
    match orden {
        OrdenMenu::Suspender => ICON_SLEEP,
        OrdenMenu::Reanudar => ICON_PLAY,
        OrdenMenu::Mover(_) | OrdenMenu::Plegar => ICON_MOVE,
        OrdenMenu::NuevoGrupo => ICON_ADD,
        OrdenMenu::Sacar => ICON_REMOVE,
        OrdenMenu::Fijar => ICON_PIN,
        // Se dibuja aparte (`dibujo::altavoz`).
        OrdenMenu::Silenciar => ' ',
        OrdenMenu::Cerrar => ICON_CLOSE,
        OrdenMenu::Renombrar => ICON_EDIT,
        OrdenMenu::Deshacer => ICON_UNDO,
    }
}

/// Fila de la tarjeta: hueco para el icono y texto.
fn opcion(ui: &mut egui::Ui, texto: &str, id: impl egui::AsIdSalt, color: Color32) -> (Rect, bool) {
    let (rect, resp) = fila_clicable(ui, ALTO_OPCION, id, texto, PESTANA_ENCIMA);
    let galera = dibujo::linea(
        ui.painter(),
        texto,
        egui::FontFamily::Proportional,
        13.0,
        color,
        rect.width() - 40.0,
    );
    dibujo::a_la_izquierda(
        ui.painter(),
        rect.left() + 32.0,
        rect.center().y,
        galera,
        color,
    );
    (rect, resp.clicked())
}

fn linea(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), ALTO_SEPARADOR), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, LINEA_PANEL),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estado(suspendida: Option<bool>, grupo: Option<u32>, fijada: bool) -> EstadoPestana {
        EstadoPestana {
            suspendida,
            grupo,
            fijada: Some(fijada),
            silenciada: None,
        }
    }

    fn grupo(id: u32, plegado: bool) -> TabGroup {
        TabGroup {
            id,
            name: format!("G{id}"),
            color: [1, 2, 3],
            collapsed: plegado,
        }
    }

    fn ordenes(entradas: &[Entrada]) -> Vec<OrdenMenu> {
        entradas
            .iter()
            .filter_map(|e| match e {
                Entrada::Accion(orden, _) => Some(*orden),
                Entrada::Grupo(id, ..) => Some(OrdenMenu::Mover(*id)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn el_menu_de_pestana_solo_ofrece_lo_que_se_puede_hacer() {
        use OrdenMenu::{Cerrar, Fijar, Mover, NuevoGrupo, Reanudar, Sacar, Silenciar, Suspender};
        let grupos = [grupo(1, false), grupo(2, false)];
        // La activa: ni suspender ni reanudar, y sin grupo no hay de dónde sacarla.
        assert_eq!(
            ordenes(&entradas_pestana(estado(None, None, false), &grupos)),
            [Fijar, Mover(1), Mover(2), NuevoGrupo, Cerrar]
        );
        assert_eq!(
            ordenes(&entradas_pestana(
                estado(Some(false), Some(1), false),
                &grupos
            )),
            [Suspender, Fijar, Mover(2), NuevoGrupo, Sacar, Cerrar]
        );
        assert_eq!(
            ordenes(&entradas_pestana(estado(Some(true), None, false), &[])),
            [Reanudar, Fijar, NuevoGrupo, Cerrar]
        );
        // Fijada: sin grupos. Privada: sin fijar.
        assert_eq!(
            ordenes(&entradas_pestana(estado(None, None, true), &grupos)),
            [Fijar, Cerrar]
        );
        // Con sonido, delante de fijar.
        let con_sonido = EstadoPestana {
            silenciada: Some(true),
            ..estado(None, None, true)
        };
        assert_eq!(
            ordenes(&entradas_pestana(con_sonido, &[])),
            [Silenciar, Fijar, Cerrar]
        );
        let privada = EstadoPestana::default();
        assert_eq!(
            ordenes(&entradas_pestana(privada, &[])),
            [NuevoGrupo, Cerrar]
        );
    }

    #[test]
    fn el_menu_de_grupo_pliega_o_despliega() {
        let texto = |g: &TabGroup| {
            entradas_grupo(g).into_iter().find_map(|e| match e {
                Entrada::Accion(OrdenMenu::Plegar, texto) => Some(texto),
                _ => None,
            })
        };
        assert_eq!(texto(&grupo(1, false)), Some(Texto::PlegarGrupo));
        assert_eq!(texto(&grupo(1, true)), Some(Texto::DesplegarGrupo));
    }

    #[test]
    fn la_tarjeta_sigue_a_su_fila_sin_salirse() {
        let zona = Rect::from_min_max(pos2(8.0, 50.0), pos2(240.0, 650.0));
        let fila = |arriba: f32| Some(Rect::from_min_size(pos2(8.0, arriba), vec2(232.0, 34.0)));
        // Debajo de la fila.
        assert_eq!(colocar_tarjeta(fila(100.0), 200.0, zona).top(), 137.0);
        // Sin sitio debajo, encima.
        assert_eq!(colocar_tarjeta(fila(560.0), 200.0, zona).bottom(), 557.0);
        // Sin sitio en ningún lado, pegada abajo.
        assert_eq!(colocar_tarjeta(fila(300.0), 400.0, zona).bottom(), 650.0);
        // Una fila desplazada fuera de la vista no la saca de la zona.
        for arriba in [-500.0, 2000.0] {
            assert!(zona.contains_rect(colocar_tarjeta(fila(arriba), 200.0, zona)));
        }
        // Más alta que la zona: la ocupa entera.
        assert_eq!(colocar_tarjeta(None, 900.0, zona).height(), 600.0);
        // En la lista a todo lo ancho no se estira.
        let ancha = Rect::from_min_max(pos2(0.0, 48.0), pos2(600.0, 500.0));
        assert_eq!(colocar_tarjeta(None, 100.0, ancha).width(), ANCHO_TARJETA);
    }

    #[test]
    fn las_sugerencias_dejan_pagina_a_la_vista() {
        assert_eq!(sugerencias_que_caben(700.0), 18);
        assert_eq!(sugerencias_que_caben(300.0), 5);
        for alto in [200.0, 300.0, 400.0] {
            let usado = sugerencias_que_caben(alto) as f32 * ALTO_SUGERENCIA + 12.0;
            assert!(alto - usado >= PAGINA_MINIMA, "{alto}");
        }
        // Una se enseña siempre.
        assert_eq!(sugerencias_que_caben(50.0), 1);
    }
}
