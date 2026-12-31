//! Esquina superior izquierda redondeada de la página. El WebView es una ventana
//! nativa rectangular, así que encima de su rincón va una ventana hija en capas
//! con el color de la franja fuera del cuarto de círculo y transparente dentro.
//! El ratón la atraviesa y no toma el foco.
//!
//! Windows solo crea hijas en capas si el manifiesto del ejecutable declara
//! `supportedOS` (ver `build.rs`).

use eframe::egui;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GetWindow, HTTRANSPARENT,
    HWND_TOP, MA_NOACTIVATE, RegisterClassW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SetWindowPos,
    ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW,
    WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOPARENTNOTIFY,
    WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};

use crate::diagnostico;

/// Radio de la esquina en píxeles lógicos.
const RADIO: f32 = 10.0;
const CLASE: PCWSTR = w!("AscuaEsquina");

/// La máscara. Se crea la primera vez que hace falta.
#[derive(Default)]
pub(crate) struct Esquina {
    ventana: Option<HWND>,
    /// No se pudo crear o pintar: no se vuelve a intentar.
    fallida: bool,
    /// Posición y lado aplicados.
    puesta: Option<(i32, i32, u32)>,
    /// Lado y color de lo que hay pintado.
    pintada: Option<(u32, egui::Color32)>,
    visible: bool,
}

impl Esquina {
    /// Llamar en cada cuadro, después de colocar la vista. `x` e `y` son la
    /// esquina de la página en píxeles físicos del área cliente.
    pub(crate) fn colocar(
        &mut self,
        padre: HWND,
        x: i32,
        y: i32,
        escala: f32,
        color: egui::Color32,
        visible: bool,
    ) {
        if self.fallida || (self.ventana.is_none() && !visible) {
            return;
        }
        let lado = (RADIO * escala).round() as u32;
        if let Err(e) = self.aplicar(padre, (x, y, lado), color, visible) {
            diagnostico::log(&format!("esquina: {e}"));
            self.destruir();
            self.fallida = true;
        }
    }

    fn aplicar(
        &mut self,
        padre: HWND,
        puesta: (i32, i32, u32),
        color: egui::Color32,
        visible: bool,
    ) -> windows::core::Result<()> {
        let (x, y, lado) = puesta;
        // SAFETY: ventana propia, creada y usada solo en el hilo de la interfaz;
        // `padre` es la ventana viva de la aplicación.
        unsafe {
            let h = match self.ventana {
                Some(h) => h,
                None => {
                    let h = crear(padre)?;
                    self.ventana = Some(h);
                    h
                }
            };
            if self.pintada != Some((lado, color)) {
                pintar(h, lado, color)?;
                self.pintada = Some((lado, color));
            }
            // Una vista nueva nace por encima: hay que volver a ponerse arriba.
            let tapada = GetWindow(h, GW_HWNDPREV).is_ok();
            if tapada || self.puesta != Some(puesta) {
                SetWindowPos(
                    h,
                    Some(HWND_TOP),
                    x,
                    y,
                    lado as i32,
                    lado as i32,
                    SWP_NOACTIVATE,
                )?;
                self.puesta = Some(puesta);
            }
            if visible != self.visible {
                let _ = ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE });
                self.visible = visible;
            }
        }
        Ok(())
    }

    /// Al salir (y si falla): la ventana y su mapa de bits se liberan.
    pub(crate) fn destruir(&mut self) {
        if let Some(h) = self.ventana.take() {
            // SAFETY: ventana propia, en el hilo que la creó.
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        self.puesta = None;
        self.pintada = None;
        self.visible = false;
    }
}

