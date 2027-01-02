//! Ajustes, en el área de la página: las secciones a un lado y sus tarjetas al
//! otro (en ventana estrecha, solo las tarjetas). Cada cambio se guarda y se
//! aplica al momento.

use eframe::egui;
use egui::{Rect, Sense, pos2, vec2};

use crate::app::AscuaApp;
use crate::asistente::{ASISTENTES, Ajuste};
use crate::downloads::{ENV_DEBUG_DOWNLOAD_DIR, carpeta_valida};
use crate::i18n::{self, Idioma, Texto, t};
use crate::settings::{
    AjusteIdioma, ENV_ADAPTIVE, ENV_ADAPTIVE_QUALITY, ENV_LANG, ENV_NO_FILTER_UPDATE,
    ENV_NO_UPDATE, ENV_RENDERER_LIMIT, ENV_SUSPEND_SECS, Key, MAX_RENDERER_LIMIT, MAX_SUSPEND_SECS,
    MIN_RENDERER_LIMIT, MIN_SUSPEND_SECS, SearchEngine, Settings, is_valid_template,
};
use crate::storage;
use crate::ui::dibujo;
use crate::ui::disposicion::{UMBRAL_OCULTA, UMBRAL_PLEGADA};
use crate::ui::panel::{boton, fila_clicable};
use crate::ui::theme::{
    AJUSTES_ACTIVA, AJUSTES_LINEA, AJUSTES_NAV, AJUSTES_TARJETA, AMBAR, BRAND_CARBON, BRAND_HOT,
    BRASA, ICON_ASSISTANT, ICON_CLOSE, ICON_COLUMN, ICON_DOWNLOAD, ICON_GLOBE, ICON_REFRESH,
    ICON_SEARCH, ICON_SHIELD, ICON_SPEED, INK, SURFACE_FIELD, TEXT_DORMANT, TEXT_SOFT,
    field_outline, peso_negrita,
};
use crate::update::{puede_buscar, texto_pintado};

/// Alto de las filas con control numérico.
const ROW_HEIGHT: f32 = 28.0;
const ANCHO_NAV: f32 = 220.0;
/// Ancho cómodo de las tarjetas.
const ANCHO_TARJETA: f32 = 640.0;
/// Con menos área, sin la columna de secciones.
const AREA_MINIMA_CON_NAV: f32 = 620.0;

/// Las secciones, en orden: título e icono.
const SECCIONES: [(Texto, char); 8] = [
    (Texto::SeccionIdioma, ICON_GLOBE),
    (Texto::SeccionBusqueda, ICON_SEARCH),
    (Texto::Asistente, ICON_ASSISTANT),
    (Texto::Descargas, ICON_DOWNLOAD),
    (Texto::SeccionRendimiento, ICON_SPEED),
    (Texto::SeccionBloqueo, ICON_SHIELD),
    (Texto::SeccionActualizaciones, ICON_REFRESH),
    (Texto::ColumnaDePestanas, ICON_COLUMN),
];

impl AscuaApp {
    pub(crate) fn overlay_settings(&mut self, ui: &mut egui::Ui, area: Rect) {
        let con_nav = area.width() >= AREA_MINIMA_CON_NAV;
        let cuerpo = if con_nav {
            let nav = area.with_max_x(area.left() + ANCHO_NAV);
            self.nav_ajustes(ui, nav);
            area.with_min_x(nav.right())
        } else {
            area
        };
        let margen = if con_nav { 40.0 } else { 14.0 };
        let interior = Rect::from_min_max(
            pos2(cuerpo.left() + margen, cuerpo.top() + 16.0),
            pos2(cuerpo.right() - 12.0, cuerpo.bottom()),
        );
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                // Con nombre: sin él, los dos hijos comparten id.
                .id_salt("ajustes-tarjetas")
                .max_rect(interior)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        hijo.set_clip_rect(interior.intersect(ui.clip_rect()));
        let ancho =
            (interior.width() - 2.0 - if con_nav { 30.0 } else { 0.0 }).clamp(0.0, ANCHO_TARJETA);
        if !con_nav && self.cabecera_panel(&mut hijo, t(Texto::Ajustes)) {
            self.show_settings = false;
        }
        self.tarjetas_ajustes(&mut hijo, ancho);
        if con_nav {
            let caja = Rect::from_center_size(
                pos2(area.right() - 24.0, area.top() + 24.0),
                vec2(26.0, 26.0),
            );
            if self.boton_icono(ui, caja, "cerrar-ajustes", ICON_CLOSE, 10.0, Texto::Cerrar) {
                self.show_settings = false;
            }
        }
    }

