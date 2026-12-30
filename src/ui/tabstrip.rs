use eframe::egui;

use crate::app::{Action, AscuaApp};
use crate::i18n::{self, Texto, t};
use crate::tabs;
use crate::ui::caption::BUTTONS_WIDTH;
use crate::ui::theme::{
    BRAND_CARBON, BRAND_PRIMARY, ICON_ADD, SURFACE_MENU, SURFACE_TAB_ACTIVE, TEXT_DORMANT,
    TEXT_PRIVATE, focus_ring,
};
use crate::ventana::{self, Area};

/// Zona arrastrable mínima entre el "+" y los botones de ventana.
const MIN_DRAG_WIDTH: f32 = 120.0;

/// Datos de render de una pestaña:
/// (idx, label, group, selected, favicon, suspended, loaded, private).
type TabRow = (
    usize,
    String,
    Option<u32>,
    bool,
    Option<egui::TextureHandle>,
    bool,
    bool,
    bool,
);

impl AscuaApp {
    /// Decodifica los favicons PNG que dejó WebView2 a texturas egui (una vez por cambio).
    pub(crate) fn decode_favicons(&mut self, ctx: &egui::Context) {
        for tab in self.tabs.tabs.iter_mut() {
            let png = tab.favicon_png.lock().unwrap().take();
            let Some(png) = png else { continue };
            if let Ok(img) = image::load_from_memory(&png) {
                let rgba = img
                    .resize_exact(32, 32, image::imageops::FilterType::Triangle)
                    .to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([32, 32], rgba.as_raw());
                self.favicon_seq += 1;
                tab.favicon = Some(ctx.load_texture(
                    format!("fav-{}", self.favicon_seq),
                    ci,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    pub(crate) fn draw_tabstrip(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        // Con barra de título propia la franja es el borde superior de la
        // ventana: a la derecha van los botones y queda sitio para arrastrar.
        let top = ui.max_rect().top();
        let right = ui.max_rect().right();
        let (buttons_w, drag_w) = if self.custom_titlebar {
            (BUTTONS_WIDTH, MIN_DRAG_WIDTH)
        } else {
            (0.0, 0.0)
        };
        let content_right = right - buttons_w;

        // Mismo margen que entre las dos filas y bajo la barra (item_spacing.y).
        ui.add_space(6.0);

        // Datos de render en locales para no tener self.tabs prestado dentro del
        // closure del ScrollArea (ahí se llama self.icon, que toma &self).
        let active = self.tabs.active;
        let just_switched = self.scroll_to_active;
        self.scroll_to_active = false;
        let rows: Vec<TabRow> = self
            .tabs
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    i,
                    t.label(),
                    t.group,
                    i == active,
                    t.favicon.clone(),
                    t.suspended,
                    t.live.is_some(),
                    t.private,
                )
            })
            .collect();
        let groups = self.tabs.groups_snapshot();
        let add_icon = self.icon(ICON_ADD, "+");

        let row = ui.horizontal(|ui| {
            let plus_w = 40.0;
            egui::ScrollArea::horizontal()
                .max_width(ventana::ancho_pestanas(
                    ui.available_width(),
                    buttons_w,
                    drag_w,
                    plus_w,
                ))
                .min_scrolled_width(0.0)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    // Con la fila llena, la rueda (vertical) la desplaza.
                    ui.style_mut().always_scroll_the_only_direction = true;
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        let mut shown_pill: std::collections::HashSet<u32> =
                            std::collections::HashSet::new();
                        for (i, label, group, selected, favicon, suspended, loaded, private) in
                            &rows
                        {
                            // Dormida = suspendida O nunca cargada (lazy): en ambos
                            // casos no gasta RAM, así que se muestra igual (gris/💤).
                            let dormant = *suspended || !*loaded;
                            // Pill del grupo, una vez, en su primera tab.
                            let collapsed = if let Some(gid) = group {
                                if !shown_pill.contains(gid) {
                                    shown_pill.insert(*gid);
                                    if let Some(g) = groups.iter().find(|g| g.id == *gid) {
                                        draw_group_pill(ui, g, count_group(&rows, *gid), pending);
                                    }
                                }
                                groups
                                    .iter()
                                    .find(|g| g.id == *gid)
                                    .map(|g| g.collapsed)
                                    .unwrap_or(false)
                            } else {
                                false
                            };
                            // Grupo colapsado: no dibujar sus tabs (salvo overlay activo).
                            if collapsed {
                                continue;
                            }

                            // Texto de la etiqueta según estado.
                            let text = if *selected {
                                let t = egui::RichText::new(label).strong();
                                if *private { t.color(TEXT_PRIVATE) } else { t }
                            } else if dormant {
                                egui::RichText::new(label).italics().color(TEXT_DORMANT)
                            } else if *private {
                                egui::RichText::new(label).color(TEXT_PRIVATE)
                            } else {
                                egui::RichText::new(label)
                            };
                            // Pill: fondo elevado en la activa; los demás transparentes.
                            let fill = if *selected {
                                SURFACE_TAB_ACTIVE
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            // La activa va recta por abajo para apoyar su línea.
                            let bottom_radius = if *selected { 0 } else { 7 };
                            let inner = egui::Frame::new()
                                .fill(fill)
                                .corner_radius(egui::CornerRadius {
                                    nw: 7,
                                    ne: 7,
                                    sw: bottom_radius,
                                    se: bottom_radius,
                                })
                                .inner_margin(egui::Margin {
                                    left: 9,
                                    right: 5,
                                    top: 4,
                                    bottom: 4,
                                })
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    // Marca de estado a la izquierda: favicon / 💤 / 🕶.
                                    if *private {
                                        ui.label(egui::RichText::new("🕶").size(13.0));
                                    } else if dormant {
                                        ui.label(
                                            egui::RichText::new("💤")
                                                .size(12.0)
                                                .color(TEXT_DORMANT),
                                        );
                                    } else if let Some(tex) = favicon {
                                        let src = egui::load::SizedTexture::from_handle(tex);
                                        ui.add(
                                            egui::Image::new(src)
                                                .fit_to_exact_size(egui::vec2(15.0, 15.0)),
                                        );
                                    }
                                    // Ancho natural (la etiqueta ya viene recortada):
                                    // truncar al hueco restante dejaba la última
                                    // pestaña sin sitio para su ✕.
                                    let lbl = ui.add(
                                        egui::Label::new(text).extend().sense(egui::Sense::click()),
                                    );
                                    let x = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("✕").size(10.0).weak(),
                                        )
                                        .frame(false),
                                    );
                                    (lbl, x)
                                });
                            if *selected {
                                // Dentro del rectángulo: no cambia el alto de la fila.
                                let mut line = inner.response.rect;
                                line.min.y = line.max.y - 2.0;
                                ui.painter().rect_filled(line, 0.0, BRAND_PRIMARY);
                            }
                            let (lbl, x) = inner.inner;
                            if (lbl.clicked() || inner.response.clicked()) && !*selected {
                                pending.push(Action::ActivateTab(*i));
                            }
                            if lbl.secondary_clicked() || inner.response.secondary_clicked() {
                                pending.push(Action::OpenTabMenu(*i));
                            }
                            if x.clicked() {
                                pending.push(Action::CloseTab(*i));
                            }
                            if *selected && just_switched {
                                inner.response.scroll_to_me(Some(egui::Align::Center));
                            }
                            ui.add_space(2.0);
                        }
                    });
                });

            let add = ui
                .button(add_icon)
                .on_hover_text(t(Texto::AyudaNuevaPestana));
            if add.clicked() {
                pending.push(Action::NewTab);
            }
            // Lo que sobra a la derecha del "+" es la zona de ayuda y avisos.
            self.hint_rect = Some(egui::Rect::from_x_y_ranges(
                add.rect.right() + 12.0..=content_right - 10.0,
                add.rect.y_range(),
            ));
            add.rect
        });

        if self.custom_titlebar {
            let bottom = row.response.rect.bottom();
            self.draw_window_buttons(
                ui,
                egui::Rect::from_min_max(egui::pos2(content_right, top), egui::pos2(right, bottom)),
                row.inner.center().y,
            );
            // Zona libre entre el "+" y los botones, en píxeles físicos.
            let ppp = ui.ctx().pixels_per_point();
            let px = |v: f32| (v * ppp).round() as i32;
            ventana::fijar_arrastre(Area {
                izquierda: px(row.inner.right() + 4.0),
                arriba: px(top),
                derecha: px(content_right),
                abajo: px(bottom),
            });
        }

        // Editor de nombre de grupo (fuera del tabstrip para evitar conflictos de borrow).
        if let Some(gid) = self.editing_group {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                ui.label(t(Texto::NombreDelGrupo));
                let resp = ui
                    .add(egui::TextEdit::singleline(&mut self.group_name_buf).desired_width(200.0));
                focus_ring(ui, &resp);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(t(Texto::Aceptar)).clicked() || enter {
                    pending.push(Action::RenameGroup(gid, self.group_name_buf.clone()));
                    self.editing_group = None;
                }
                if ui.button(t(Texto::Cancelar)).clicked() {
                    self.editing_group = None;
                }
            });
        }
    }

    /// Menú de pestaña, en el flujo (barra desplegable) — nunca lo tapa el WebView.
    pub(crate) fn draw_tab_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(idx) = self.tab_menu else { return };
        let Some(tab) = self.tabs.tabs.get(idx) else {
            self.tab_menu = None;
            return;
        };
        let is_active = idx == self.tabs.active;
        let loaded = tab.live.is_some();
        let suspended = tab.suspended;
        let cur_group = tab.group;
        let label = tab.label();
        let groups = self.tabs.groups_snapshot();
        let mut close = false;

        egui::Frame::group(ui.style())
            .fill(SURFACE_MENU)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let titulo = i18n::entrecomillar(i18n::idioma(), &label);
                    ui.label(egui::RichText::new(titulo).weak());
                    ui.separator();
                    if !is_active
                        && loaded
                        && !suspended
                        && ui.button(format!("💤 {}", t(Texto::Suspender))).clicked()
                    {
                        pending.push(Action::SuspendTab(idx));
                        close = true;
                    }
                    if !is_active && loaded && suspended && ui.button(t(Texto::Reanudar)).clicked()
                    {
                        pending.push(Action::ResumeTab(idx));
                        close = true;
                    }
                    if ui.button(t(Texto::NuevoGrupo)).clicked() {
                        pending.push(Action::NewGroup(idx));
                        close = true;
                    }
                    for g in &groups {
                        if Some(g.id) != cur_group && ui.button(format!("→ {}", g.name)).clicked()
                        {
                            pending.push(Action::AddToGroup(idx, g.id));
                            close = true;
                        }
                    }
                    if cur_group.is_some() && ui.button(t(Texto::QuitarDelGrupo)).clicked() {
                        pending.push(Action::UngroupTab(idx));
                        close = true;
                    }
                    if ui.button(t(Texto::CerrarPestana)).clicked() {
                        pending.push(Action::CloseTab(idx));
                        close = true;
                    }
                    ui.separator();
                    if ui.button("✕").on_hover_text(t(Texto::CerrarMenu)).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.tab_menu = None;
        }
    }

    /// Menú de grupo, en el flujo (renombrar/color/deshacer).
    pub(crate) fn draw_group_menu(&mut self, ui: &mut egui::Ui, pending: &mut Vec<Action>) {
        let Some(gid) = self.group_menu else { return };
        let Some(group) = self.tabs.group(gid) else {
            self.group_menu = None;
            return;
        };
        let name = group.name.clone();
        let mut close = false;
        egui::Frame::group(ui.style())
            .fill(SURFACE_MENU)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let titulo = i18n::titulo_grupo(i18n::idioma(), &name);
                    ui.label(egui::RichText::new(titulo).weak());
                    ui.separator();
                    if ui.button(t(Texto::Renombrar)).clicked() {
                        pending.push(Action::BeginRenameGroup(gid));
                        close = true;
                    }
                    ui.label(t(Texto::Color));
                    for c in tabs::GROUP_COLORS {
                        let swatch = egui::Color32::from_rgb(c[0], c[1], c[2]);
                        if ui
                            .add(egui::Button::new("     ").fill(swatch).corner_radius(4.0))
                            .clicked()
                        {
                            pending.push(Action::RecolorGroup(gid, *c));
                            close = true;
                        }
                    }
                    ui.separator();
                    if ui.button(t(Texto::DeshacerGrupo)).clicked() {
                        pending.push(Action::DeleteGroup(gid));
                        close = true;
                    }
                    if ui.button("✕").on_hover_text(t(Texto::CerrarMenu)).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.group_menu = None;
        }
    }
}

