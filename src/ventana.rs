//! Barra de título propia: se conserva el marco nativo de Windows y se extiende
//! el área cliente sobre la barra de título subclasificando la ventana de eframe.
//! Así se mantienen sombra, esquinas redondeadas, animaciones y ajuste a bordes.
//!
//! Mensajes gestionados (el resto va intacto a `DefSubclassProc`, o sea a winit):
//! - `WM_NCCALCSIZE`: quita la barra de título y deja los bordes laterales e
//!   inferior; maximizada, compensa el marco que sobresale y deja libre el borde
//!   de una barra de tareas con ocultación automática.
//! - `WM_NCHITTEST`: borde superior de redimensionado y zona de arrastre.
//! - `WM_DPICHANGED`: winit calcula el alto nuevo contando una barra de título
//!   que ya no existe; se descuenta después.
//! - `WM_NCDESTROY`: retira la subclase.
//!
//! Salida de emergencia: `ASCUA_NATIVE_TITLEBAR=1` arranca sin subclase ni
//! botones propios, con la barra de título nativa y la disposición anterior.

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, DefSubclassProc,
    RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowRect, HTCAPTION, HTCLIENT,
    HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed, NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CYSIZEFRAME,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_DPICHANGED, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
};

const ID_SUBCLASE: usize = 0x4153_4355; // "ASCU"
/// Píxeles que se dejan libres para que asome una barra de tareas oculta.
const HUECO_BARRA_OCULTA: i32 = 2;

/// Rectángulo arrastrable en píxeles físicos del área cliente
/// (izquierda, arriba, derecha, abajo). Lo escribe la interfaz en cada cuadro.
static ARRASTRE: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
/// Último DPI visto, para saber si winit redimensionó en `WM_DPICHANGED`.
static DPI: AtomicU32 = AtomicU32::new(0);

/// Zona de la ventana bajo un punto del área cliente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Zona {
    BordeSuperior,
    EsquinaSuperiorIzquierda,
    EsquinaSuperiorDerecha,
    Titulo,
    Cliente,
}

/// Rectángulo en píxeles físicos; `derecha` y `abajo` quedan fuera.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) izquierda: i32,
    pub(crate) arriba: i32,
    pub(crate) derecha: i32,
    pub(crate) abajo: i32,
}

impl Area {
    fn contiene(&self, x: i32, y: i32) -> bool {
        x >= self.izquierda && x < self.derecha && y >= self.arriba && y < self.abajo
    }
}

/// Prueba de impacto de un punto que ya está dentro del área cliente.
pub(crate) fn zona(
    ancho: i32,
    maximizada: bool,
    borde: i32,
    arrastre: Area,
    x: i32,
    y: i32,
) -> Zona {
    if !maximizada && y < borde {
        // La esquina es algo más ancha que el borde para acertarla mejor.
        return if x < borde * 2 {
            Zona::EsquinaSuperiorIzquierda
        } else if x >= ancho - borde * 2 {
            Zona::EsquinaSuperiorDerecha
        } else {
            Zona::BordeSuperior
        };
    }
    if arrastre.contiene(x, y) {
        Zona::Titulo
    } else {
        Zona::Cliente
    }
}

/// Ancho que les queda a las pestañas en la franja, sin contar el botón "+".
pub(crate) fn ancho_pestanas(total: f32, botones: f32, arrastre_min: f32, mas: f32) -> f32 {
    (total - botones - arrastre_min - mas).max(0.0)
}

/// Publica la zona arrastrable de este cuadro (píxeles físicos).
pub(crate) fn fijar_arrastre(area: Area) {
    let valores = [area.izquierda, area.arriba, area.derecha, area.abajo];
    for (celda, v) in ARRASTRE.iter().zip(valores) {
        celda.store(v, Ordering::Relaxed);
    }
}

fn arrastre() -> Area {
    let [i, a, d, b] = std::array::from_fn(|n| ARRASTRE[n].load(Ordering::Relaxed));
    Area {
        izquierda: i,
        arriba: a,
        derecha: d,
        abajo: b,
    }
}

pub(crate) fn maximizada(hwnd: HWND) -> bool {
    // SAFETY: consulta sin punteros; con un HWND inválido devuelve FALSE.
    unsafe { IsZoomed(hwnd).as_bool() }
}

