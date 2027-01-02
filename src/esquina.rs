//! Esquinas superiores redondeadas de una vista (la página y el panel del
//! asistente). El WebView es una ventana nativa rectangular, así que encima de
//! su rincón va una ventana hija en capas con el color de la franja fuera del
//! cuarto de círculo y transparente dentro. El ratón la atraviesa y no toma el
//! foco.
//!
//! La vista lleva alrededor un borde fino que va fuera de su rectángulo. Las
//! rectas las pinta egui (`borde_pagina`); el arco, esta máscara, que por eso
//! sobresale de la vista el grosor del borde por arriba y por su lado.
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
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GetClassNameW, GetWindow,
    HTTRANSPARENT, HWND_TOP, MA_NOACTIVATE, RegisterClassW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE,
    SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_MOUSEACTIVATE, WM_NCHITTEST,
    WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOPARENTNOTIFY,
    WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};

use crate::diagnostico;

/// Radio de la esquina en píxeles lógicos.
const RADIO: f32 = 10.0;

/// Radio de la esquina y grosor del borde en píxeles físicos.
pub(crate) fn medidas(escala: f32) -> (u32, u32) {
    let radio = (RADIO * escala).round() as u32;
    (radio, (escala.floor() as u32).max(1))
}
const CLASE: PCWSTR = w!("AscuaEsquina");

/// Qué esquina superior de la vista tapa.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Lado {
    Izquierda,
    Derecha,
}

/// Dónde va la máscara, dada la esquina de la vista.
fn posicion(x: i32, y: i32, lado: Lado, radio: u32, grosor: u32) -> (i32, i32) {
    let dx = match lado {
        Lado::Izquierda => grosor,
        Lado::Derecha => radio,
    };
    (x - dx as i32, y - grosor as i32)
}

/// Lo que determina los píxeles de la máscara.
#[derive(Clone, Copy, PartialEq)]
struct Dibujo {
    radio: u32,
    grosor: u32,
    fondo: egui::Color32,
    borde: egui::Color32,
    esquina: Lado,
}

impl Dibujo {
    fn lado(self) -> u32 {
        self.radio + self.grosor
    }
}

/// La máscara. Se crea la primera vez que hace falta.
#[derive(Default)]
pub(crate) struct Esquina {
    ventana: Option<HWND>,
    /// No se pudo crear o pintar: no se vuelve a intentar.
    fallida: bool,
    /// Posición y lado aplicados.
    puesta: Option<(i32, i32, u32)>,
    /// Lo que hay pintado.
    pintada: Option<Dibujo>,
    visible: bool,
}

impl Esquina {
    /// Llamar en cada cuadro, después de colocar la vista. `x` e `y` son la
    /// esquina `lado` de la vista en píxeles físicos del área cliente.
    /// `colores` son el de fuera de la vista y el de su borde.
    pub(crate) fn colocar(
        &mut self,
        padre: HWND,
        (x, y): (i32, i32),
        lado: Lado,
        escala: f32,
        colores: (egui::Color32, egui::Color32),
        visible: bool,
    ) {
        if self.fallida || (self.ventana.is_none() && !visible) {
            return;
        }
        let (radio, grosor) = medidas(escala);
        let dibujo = Dibujo {
            radio,
            grosor,
            fondo: colores.0,
            borde: colores.1,
            esquina: lado,
        };
        let (x, y) = posicion(x, y, lado, radio, grosor);
        let puesta = (x, y, dibujo.lado());
        if let Err(e) = self.aplicar(padre, puesta, dibujo, visible) {
            diagnostico::log(&format!("esquina: {e}"));
            self.destruir();
            self.fallida = true;
        }
    }

