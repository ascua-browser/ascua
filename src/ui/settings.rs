//! Panel "Ajustes". Cada cambio se guarda y se aplica al momento.

use eframe::egui;

use crate::app::AscuaApp;
use crate::downloads::{ENV_DEBUG_DOWNLOAD_DIR, carpeta_valida};
use crate::settings::{
    ENV_ADAPTIVE, ENV_ADAPTIVE_QUALITY, ENV_RENDERER_LIMIT, ENV_SUSPEND_SECS, Key,
    MAX_RENDERER_LIMIT, MAX_SUSPEND_SECS, MIN_RENDERER_LIMIT, MIN_SUSPEND_SECS, SearchEngine,
    is_valid_template,
};
use crate::storage;
use crate::ui::theme::{BRAND_HOT, SURFACE_FIELD, TEXT_DORMANT, field_outline};

/// Alto de las filas con control numérico.
const ROW_HEIGHT: f32 = 28.0;

impl AscuaApp {
    pub(crate) fn overlay_settings(&mut self, ui: &mut egui::Ui) {
        if Self::overlay_header(ui, "Ajustes") {
            self.show_settings = false;
        }
        // Se edita una copia y después se guarda lo que haya cambiado.
        let mut draft = self.settings.clone();
        let env = self.env.clone();
        let usuario = self.carpeta_usuario.to_string_lossy().into_owned();
        let depuracion = self.carpeta_depuracion.clone();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // La columna de los paneles centra; un formulario va a la izquierda.
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    outline_controls(ui);
                    section(ui, "Búsqueda");
                    let group = ui.label("Buscador");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for engine in SearchEngine::ALL {
                            let r =
                                ui.radio_value(&mut draft.search_engine, engine, engine.label());
                            follow_focus(&r.labelled_by(group.id));
                        }
                    });
                    if draft.search_engine == SearchEngine::Custom {
                        ui.add_space(4.0);
                        let label = ui.label("Plantilla de búsqueda");
                        let field = ui
                            .add(
                                egui::TextEdit::singleline(&mut draft.search_custom_url)
                                    .desired_width(ui.available_width().min(560.0))
                                    .hint_text("https://ejemplo.com/buscar?q=%s"),
                            )
                            .labelled_by(label.id);
                        field_outline(ui, &field);
                        follow_focus(&field);
                        ui.weak("Usa %s donde va la búsqueda");
                        if !is_valid_template(&draft.search_custom_url) {
                            ui.colored_label(
                                BRAND_HOT,
                                "Plantilla no válida: debe empezar por https:// o http:// y \
                                 contener %s una sola vez. Mientras tanto se usa DuckDuckGo.",
                            );
                        }
                    }

                    section(ui, "Descargas");
                    let fixed = depuracion.is_some();
                    let label = ui.label("Carpeta de destino");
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
                            egui::Button::new("Restablecer"),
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
                            format!(
                                "La carpeta no existe o no es un directorio. Mientras tanto se \
                                 usa {usuario}"
                            ),
                        );
                    } else if !fixed && draft.download_dir.is_empty() {
                        ui.weak("Vacío: se usa tu carpeta Descargas");
                    }
                    env_note(ui, fixed, ENV_DEBUG_DOWNLOAD_DIR);

                    section(ui, "Rendimiento");
                    let fixed = env.suspend_secs.is_some();
                    number_row(ui, |ui| {
                        let label = ui.label("Suspender las pestañas inactivas tras");
                        let mut secs = if fixed {
                            env.suspend_secs(&draft)
                        } else {
                            draft.suspend_secs
                        };
                        let mut drag = egui::DragValue::new(&mut secs)
                            .suffix(" segundos")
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
                    if checkbox(
                        ui,
                        !fixed,
                        &mut on,
                        "Suspensión adaptativa según la memoria del sistema",
                    ) {
                        draft.adaptive_suspend = on;
                    }
                    env_note(ui, fixed, ENV_ADAPTIVE);

                    let fixed = env.adaptive_quality.is_some();
                    let mut on = env.adaptive_quality(&draft);
                    if checkbox(ui, !fixed, &mut on, "Calidad de imagen adaptativa") {
                        draft.adaptive_quality = on;
                    }
                    env_note(ui, fixed, ENV_ADAPTIVE_QUALITY);

                    let fixed = env.renderer_limit.is_some();
                    number_row(ui, |ui| {
                        let label = ui.label("Límite de procesos de página");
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
                    ui.weak("Se aplica al reiniciar Ascua");
                    env_note(ui, fixed, ENV_RENDERER_LIMIT);

                    section(ui, "Bloqueo de anuncios");
                    checkbox(
                        ui,
                        true,
                        &mut draft.youtube_adblock,
                        "Bloquear anuncios en YouTube",
                    );
                    ui.weak(
                        "Se aplica al recargar la página. El filtrado de red de las listas \
                         sigue activo.",
                    );

                    ui.add_space(24.0);
                    ui.separator();
                    ui.weak(format!(
                        "Ascua {} · Datos en {}",
                        env!("CARGO_PKG_VERSION"),
                        storage::data_dir()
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
        ui.weak(format!("Fijado por la variable de entorno {name}"));
    }
}

/// Al llegar con Tab a un control fuera de la vista, desplazarse hasta él.
fn follow_focus(response: &egui::Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}
