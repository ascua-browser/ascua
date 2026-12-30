//! Botones de ventana (minimizar, maximizar/restaurar, cerrar) de la barra de
//! título propia. Ver `ventana.rs`.

use eframe::egui;
use egui::emath::GuiRounding as _;

use crate::app::AscuaApp;
use crate::i18n::{Texto, t};
use crate::ui::theme::{BRAND_INK, SURFACE_TAB_ACTIVE};

/// Ancho de cada botón de ventana, en píxeles lógicos.
const BUTTON_WIDTH: f32 = 46.0;
/// Ancho total de los tres botones.
pub(crate) const BUTTONS_WIDTH: f32 = 3.0 * BUTTON_WIDTH;
const CLOSE_HOVER: egui::Color32 = egui::Color32::from_rgb(0xc4, 0x2b, 0x1c);
/// Lado del dibujo de cada icono.
const ICON_SIZE: f32 = 10.0;

#[derive(Clone, Copy, PartialEq)]
enum WindowButton {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl WindowButton {
    fn label(self) -> &'static str {
        match self {
            Self::Minimize => t(Texto::Minimizar),
            Self::Maximize => t(Texto::Maximizar),
            Self::Restore => t(Texto::Restaurar),
            Self::Close => t(Texto::Cerrar),
        }
    }

    fn command(self) -> egui::ViewportCommand {
        match self {
            Self::Minimize => egui::ViewportCommand::Minimized(true),
            Self::Maximize => egui::ViewportCommand::Maximized(true),
            Self::Restore => egui::ViewportCommand::Maximized(false),
            Self::Close => egui::ViewportCommand::Close,
        }
    }
}

impl AscuaApp {
    /// Dibuja los tres botones llenando `area` (pegada a la esquina superior
    /// derecha de la ventana). `icon_y` es el centro de las pestañas: los iconos
    /// van a su altura aunque el botón llegue hasta el borde superior.
    pub(crate) fn draw_window_buttons(&mut self, ui: &mut egui::Ui, area: egui::Rect, icon_y: f32) {
        let maximized = self.hwnd.is_some_and(crate::ventana::maximizada);
        let middle = if maximized {
            WindowButton::Restore
        } else {
            WindowButton::Maximize
        };
        let buttons = [WindowButton::Minimize, middle, WindowButton::Close];
        for (n, button) in buttons.into_iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                egui::pos2(area.left() + n as f32 * BUTTON_WIDTH, area.top()),
                egui::vec2(BUTTON_WIDTH, area.height()),
            );
            // El id no depende del estado, para no perder el clic al alternar.
            let resp = ui.interact(
                rect,
                ui.id().with(("window_button", n)),
                egui::Sense::click(),
            );
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, button.label())
            });
            let mut color = BRAND_INK;
            if resp.hovered() {
                let fill = if button == WindowButton::Close {
                    color = egui::Color32::WHITE;
                    CLOSE_HOVER
                } else {
                    SURFACE_TAB_ACTIVE
                };
                ui.painter().rect_filled(rect, 0.0, fill);
            }
            paint_icon(ui, button, egui::pos2(rect.center().x, icon_y), color);
            if resp.on_hover_text(button.label()).clicked() {
                ui.ctx().send_viewport_cmd(button.command());
            }
        }
    }
}

/// Iconos de trazo fino, como los nativos.
fn paint_icon(ui: &egui::Ui, button: WindowButton, center: egui::Pos2, color: egui::Color32) {
    let painter = ui.painter();
    let stroke = egui::Stroke::new(1.0, color);
    let center = center.round_to_pixel_center(ui.ctx().pixels_per_point());
    let square = egui::Rect::from_center_size(center, egui::vec2(ICON_SIZE, ICON_SIZE));
    let outline = |rect: egui::Rect| {
        painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Middle);
    };
    match button {
        WindowButton::Minimize => {
            painter.line_segment([square.left_center(), square.right_center()], stroke);
        }
        WindowButton::Maximize => outline(square),
        WindowButton::Restore => {
            // Cuadrado delantero abajo a la izquierda y, detrás, los dos lados
            // que asoman del otro.
            outline(egui::Rect::from_min_max(
                square.min + egui::vec2(0.0, 2.0),
                square.max - egui::vec2(2.0, 0.0),
            ));
            painter.line(
                vec![
                    square.min + egui::vec2(2.0, 2.0),
                    square.min + egui::vec2(2.0, 0.0),
                    square.right_top(),
                    square.max - egui::vec2(0.0, 2.0),
                    square.max - egui::vec2(2.0, 2.0),
                ],
                stroke,
            );
        }
        WindowButton::Close => {
            painter.line_segment([square.left_top(), square.right_bottom()], stroke);
            painter.line_segment([square.right_top(), square.left_bottom()], stroke);
        }
    }
}