/// Instala la subclase (una sola vez) y fuerza el recálculo del marco.
/// Debe llamarse desde el hilo que creó la ventana. `false` si no se pudo: la
/// app se queda entonces con la barra de título nativa.
pub(crate) fn instalar(hwnd: HWND) -> bool {
    if DPI.load(Ordering::Relaxed) != 0 {
        return true;
    }
    // SAFETY: `hwnd` es la ventana viva de eframe y estamos en su hilo. La
    // subclase no recibe datos de referencia (dwrefdata = 0): solo usa estáticos.
    unsafe {
        DPI.store(GetDpiForWindow(hwnd), Ordering::Relaxed);
        if !SetWindowSubclass(hwnd, Some(subclase), ID_SUBCLASE, 0).as_bool() {
            DPI.store(0, Ordering::Relaxed);
            return false;
        }
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    true
}

/// Grosor del marco de redimensionado vertical para el DPI de la ventana.
///
/// # Safety
/// `hwnd` debe ser una ventana válida.
unsafe fn grosor_borde(hwnd: HWND) -> i32 {
    // SAFETY: consultas sin punteros sobre una ventana válida.
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// Maximizada y con una barra de tareas oculta en algún borde del monitor, deja
/// ese borde libre; si no, Windows la trata como pantalla completa y no asoma.
///
/// # Safety
/// `hwnd` debe ser una ventana válida.
unsafe fn dejar_asomar_barra_oculta(hwnd: HWND, cliente: &mut RECT) {
    // SAFETY: las estructuras son locales, con su `cbSize`, y viven durante la llamada.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        for borde in [ABE_LEFT, ABE_TOP, ABE_RIGHT, ABE_BOTTOM] {
            let mut datos = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                uEdge: borde,
                rc: info.rcMonitor,
                ..Default::default()
            };
            if SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut datos) == 0 {
                continue;
            }
            // Solo estorba si el área cliente llega hasta ese borde del monitor
            // (otra barra reservada puede dejarla ya separada).
            let pantalla = info.rcMonitor;
            match borde {
                ABE_LEFT if cliente.left <= pantalla.left => cliente.left += HUECO_BARRA_OCULTA,
                ABE_TOP if cliente.top <= pantalla.top => cliente.top += HUECO_BARRA_OCULTA,
                ABE_RIGHT if cliente.right >= pantalla.right => cliente.right -= HUECO_BARRA_OCULTA,
                ABE_BOTTOM if cliente.bottom >= pantalla.bottom => {
                    cliente.bottom -= HUECO_BARRA_OCULTA
                }
                _ => {}
            }
        }
    }
}