    fn nav_ajustes(&mut self, ui: &mut egui::Ui, nav: Rect) {
        ui.painter().rect_filled(
            nav,
            egui::CornerRadius {
                nw: 10,
                ..Default::default()
            },
            AJUSTES_NAV,
        );
        ui.painter().vline(
            nav.right(),
            nav.y_range(),
            egui::Stroke::new(1.0, AJUSTES_LINEA),
        );
        let interior = nav.shrink2(vec2(12.0, 16.0));
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("ajustes-secciones")
                .max_rect(interior)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        hijo.set_clip_rect(nav.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut hijo, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let (titulo, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                ui.painter().text(
                    titulo.left_center() + vec2(10.0, -4.0),
                    egui::Align2::LEFT_CENTER,
                    t(Texto::Ajustes),
                    egui::FontId::new(20.0, peso_negrita()),
                    INK,
                );
                for (n, (nombre, glifo)) in SECCIONES.into_iter().enumerate() {
                    let texto = t(nombre);
                    let (rect, resp) =
                        fila_clicable(ui, 35.0, ("seccion", n), texto, AJUSTES_ACTIVA);
                    let activa = self.seccion_ajustes == n;
                    if activa {
                        ui.painter().rect_filled(rect, 8.0, AJUSTES_ACTIVA);
                    }
                    let (color, icono) = if activa {
                        (INK, AMBAR)
                    } else {
                        (TEXT_SOFT, TEXT_SOFT)
                    };
                    dibujo::glifo(
                        ui.painter(),
                        self.icons_loaded,
                        pos2(rect.left() + 17.0, rect.center().y),
                        glifo,
                        12.0,
                        icono,
                    );
                    let galera = dibujo::linea(
                        ui.painter(),
                        texto,
                        egui::FontFamily::Proportional,
                        13.0,
                        color,
                        rect.width() - 42.0,
                    );
                    dibujo::a_la_izquierda(
                        ui.painter(),
                        rect.left() + 36.0,
                        rect.center().y,
                        galera,
                        color,
                    );
                    if resp.clicked() {
                        self.ir_a_seccion = Some(n);
                        self.seccion_ajustes = n;
                    }
                }
                ui.add_space(16.0);
                ui.label(
                    egui::RichText::new(format!("    Ascua {}", env!("CARGO_PKG_VERSION")))
                        .size(12.5)
                        .color(TEXT_SOFT),
                );
            });
    }