    fn aplicar(
        &mut self,
        padre: HWND,
        puesta: (i32, i32, u32),
        dibujo: Dibujo,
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
            if self.pintada != Some(dibujo) {
                pintar(h, dibujo)?;
                self.pintada = Some(dibujo);
            }
            // Una vista nueva nace por encima: hay que volver a ponerse arriba.
            let tapada = tapada(h);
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

/// Si hay encima algo que no sea otra máscara: entre ellas no se solapan, y
/// disputarse el primer puesto las recolocaría en cada cuadro.
///
/// # Safety
/// `h` debe ser una ventana válida del hilo actual.
unsafe fn tapada(h: HWND) -> bool {
    let mut actual = h;
    let mut clase = [0u16; 32];
    // SAFETY: recorrido de ventanas hermanas; el búfer es local.
    unsafe {
        while let Ok(previa) = GetWindow(actual, GW_HWNDPREV) {
            let n = GetClassNameW(previa, &mut clase);
            if clase[..n.max(0) as usize] != *CLASE.as_wide() {
                return true;
            }
            actual = previa;
        }
    }
    false
}

/// Qué parte de un píxel del rincón es fondo y qué parte borde (0 a 1); lo que
/// falte hasta 1 es página. El centro del cuarto de círculo es el vértice
/// inferior derecho de la máscara.
fn cobertura(x: u32, y: u32, radio: u32, grosor: u32) -> (f32, f32) {
    const M: u32 = 8;
    let dentro = radio as f32;
    let fuera = (radio + grosor) as f32;
    let (mut fondo, mut borde) = (0, 0);
    for j in 0..M {
        for i in 0..M {
            let dx = fuera - (x as f32 + (i as f32 + 0.5) / M as f32);
            let dy = fuera - (y as f32 + (j as f32 + 0.5) / M as f32);
            let d2 = dx * dx + dy * dy;
            if d2 > fuera * fuera {
                fondo += 1;
            } else if d2 > dentro * dentro {
                borde += 1;
            }
        }
    }
    let parte = |n: u32| n as f32 / (M * M) as f32;
    (parte(fondo), parte(borde))
}

/// Píxeles BGRA con alfa premultiplicado, de arriba abajo.
fn pixeles(dibujo: Dibujo) -> Vec<u8> {
    let lado = dibujo.lado();
    let mut p = Vec::with_capacity((lado * lado * 4) as usize);
    for y in 0..lado {
        for x in 0..lado {
            // La de la derecha es la de la izquierda en un espejo.
            let columna = match dibujo.esquina {
                Lado::Izquierda => x,
                Lado::Derecha => lado - 1 - x,
            };
            let (f, b) = cobertura(columna, y, dibujo.radio, dibujo.grosor);
            let v = |c: u8, d: u8| (f32::from(c) * f + f32::from(d) * b).round() as u8;
            let (c, d) = (dibujo.fondo, dibujo.borde);
            p.extend([
                v(c.b(), d.b()),
                v(c.g(), d.g()),
                v(c.r(), d.r()),
                v(255, 255),
            ]);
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
unsafe fn pintar(h: HWND, dibujo: Dibujo) -> windows::core::Result<()> {
    let lado = dibujo.lado();
    let datos = pixeles(dibujo);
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
    fn fondo_fuera_borde_en_el_arco_y_pagina_dentro() {
        assert_eq!(cobertura(0, 0, 10, 1), (1.0, 0.0));
        assert_eq!(cobertura(10, 10, 10, 1), (0.0, 0.0));
        let (fondo, borde) = cobertura(4, 3, 10, 1);
        assert!(borde > 0.0 && fondo + borde <= 1.0, "{fondo} {borde}");
    }

    #[test]
    fn el_arco_empalma_con_las_rectas() {
        for (radio, grosor) in [(10, 1), (13, 1), (15, 1), (20, 2)] {
            let lado = radio + grosor;
            // Abajo, la columna de fuera de la página es borde; lo de dentro, no.
            for x in 0..grosor {
                let (_, borde) = cobertura(x, lado - 1, radio, grosor);
                assert!(borde > 0.9, "{radio} {borde}");
            }
            assert!(cobertura(grosor, lado - 1, radio, grosor).1 < 0.1);
            // Y a la derecha, igual con la fila.
            for y in 0..grosor {
                assert!(cobertura(lado - 1, y, radio, grosor).1 > 0.9);
            }
        }
    }

    #[test]
    fn el_borde_mide_pixeles_enteros() {
        assert_eq!(medidas(1.0), (10, 1));
        assert_eq!(medidas(1.25), (13, 1));
        assert_eq!(medidas(1.5), (15, 1));
        assert_eq!(medidas(2.0), (20, 2));
    }

    #[test]
    fn la_esquina_derecha_es_el_espejo_de_la_izquierda() {
        let dibujo = |esquina| Dibujo {
            radio: 13,
            grosor: 1,
            fondo: egui::Color32::from_rgb(30, 20, 10),
            borde: egui::Color32::from_rgb(60, 50, 40),
            esquina,
        };
        let (a, b) = (
            pixeles(dibujo(Lado::Izquierda)),
            pixeles(dibujo(Lado::Derecha)),
        );
        let fila = |p: &[u8], y: usize| p[y * 56..(y + 1) * 56].to_vec();
        for y in 0..14 {
            let mut vuelta: Vec<[u8; 4]> = fila(&b, y)
                .chunks(4)
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect();
            vuelta.reverse();
            assert_eq!(fila(&a, y), vuelta.concat(), "fila {y}");
        }
        // Por fuera sobresale solo el grosor del borde.
        assert_eq!(posicion(100, 50, Lado::Izquierda, 13, 1), (99, 49));
        assert_eq!(posicion(100, 50, Lado::Derecha, 13, 1), (87, 49));
    }

    #[test]
    fn los_pixeles_van_premultiplicados_y_en_bgra() {
        let p = pixeles(Dibujo {
            radio: 10,
            grosor: 1,
            fondo: egui::Color32::from_rgb(30, 20, 10),
            borde: egui::Color32::from_rgb(60, 50, 40),
            esquina: Lado::Izquierda,
        });
        assert_eq!(p.len(), 11 * 11 * 4);
        assert_eq!(p[..4], [10, 20, 30, 255]);
        assert_eq!(p[p.len() - 4..], [0, 0, 0, 0]);
        for bgra in p.chunks(4) {
            assert!(bgra[..3].iter().all(|&c| c <= bgra[3]));
        }
    }
}
