//! Memoria que usa Ascua: el proceso propio más los de WebView2 de su entorno.
//!
//! Se suma el espacio de trabajo privado (la columna «Memoria» del
//! Administrador de tareas): el conjunto de trabajo total contaría una vez por
//! proceso las páginas que Chromium comparte entre ellos. Donde Windows no lo
//! da (anteriores a Windows 11 22H2) se usa la memoria privada comprometida,
//! que sale algo más alta.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::i18n::{self, Idioma};

/// % de memoria del equipo en uso desde el que se avisa de ella. Es un umbral
/// solo del aviso, muy por encima del de la suspensión adaptativa: con cargas
/// normales el dato se confunde con el consumo del navegador.
pub(crate) const AVISO_MEMORIA_EQUIPO: u32 = 90;

/// Bytes que usan este proceso y los de `hijos` (ids de los de WebView2).
/// `None` si no se puede medir ni el propio; un hijo que ya terminó no suma.
pub(crate) fn usada(hijos: &[u32]) -> Option<u64> {
    // SAFETY: devuelve un pseudo-handle del proceso actual, siempre válido y
    // que no hay que cerrar.
    let propio = privada(unsafe { GetCurrentProcess() })?;
    Some(propio + hijos.iter().filter_map(|&id| privada_de(id)).sum::<u64>())
}

fn privada_de(id: u32) -> Option<u64> {
    // SAFETY: no recibe punteros; el handle que devuelve se cierra abajo.
    let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?;
    let bytes = privada(proceso);
    // SAFETY: `proceso` lo abrió esta función y nadie más lo usa.
    let _ = unsafe { CloseHandle(proceso) };
    bytes
}

fn privada(proceso: HANDLE) -> Option<u64> {
    let mut ex2 = PROCESS_MEMORY_COUNTERS_EX2::default();
    // SAFETY: el puntero es a una estructura local cuyo tamaño es el que se
    // declara; la función no escribe más allá de él.
    let con_ex2 = unsafe {
        GetProcessMemoryInfo(
            proceso,
            (&raw mut ex2).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        )
    };
    if con_ex2.is_ok() && ex2.PrivateWorkingSetSize > 0 {
        return Some(ex2.PrivateWorkingSetSize as u64);
    }
    let mut ex = PROCESS_MEMORY_COUNTERS_EX::default();
    // SAFETY: igual que arriba, con la estructura anterior.
    unsafe {
        GetProcessMemoryInfo(
            proceso,
            (&raw mut ex).cast::<PROCESS_MEMORY_COUNTERS>(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
    }
    .ok()?;
    Some(ex.PrivateUsage as u64)
}

/// «550 MB» o, desde 1024 MB, «1,2 GB».
pub(crate) fn formatear(idioma: Idioma, bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    // Redondeado antes de elegir la unidad: nunca sale «1024 MB».
    let mb = (bytes + MB / 2) / MB;
    if mb < 1024 {
        format!("{mb} MB")
    } else {
        let gb = format!("{:.1}", bytes as f64 / (1024 * MB) as f64);
        format!("{} GB", i18n::decimal(idioma, &gb))
    }
}

/// La carga del equipo, solo si llega a `AVISO_MEMORIA_EQUIPO`.
pub(crate) fn aviso_equipo(carga: u32) -> Option<u32> {
    (carga >= AVISO_MEMORIA_EQUIPO).then_some(carga)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn formatea_en_mb_y_desde_1024_en_gb() {
        for (bytes, es, en) in [
            (0, "0 MB", "0 MB"),
            (550 * MB, "550 MB", "550 MB"),
            (550 * MB + MB / 2, "551 MB", "551 MB"),
            (1023 * MB, "1023 MB", "1023 MB"),
            (1024 * MB - 1, "1,0 GB", "1.0 GB"),
            (1024 * MB, "1,0 GB", "1.0 GB"),
            (1536 * MB, "1,5 GB", "1.5 GB"),
        ] {
            assert_eq!(formatear(Idioma::Es, bytes), es, "{bytes}");
            assert_eq!(formatear(Idioma::En, bytes), en, "{bytes}");
        }
    }

    #[test]
    fn el_aviso_del_equipo_solo_desde_90() {
        for carga in [0, 60, 85, 89] {
            assert_eq!(aviso_equipo(carga), None, "{carga}");
        }
        for carga in [90, 92, 100] {
            assert_eq!(aviso_equipo(carga), Some(carga), "{carga}");
        }
    }

    #[test]
    fn mide_el_proceso_propio() {
        let solo = usada(&[]).expect("medible");
        assert!(solo > 0);
        // Un id que no existe no suma ni rompe la medida.
        assert!(usada(&[u32::MAX]).is_some());
    }
}