    fn tarjetas_ajustes(&mut self, ui: &mut egui::Ui, ancho: f32) {
        let idioma = i18n::idioma();
        // Se edita una copia y después se guarda lo que haya cambiado.
        let mut draft = self.settings.clone();
        // La columna puede estar plegada por la variable de depuración.
        let plegada = self.columna_plegada();
        draft.column_collapsed = plegada;
        // Lo mismo con el asistente.
        let asistente = self.asistente();
        draft.assistant = asistente;
        let env = self.env.clone();
        let usuario = self.carpeta_usuario.to_string_lossy().into_owned();
        let depuracion = self.carpeta_depuracion.clone();
        let estado = self.actualizador.estado();
        let fingido = self.actualizacion_fingida.clone();
        let sin_listas = self
            .adblock
            .as_ref()
            .is_some_and(|ab| ab.without_any_list());
        let ancho_ventana = self.ancho_ventana;
        let destino = self.ir_a_seccion.take();
        let rueda = ui.input(|i| i.smooth_scroll_delta.y != 0.0);
        let mut a_la_vista = 0;
        let mut buscar = false;
        let mut reiniciar = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                outline_controls(ui);
                ui.spacing_mut().item_spacing.y = 8.0;
                let arriba = ui.clip_rect().top();
                for (n, (nombre, _)) in SECCIONES.into_iter().enumerate() {
                    let rect = tarjeta(ui, ancho, t(nombre), |ui, titulo| match n {
                        0 => {
                            let fixed = env.language;
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 16.0;
                                // Fijado por el entorno: se enseña lo que manda.
                                let mut elegido = match fixed {
                                    Some(Idioma::Es) => AjusteIdioma::Es,
                                    Some(Idioma::En) => AjusteIdioma::En,
                                    None => draft.language,
                                };
                                for opcion in AjusteIdioma::ALL {
                                    let r = ui.add_enabled(
                                        fixed.is_none(),
                                        egui::RadioButton::new(
                                            elegido == opcion,
                                            opcion.label(idioma),
                                        ),
                                    );
                                    follow_focus(&r);
                                    if r.labelled_by(titulo).clicked() {
                                        elegido = opcion;
                                        draft.language = opcion;
                                    }
                                }
                            });
                            env_note(ui, fixed.is_some(), ENV_LANG);
                        }
                        1 => {
                            let group = ui.label(t(Texto::Buscador));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 16.0;
                                for engine in SearchEngine::ALL {
                                    let r = ui.radio_value(
                                        &mut draft.search_engine,
                                        engine,
                                        engine.label(idioma),
                                    );
                                    follow_focus(&r.labelled_by(group.id));
                                }
                            });
                            if draft.search_engine == SearchEngine::Custom {
                                ui.add_space(4.0);
                                let label = ui.label(t(Texto::PlantillaDeBusqueda));
                                let field = ui
                                    .add(
                                        egui::TextEdit::singleline(&mut draft.search_custom_url)
                                            .desired_width(ui.available_width().min(560.0))
                                            .hint_text(t(Texto::EjemploPlantilla)),
                                    )
                                    .labelled_by(label.id);
                                field_outline(ui, &field);
                                follow_focus(&field);
                                ui.weak(t(Texto::UsaMarcador));
                                if !is_valid_template(&draft.search_custom_url) {
                                    ui.colored_label(BRAND_HOT, t(Texto::PlantillaNoValida));
                                }
                            }
                        }
                        2 => {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 16.0;
                                let opciones = ASISTENTES
                                    .iter()
                                    .map(|a| (Ajuste::Elegido(a), a.nombre))
                                    .chain([(Ajuste::Ninguno, t(Texto::SinAsistente))]);
                                for (opcion, nombre) in opciones {
                                    let r = ui.radio_value(&mut draft.assistant, opcion, nombre);
                                    follow_focus(&r.labelled_by(titulo));
                                }
                            });
                            ui.weak(t(Texto::NotaAsistente));
                            if draft.assistant.activo() {
                                ui.weak("Ctrl+Shift+E");
                            }
                        }
                        3 => {
                            let fixed = depuracion.is_some();
                            let label = ui.label(t(Texto::CarpetaDeDestino));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().interact_size.y = ROW_HEIGHT;
                                let mut ruta = depuracion
                                    .clone()
                                    .unwrap_or_else(|| draft.download_dir.clone());
                                let field = ui
                                    .add_enabled(
                                        !fixed,
                                        egui::TextEdit::singleline(&mut ruta)
                                            .desired_width(
                                                (ui.available_width() - 120.0).min(560.0),
                                            )
                                            .margin(egui::Margin::symmetric(8, 5))
                                            .vertical_align(egui::Align::Center)
                                            .min_size(egui::vec2(0.0, ROW_HEIGHT))
                                            .hint_text(usuario.as_str()),
                                    )
                                    .labelled_by(label.id);
                                field_outline(ui, &field);
                                follow_focus(&field);
                                if !fixed && field.changed() {
                                    draft.download_dir = ruta;
                                }
                                let r = boton(
                                    ui,
                                    !fixed && !draft.download_dir.is_empty(),
                                    t(Texto::Restablecer),
                                    false,
                                );
                                follow_focus(&r);
                                if r.clicked() {
                                    draft.download_dir.clear();
                                }
                            });
                            if !fixed
                                && !draft.download_dir.is_empty()
                                && !carpeta_valida(&draft.download_dir)
                            {
                                ui.colored_label(
                                    BRAND_HOT,
                                    i18n::carpeta_no_existe(idioma, &usuario),
                                );
                            } else if !fixed && draft.download_dir.is_empty() {
                                ui.weak(t(Texto::CarpetaVacia));
                            }
                            env_note(ui, fixed, ENV_DEBUG_DOWNLOAD_DIR);
                        }
                        4 => {
                            let fixed = env.suspend_secs.is_some();
                            number_row(ui, |ui| {
                                let label = ui.label(t(Texto::SuspenderTras));
                                let mut secs = if fixed {
                                    env.suspend_secs(&draft)
                                } else {
                                    draft.suspend_secs
                                };
                                let sufijo = i18n::sufijo_segundos(idioma, secs);
                                let mut drag = egui::DragValue::new(&mut secs)
                                    .suffix(sufijo)
                                    .update_while_editing(false);
                                // Un valor de entorno puede salirse del rango: no recortarlo.
                                if !fixed {
                                    drag = drag.range(MIN_SUSPEND_SECS..=MAX_SUSPEND_SECS);
                                }
                                let r = ui.add_enabled(!fixed, drag).labelled_by(label.id);
                                follow_focus(&r);
                                if !fixed && r.changed() {
                                    draft.suspend_secs = secs;
                                }
                            });
                            env_note(ui, fixed, ENV_SUSPEND_SECS);

                            let fixed = env.adaptive_suspend.is_some();
                            let mut on = env.adaptive_suspend(&draft);
                            if checkbox(ui, !fixed, &mut on, t(Texto::SuspensionAdaptativa)) {
                                draft.adaptive_suspend = on;
                            }
                            env_note(ui, fixed, ENV_ADAPTIVE);

                            let fixed = env.adaptive_quality.is_some();
                            let mut on = env.adaptive_quality(&draft);
                            if checkbox(ui, !fixed, &mut on, t(Texto::CalidadAdaptativa)) {
                                draft.adaptive_quality = on;
                            }
                            env_note(ui, fixed, ENV_ADAPTIVE_QUALITY);

                            let fixed = env.renderer_limit.is_some();
                            number_row(ui, |ui| {
                                let label = ui.label(t(Texto::LimiteProcesos));
                                let mut limit = env
                                    .renderer_limit(&draft)
                                    .parse()
                                    .unwrap_or(draft.renderer_limit);
                                let mut drag =
                                    egui::DragValue::new(&mut limit).update_while_editing(false);
                                drag = drag.speed(0.1);
                                if !fixed {
                                    drag = drag.range(MIN_RENDERER_LIMIT..=MAX_RENDERER_LIMIT);
                                }
                                let r = ui.add_enabled(!fixed, drag).labelled_by(label.id);
                                follow_focus(&r);
                                if !fixed && r.changed() {
                                    draft.renderer_limit = limit;
                                }
                            });
                            ui.weak(t(Texto::AlReiniciar));
                            env_note(ui, fixed, ENV_RENDERER_LIMIT);
                        }
                        5 => {
                            checkbox(
                                ui,
                                true,
                                &mut draft.youtube_adblock,
                                t(Texto::BloquearYoutube),
                            );
                            ui.weak(t(Texto::NotaYoutube));

                            let fixed = env.update_filter_lists.is_some();
                            let mut on = env.update_filter_lists(&draft);
                            if checkbox(ui, !fixed, &mut on, t(Texto::ActualizarListas)) {
                                draft.update_filter_lists = on;
                            }
                            env_note(ui, fixed, ENV_NO_FILTER_UPDATE);
                            ui.weak(t(Texto::NotaListas));
                            if sin_listas {
                                ui.colored_label(BRAND_HOT, t(Texto::SinListas));
                            }
                        }
                        6 => {
                            let fixed = env.auto_update.is_some();
                            let mut on = env.auto_update(&draft);
                            if checkbox(ui, !fixed, &mut on, t(Texto::ActualizarAutomaticamente)) {
                                draft.auto_update = on;
                            }
                            env_note(ui, fixed, ENV_NO_UPDATE);
                            ui.label(i18n::version_actual(idioma, env!("CARGO_PKG_VERSION")));
                            ui.label(texto_pintado(idioma, fingido.as_ref(), &estado, on));
                            ui.horizontal(|ui| {
                                let r = boton(
                                    ui,
                                    puede_buscar(&estado, on),
                                    t(Texto::BuscarAhora),
                                    false,
                                );
                                follow_focus(&r);
                                buscar = r.clicked();
                                if estado.version_lista().is_some() {
                                    let r = boton(ui, true, t(Texto::ReiniciarYActualizar), false);
                                    follow_focus(&r);
                                    reiniciar = r.clicked();
                                }
                            });
                            ui.weak(t(Texto::NotaActualizaciones));
                        }
                        _ => columna(ui, &mut draft, ancho_ventana),
                    });
                    if destino == Some(n) {
                        ui.scroll_to_rect(rect, Some(egui::Align::TOP));
                    }
                    if rect.top() <= arriba + 60.0 {
                        a_la_vista = n;
                    }
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(i18n::acerca_de(
                        idioma,
                        env!("CARGO_PKG_VERSION"),
                        &storage::data_dir(),
                    ))
                    .size(12.0)
                    .color(TEXT_SOFT),
                );
                ui.add_space(16.0);
            });
        if rueda {
            self.seccion_ajustes = a_la_vista;
        }

        let cambia_columna = draft.column_collapsed != plegada;
        if !cambia_columna {
            draft.column_collapsed = self.settings.column_collapsed;
        } else {
            self.columna_forzada = None;
        }
        if draft.assistant == asistente {
            draft.assistant = self.settings.assistant;
        } else {
            self.panel.forzado = None;
        }
        let changed: Vec<Key> = Key::ALL
            .into_iter()
            .filter(|&k| draft.value_of(k) != self.settings.value_of(k))
            .collect();
        if !changed.is_empty() {
            self.commit_settings(draft, &changed);
        }
        if buscar {
            self.actualizador.buscar_ahora();
        }
        if reiniciar {
            self.reiniciar_para_actualizar(ui.ctx());
        }
    }
}

