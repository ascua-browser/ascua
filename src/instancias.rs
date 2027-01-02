//! Detecta otros Ascua en marcha. Al aplicar una actualización, el
//! actualizador de Velopack mata todos los procesos que se ejecutan desde la
//! carpeta de instalación: al abrir un segundo Ascua se llevaría por delante
//! al primero (por eso al arrancar no se aplica), y «reiniciar para actualizar»
//! cerraría al otro (por eso antes se pregunta).

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

/// Si hay otro proceso con el mismo ejecutable que este. Si no se puede
/// averiguar responde que sí: aplazar una actualización no pierde nada.
pub fn hay_otra() -> bool {
    // SAFETY: pseudo-handle del proceso actual, siempre válido y que no hay que
    // cerrar.
    let Some(propia) = ruta_de_imagen(unsafe { GetCurrentProcess() }) else {
        return true;
    };
    let Some(ids) = procesos() else {
        return true;
    };
    let yo = std::process::id();
    let otros = ids.into_iter().filter(|&id| id != yo);
    alguna_coincide(&propia, otros.filter_map(ruta_de))
}

/// Windows no distingue mayúsculas en las rutas.
fn alguna_coincide(propia: &str, mut otras: impl Iterator<Item = String>) -> bool {
    let propia = propia.to_lowercase();
    otras.any(|ruta| ruta.to_lowercase() == propia)
}

/// Ids de los procesos del equipo.
fn procesos() -> Option<Vec<u32>> {
    let mut ids = vec![0u32; 1024];
    loop {
        let bytes = u32::try_from(size_of_val(ids.as_slice())).ok()?;
        let mut usados = 0;
        // SAFETY: el búfer mide los `bytes` que se declaran y `usados` es local.
        unsafe { EnumProcesses(ids.as_mut_ptr(), bytes, &mut usados) }.ok()?;
        // Lleno del todo: puede que no hayan cabido todos.
        if usados < bytes {
            ids.truncate(usados as usize / size_of::<u32>());
            return Some(ids);
        }
        ids.resize(ids.len() * 2, 0);
    }
}

/// Ruta del ejecutable de un proceso; `None` si ya terminó o no se deja abrir
/// (los de otros usuarios, que no usan nuestra instalación).
fn ruta_de(id: u32) -> Option<String> {
    // SAFETY: no recibe punteros; el handle que devuelve se cierra abajo.
    let proceso = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?;
    let ruta = ruta_de_imagen(proceso);
    // SAFETY: `proceso` lo abrió esta función y nadie más lo usa.
    let _ = unsafe { CloseHandle(proceso) };
    ruta
}

fn ruta_de_imagen(proceso: HANDLE) -> Option<String> {
    // Lo más largo que admite Windows.
    let mut buffer = vec![0u16; 32_768];
    let mut largo = buffer.len() as u32;
    // SAFETY: `largo` es la capacidad del búfer; la función no escribe más.
    unsafe {
        QueryFullProcessImageNameW(
            proceso,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut largo,
        )
    }
    .ok()?;
    buffer.get(..largo as usize).map(String::from_utf16_lossy)
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::process::{Command, Stdio};

    use super::*;

    /// Con esta variable, el test `segundo_proceso` espera a que se cierre su
    /// entrada: así hace de otra instancia.
    const ENV_ESPERA: &str = "ASCUA_TEST_ESPERA";

    #[test]
    fn compara_rutas_sin_distinguir_mayusculas() {
        let otras = |rutas: &[&str]| {
            alguna_coincide(r"C:\Apps\ascua.exe", rutas.iter().map(|r| (*r).to_owned()))
        };
        assert!(!otras(&[]));
        assert!(!otras(&[r"C:\Otra\ascua.exe", r"C:\Apps\ascua.exe.bak"]));
        assert!(otras(&[r"C:\Otra\x.exe", r"c:\APPS\Ascua.exe"]));
    }

    #[test]
    fn segundo_proceso() {
        if std::env::var_os(ENV_ESPERA).is_some() {
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
        }
    }

    #[test]
    fn detecta_otro_proceso_del_mismo_ejecutable() {
        assert!(!hay_otra());
        let mut otro = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "instancias::tests::segundo_proceso"])
            .env(ENV_ESPERA, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let detectado = hay_otra();
        drop(otro.stdin.take());
        otro.wait().unwrap();
        assert!(detectado);
    }
}
