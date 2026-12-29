//! Panel "Ajustes". Cada cambio se guarda y se aplica al momento.

use eframe::egui;

use crate::app::AscuaApp;
use crate::downloads::{ENV_DEBUG_DOWNLOAD_DIR, carpeta_valida};
use crate::i18n::{self, Idioma, Texto, t};
use crate::settings::{
    AjusteIdioma, ENV_ADAPTIVE, ENV_ADAPTIVE_QUALITY, ENV_LANG, ENV_NO_FILTER_UPDATE,
    ENV_NO_UPDATE, ENV_RENDERER_LIMIT, ENV_SUSPEND_SECS, Key, MAX_RENDERER_LIMIT, MAX_SUSPEND_SECS,
    MIN_RENDERER_LIMIT, MIN_SUSPEND_SECS, SearchEngine, is_valid_template,
};
use crate::storage;
use crate::ui::theme::{BRAND_HOT, SURFACE_FIELD, TEXT_DORMANT, field_outline};
use crate::update::{puede_buscar, texto_estado};

/// Alto de las filas con control numérico.
const ROW_HEIGHT: f32 = 28.0;

impl AscuaApp {
    pub(crate) fn overlay_settings(&mut self, ui: &mut egui::Ui) {
        if Self::overlay_header(ui, t(Texto::Ajustes)) {
            self.show_settings = false;
        }
        let idioma = i18n::idioma();
        // Se edita una copia y después se guarda lo que haya cambiado.
        let mut draft = self.settings.clone();
        let env = self.env.clone();
        let usuario = self.carpeta_usuario.to_string_lossy().into_owned();
        let depuracion = self.carpeta_depuracion.clone();
        let estado = self.actualizador.estado();
        let sin_listas = self
            .adblock
            .as_ref()
            .is_some_and(|ab| ab.without_any_list());
        let mut buscar = false;
        let mut reiniciar = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // La columna de los paneles centra; un formulario va a la izquierda.
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    outline_controls(ui);
                    let titulo = ui.scope(|ui| section(ui, t(Texto::SeccionIdioma)));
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
                                egui::RadioButton::new(elegido == opcion, opcion.label(idioma)),
                            );
                            follow_focus(&r);
                            if r.labelled_by(titulo.response.id).clicked() {
                                elegido = opcion;
                                draft.language = opcion;
                            }
                        }
                    });
                    env_note(ui, fixed.is_some(), ENV_LANG);

                    section(ui, t(Texto::SeccionBusqueda));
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

                    section(ui, t(Texto::Descargas));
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
                                    .desired_width((ui.available_width() - 120.0).min(560.0))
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
                        let r = ui.add_enabled(
                            !fixed && !draft.download_dir.is_empty(),
                            egui::Button::new(t(Texto::Restablecer)),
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
                        ui.colored_label(BRAND_HOT, i18n::carpeta_no_existe(idioma, &usuario));
                    } else if !fixed && draft.download_dir.is_empty() {
                        ui.weak(t(Texto::CarpetaVacia));
                    }
                    env_note(ui, fixed, ENV_DEBUG_DOWNLOAD_DIR);

                    section(ui, t(Texto::SeccionRendimiento));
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
                        let mut drag = egui::DragValue::new(&mut limit).update_while_editing(false);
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

                    section(ui, t(Texto::SeccionBloqueo));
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

                    section(ui, t(Texto::SeccionActualizaciones));
                    let fixed = env.auto_update.is_some();
                    let mut on = env.auto_update(&draft);
                    if checkbox(ui, !fixed, &mut on, t(Texto::ActualizarAutomaticamente)) {
                        draft.auto_update = on;
                    }
                    env_note(ui, fixed, ENV_NO_UPDATE);
                    ui.label(i18n::version_actual(idioma, env!("CARGO_PKG_VERSION")));
                    ui.label(texto_estado(idioma, &estado, on));
                    ui.horizontal(|ui| {
                        let r = ui.add_enabled(
                            puede_buscar(&estado, on),
                            egui::Button::new(t(Texto::BuscarAhora)),
                        );
                        follow_focus(&r);
                        buscar = r.clicked();
                        if estado.version_lista().is_some() {
                            let r = ui.button(t(Texto::ReiniciarYActualizar));
                            follow_focus(&r);
                            reiniciar = r.clicked();
                        }
                    });
                    ui.weak(t(Texto::NotaActualizaciones));

                    ui.add_space(24.0);
                    ui.separator();
                    ui.weak(i18n::acerca_de(
                        idioma,
                        env!("CARGO_PKG_VERSION"),
                        &storage::data_dir(),
                    ));
                });
            });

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

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(egui::RichText::new(title).strong().size(17.0));
    ui.add_space(4.0);
}

/// Casilla (deshabilitable). Devuelve true si el usuario la cambió.
fn checkbox(ui: &mut egui::Ui, enabled: bool, value: &mut bool, label: &str) -> bool {
    let r = ui
        .scope(|ui| {
            // Con el radio de esquina del tema, la casilla parecería un botón de opción.
            let w = &mut ui.visuals_mut().widgets;
            for state in [
                &mut w.noninteractive,
                &mut w.inactive,
                &mut w.hovered,
                &mut w.active,
            ] {
                state.corner_radius = 3.into();
            }
            ui.add_enabled(enabled, egui::Checkbox::new(value, label))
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

/// Fila "etiqueta + control numérico", ambos centrados en la misma línea.
fn number_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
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