/// Cuenta cuántas filas pertenecen al grupo `gid`.
fn count_group(rows: &[TabRow], gid: u32) -> usize {
    rows.iter()
        .filter(|(_, _, g, _, _, _, _, _)| *g == Some(gid))
        .count()
}

/// Dibuja la "pill" de un grupo: color + nombre + contador. Click = colapsar;
/// click derecho = renombrar / color / deshacer.
fn draw_group_pill(
    ui: &mut egui::Ui,
    group: &tabs::TabGroup,
    count: usize,
    pending: &mut Vec<Action>,
) {
    let color = egui::Color32::from_rgb(group.color[0], group.color[1], group.color[2]);
    let arrow = if group.collapsed { "▸" } else { "▾" };
    let label = format!("{arrow} {} ({count})", group.name);
    // Texto negro o blanco según la luminancia del color del grupo.
    let lum = 0.299 * group.color[0] as f32
        + 0.587 * group.color[1] as f32
        + 0.114 * group.color[2] as f32;
    let fg = if lum > 150.0 {
        BRAND_CARBON
    } else {
        egui::Color32::WHITE
    };
    let text = egui::RichText::new(label).color(fg).strong();
    let resp = ui.add(egui::Button::new(text).fill(color).corner_radius(6.0));
    if resp.clicked() {
        pending.push(Action::ToggleGroup(group.id));
    }
    if resp.secondary_clicked() {
        pending.push(Action::OpenGroupMenu(group.id));
    }
    ui.add_space(2.0);
}