/// Plegar la columna; en una ventana que no llega, se pliega sola.
fn columna(ui: &mut egui::Ui, draft: &mut Settings, ancho_ventana: f32) {
    let manda_el_ancho = ancho_ventana < UMBRAL_PLEGADA;
    let mut on = draft.column_collapsed || ancho_ventana < UMBRAL_OCULTA;
    if checkbox(ui, !manda_el_ancho, &mut on, t(Texto::PlegarColumnaAjuste)) {
        draft.column_collapsed = on;
    }
    if manda_el_ancho {
        ui.weak(t(Texto::ColumnaAutomatica));
    } else {
        ui.weak("Ctrl+Shift+L");
    }
}

/// Tarjeta de una sección. El contenido recibe el id del título, para que los
/// controles se anuncien con él.
fn tarjeta(
    ui: &mut egui::Ui,
    ancho: f32,
    titulo: &str,
    contenido: impl FnOnce(&mut egui::Ui, egui::Id),
) -> Rect {
    egui::Frame::new()
        .fill(AJUSTES_TARJETA)
        .stroke(egui::Stroke::new(1.0, AJUSTES_LINEA))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width((ancho - 42.0).max(0.0));
            let titulo = ui.label(
                egui::RichText::new(titulo)
                    .family(peso_negrita())
                    .size(15.0),
            );
            contenido(ui, titulo.id);
        })
        .response
        .rect
}