/// Resta del alto la franja superior nativa que winit sumó al cambiar de DPI.
///
/// # Safety
/// `hwnd` debe ser una ventana válida y estar en su hilo.
unsafe fn descontar_titulo(hwnd: HWND, dpi: u32) {
    // SAFETY: rectángulos locales; `SetWindowPos` sobre la propia ventana.
    unsafe {
        let estilo = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let estilo_ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        let mut margen = RECT::default();
        let mut actual = RECT::default();
        if AdjustWindowRectExForDpi(&mut margen, estilo, false, estilo_ex, dpi).is_err()
            || GetWindowRect(hwnd, &mut actual).is_err()
        {
            return;
        }
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            actual.right - actual.left,
            actual.bottom - actual.top + margen.top,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// # Safety
/// Solo la llama Windows, con los argumentos propios de cada mensaje.
unsafe extern "system" fn subclase(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _datos: usize,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE if wparam.0 != 0 => {
            // SAFETY: con wparam != 0, lparam apunta a un NCCALCSIZE_PARAMS
            // válido mientras dura el mensaje; no se guarda la referencia.
            unsafe {
                let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
                let arriba = (*params).rgrc[0].top;
                // Calcula los bordes nativos (y la barra de título, que se deshace).
                let resultado = DefSubclassProc(hwnd, msg, wparam, lparam);
                let cliente = &mut (*params).rgrc[0];
                cliente.top = arriba;
                if maximizada(hwnd) {
                    cliente.top += grosor_borde(hwnd);
                    dejar_asomar_barra_oculta(hwnd, cliente);
                }
                resultado
            }
        }
        WM_NCHITTEST => {
            // SAFETY: mensaje de nuestra ventana; punto y rectángulo son locales.
            unsafe {
                let nativo = DefSubclassProc(hwnd, msg, wparam, lparam);
                let mut punto = POINT {
                    x: i32::from(lparam.0 as i16),
                    y: i32::from((lparam.0 >> 16) as i16),
                };
                let mut cliente = RECT::default();
                if !ScreenToClient(hwnd, &mut punto).as_bool()
                    || GetClientRect(hwnd, &mut cliente).is_err()
                {
                    return nativo;
                }
                // Fuera del área cliente mandan los bordes nativos.
                if punto.x < 0
                    || punto.y < 0
                    || punto.x >= cliente.right
                    || punto.y >= cliente.bottom
                {
                    return nativo;
                }
                let codigo = match zona(
                    cliente.right,
                    maximizada(hwnd),
                    grosor_borde(hwnd),
                    arrastre(),
                    punto.x,
                    punto.y,
                ) {
                    Zona::BordeSuperior => HTTOP,
                    Zona::EsquinaSuperiorIzquierda => HTTOPLEFT,
                    Zona::EsquinaSuperiorDerecha => HTTOPRIGHT,
                    Zona::Titulo => HTCAPTION,
                    Zona::Cliente => HTCLIENT,
                };
                LRESULT(codigo as isize)
            }
        }
        WM_DPICHANGED => {
            let dpi = u32::from(wparam.0 as u16);
            // SAFETY: se reenvía el mensaje tal cual y se corrige la propia ventana.
            unsafe {
                let resultado = DefSubclassProc(hwnd, msg, wparam, lparam);
                if DPI.swap(dpi, Ordering::Relaxed) != dpi {
                    descontar_titulo(hwnd, dpi);
                }
                resultado
            }
        }
        WM_NCDESTROY => {
            // SAFETY: se retira la misma subclase que instaló `instalar` antes de
            // que la ventana desaparezca, y se reenvía el mensaje.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(subclase), ID_SUBCLASE);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: reenvío sin cambios a la cadena de subclases.
        _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRE: Area = Area {
        izquierda: 300,
        arriba: 0,
        derecha: 600,
        abajo: 36,
    };

    fn en(maximizada: bool, x: i32, y: i32) -> Zona {
        zona(1000, maximizada, 8, LIBRE, x, y)
    }

    #[test]
    fn borde_superior_solo_sin_maximizar() {
        assert_eq!(en(false, 100, 0), Zona::BordeSuperior);
        assert_eq!(en(false, 400, 7), Zona::BordeSuperior);
        assert_eq!(en(false, 100, 8), Zona::Cliente);
        assert_eq!(en(true, 100, 0), Zona::Cliente);
        assert_eq!(en(true, 400, 0), Zona::Titulo);
    }

    #[test]
    fn esquinas_superiores() {
        assert_eq!(en(false, 0, 0), Zona::EsquinaSuperiorIzquierda);
        assert_eq!(en(false, 999, 3), Zona::EsquinaSuperiorDerecha);
        // Maximizada, la esquina es del botón de cerrar.
        assert_eq!(en(true, 999, 0), Zona::Cliente);
    }

    #[test]
    fn titulo_solo_dentro_de_la_zona_libre() {
        assert_eq!(en(false, 300, 20), Zona::Titulo);
        assert_eq!(en(false, 599, 35), Zona::Titulo);
        assert_eq!(en(false, 299, 20), Zona::Cliente);
        assert_eq!(en(false, 600, 20), Zona::Cliente);
        assert_eq!(en(false, 400, 36), Zona::Cliente);
    }

    #[test]
    fn sin_zona_libre_no_hay_titulo() {
        let z = zona(1000, true, 8, Area::default(), 0, 0);
        assert_eq!(z, Zona::Cliente);
    }

    #[test]
    fn reparto_de_la_franja() {
        assert_eq!(ancho_pestanas(1200.0, 138.0, 120.0, 40.0), 902.0);
        assert_eq!(ancho_pestanas(298.0, 138.0, 120.0, 40.0), 0.0);
        assert_eq!(ancho_pestanas(100.0, 138.0, 120.0, 40.0), 0.0);
        // Con barra nativa no se reserva nada.
        assert_eq!(ancho_pestanas(1200.0, 0.0, 0.0, 40.0), 1160.0);
    }
}