/// Cuánto de un píxel del rincón queda FUERA del cuarto de círculo (0 a 1), para
/// un rincón superior izquierdo de `lado` píxeles.
fn cobertura(x: u32, y: u32, lado: u32) -> f32 {
    const M: u32 = 8;
    let r = lado as f32;
    let mut fuera = 0;
    for j in 0..M {
        for i in 0..M {
            let dx = r - (x as f32 + (i as f32 + 0.5) / M as f32);
            let dy = r - (y as f32 + (j as f32 + 0.5) / M as f32);
            if dx * dx + dy * dy > r * r {
                fuera += 1;
            }
        }
    }
    fuera as f32 / (M * M) as f32
}

/// Píxeles BGRA con alfa premultiplicado, de arriba abajo.
fn pixeles(lado: u32, color: egui::Color32) -> Vec<u8> {
    let mut p = Vec::with_capacity((lado * lado * 4) as usize);
    for y in 0..lado {
        for x in 0..lado {
            let a = cobertura(x, y, lado);
            let v = |c: u8| (f32::from(c) * a).round() as u8;
            p.extend([v(color.b()), v(color.g()), v(color.r()), v(255)]);
        }
    }
    p
}

/// # Safety
/// Solo la llama Windows, con los argumentos propios de cada mensaje.
unsafe extern "system" fn procedimiento(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: reenvío sin cambios.
        _ => unsafe { DefWindowProcW(h, msg, w, l) },
    }
}

/// # Safety
/// `padre` debe ser una ventana válida del hilo actual.
unsafe fn crear(padre: HWND) -> windows::core::Result<HWND> {
    let definicion = WNDCLASSW {
        lpfnWndProc: Some(procedimiento),
        lpszClassName: CLASE,
        ..Default::default()
    };
    // SAFETY: la definición es local y el nombre de clase, estático. Registrar
    // dos veces falla sin más: la clase ya sirve.
    unsafe {
        RegisterClassW(&definicion);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY,
            CLASE,
            None,
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            1,
            1,
            Some(padre),
            None,
            None,
            None,
        )
    }
}

/// # Safety
/// `h` debe ser una ventana en capas válida.
unsafe fn pintar(h: HWND, lado: u32, color: egui::Color32) -> windows::core::Result<()> {
    let datos = pixeles(lado, color);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: lado as i32,
            biHeight: -(lado as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: DC y DIB propios, liberados antes de salir; `bits` apunta a
    // `lado*lado*4` bytes, justo lo que se copia.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let mapa = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(mapa) => mapa,
            Err(e) => {
                let _ = DeleteDC(dc);
                return Err(e);
            }
        };
        std::ptr::copy_nonoverlapping(datos.as_ptr(), bits.cast::<u8>(), datos.len());
        let previo = SelectObject(dc, mapa.into());
        let mezcla = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let tam = SIZE {
            cx: lado as i32,
            cy: lado as i32,
        };
        let origen = POINT::default();
        let resultado = UpdateLayeredWindow(
            h,
            None,
            None,
            Some(&tam),
            Some(dc),
            Some(&origen),
            COLORREF(0),
            Some(&mezcla),
            ULW_ALPHA,
        );
        SelectObject(dc, previo);
        let _ = DeleteObject(mapa.into());
        let _ = DeleteDC(dc);
        resultado
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rincon_opaco_fuera_y_transparente_dentro() {
        assert_eq!(cobertura(0, 0, 10), 1.0);
        assert_eq!(cobertura(9, 9, 10), 0.0);
        let medio = cobertura(3, 2, 10);
        assert!(medio > 0.0 && medio < 1.0, "{medio}");
    }

    #[test]
    fn los_pixeles_van_premultiplicados_y_en_bgra() {
        let color = egui::Color32::from_rgb(30, 20, 10);
        let p = pixeles(10, color);
        assert_eq!(p.len(), 400);
        assert_eq!(p[..4], [10, 20, 30, 255]);
        assert_eq!(p[396..], [0, 0, 0, 0]);
        for bgra in p.chunks(4) {
            assert!(bgra[..3].iter().all(|&c| c <= bgra[3]));
        }
    }
}