/// Casilla (deshabilitable). Devuelve true si el usuario la cambió.
fn checkbox(ui: &mut egui::Ui, enabled: bool, value: &mut bool, label: &str) -> bool {
    let r = ui
        .scope(|ui| {
            // Con el radio de esquina del tema, la casilla parecería un botón de opción.
            let marcada = *value;
            let v = ui.visuals_mut();
            let w = &mut v.widgets;
            for state in [
                &mut w.noninteractive,
                &mut w.inactive,
                &mut w.hovered,
                &mut w.active,
            ] {
                state.corner_radius = 4.into();
                if marcada {
                    state.bg_fill = BRASA;
                    state.fg_stroke.color = BRAND_CARBON;
                    state.bg_stroke = egui::Stroke::NONE;
                }
            }
            // El texto no hereda el carbón de la marca.
            let texto = egui::RichText::new(label).color(INK);
            ui.add_enabled(enabled, egui::Checkbox::new(value, texto))
        })
        .inner;
    follow_focus(&r);
    r.changed()
}

/// Casillas, botones de opción y números con contorno: con los colores del tema
/// apenas se distinguen del fondo del panel.
fn outline_controls(ui: &mut egui::Ui) {
    let idle = &mut ui.visuals_mut().widgets.inactive;
    idle.bg_fill = SURFACE_FIELD;
    idle.weak_bg_fill = SURFACE_FIELD;
    idle.bg_stroke = egui::Stroke::new(1.0, TEXT_DORMANT);
}

/// Fila "etiqueta + control numérico", ambos centrados en la misma línea. Si no
/// caben, el control baja: una fila que se sale ensancha toda la tarjeta.
fn number_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().interact_size.y = ROW_HEIGHT;
        ui.set_min_height(ROW_HEIGHT);
        add(ui);
    });
}

fn env_note(ui: &mut egui::Ui, fixed: bool, name: &str) {
    if fixed {
        ui.weak(i18n::fijado_por_entorno(i18n::idioma(), name));
    }
}

/// Al llegar con Tab a un control fuera de la vista, desplazarse hasta él.
fn follow_focus(response: &egui::Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}
