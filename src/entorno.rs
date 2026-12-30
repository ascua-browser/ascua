//! Saneado del entorno del proceso antes de crear WebView2. Su cargador lee
//! variables de entorno que cambian cómo arranca el motor; la peor,
//! `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, permite añadir
//! `--remote-debugging-port` y dejar las sesiones del usuario al alcance de
//! cualquier proceso local. Las políticas del registro de Windows quedan fuera.

/// Con valor `1` se respeta `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` (solo esa),
/// para depurar y hacer pruebas.
const ENV_DEBUG_WEBVIEW_ARGS: &str = "ASCUA_DEBUG_WEBVIEW_ARGS";
const ARGUMENTOS: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";

/// Las que atiende el cargador. `RELEASE_CHANNELS` es el nombre documentado hoy
/// y `RELEASE_CHANNEL_PREFERENCE` el anterior.
const DEL_CARGADOR: [&str; 8] = [
    ARGUMENTOS,
    "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
    "WEBVIEW2_USER_DATA_FOLDER",
    "WEBVIEW2_RELEASE_CHANNELS",
    "WEBVIEW2_RELEASE_CHANNEL_PREFERENCE",
    "WEBVIEW2_CHANNEL_SEARCH_KIND",
    "WEBVIEW2_WAIT_FOR_SCRIPT_DEBUGGER",
    "WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER",
];

/// Qué hay que hacer con el entorno.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Saneado {
    /// Variables definidas que se eliminan.
    pub eliminar: Vec<&'static str>,
    /// Se conservan los argumentos adicionales porque se pidió depurar.
    pub argumentos_conservados: bool,
}

/// Parte pura: decide a partir de una consulta del entorno.
fn decidir(consulta: impl Fn(&str) -> Option<String>) -> Saneado {
    let depurar = consulta(ENV_DEBUG_WEBVIEW_ARGS).is_some_and(|v| v == "1");
    let mut saneado = Saneado::default();
    for nombre in DEL_CARGADOR {
        if consulta(nombre).is_none() {
            continue;
        }
        if depurar && nombre == ARGUMENTOS {
            saneado.argumentos_conservados = true;
        } else {
            saneado.eliminar.push(nombre);
        }
    }
    saneado
}

/// Quita del entorno del proceso las variables del cargador de WebView2.
///
/// # Safety
///
/// Modifica el entorno del proceso: solo puede llamarse mientras no haya otros
/// hilos, es decir, al principio de `main`.
pub unsafe fn sanear() -> Saneado {
    // `var_os`: un valor que no sea Unicode también cuenta como definido.
    let saneado =
        decidir(|nombre| std::env::var_os(nombre).map(|v| v.to_string_lossy().into_owned()));
    for nombre in &saneado.eliminar {
        // SAFETY: quien llama garantiza que no hay otros hilos.
        unsafe { std::env::remove_var(nombre) };
    }
    saneado
}

#[cfg(test)]
mod tests {
    use super::*;

    fn con(pares: &[(&str, &str)]) -> Saneado {
        decidir(|n| {
            pares
                .iter()
                .find(|(nombre, _)| *nombre == n)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn sin_variables_no_hay_nada_que_hacer() {
        assert_eq!(con(&[]), Saneado::default());
        assert_eq!(con(&[(ENV_DEBUG_WEBVIEW_ARGS, "1")]), Saneado::default());
    }

    #[test]
    fn se_eliminan_todas_las_del_cargador() {
        let todas: Vec<(&str, &str)> = DEL_CARGADOR.iter().map(|n| (*n, "x")).collect();
        let saneado = con(&todas);
        assert_eq!(saneado.eliminar, DEL_CARGADOR);
        assert!(!saneado.argumentos_conservados);
        // Lo ajeno no se toca; una vacía del cargador también se quita.
        assert_eq!(
            con(&[("PATH", "x"), (ARGUMENTOS, "")]).eliminar,
            [ARGUMENTOS]
        );
    }

    #[test]
    fn depurando_solo_se_conservan_los_argumentos() {
        let mut pares: Vec<(&str, &str)> = DEL_CARGADOR.iter().map(|n| (*n, "x")).collect();
        pares.push((ENV_DEBUG_WEBVIEW_ARGS, "1"));
        let saneado = con(&pares);
        assert_eq!(saneado.eliminar, DEL_CARGADOR[1..]);
        assert!(saneado.argumentos_conservados);
    }

    #[test]
    fn solo_un_uno_activa_la_depuracion() {
        for valor in ["", "0", "true", "1 "] {
            let saneado = con(&[(ARGUMENTOS, "x"), (ENV_DEBUG_WEBVIEW_ARGS, valor)]);
            assert_eq!(saneado.eliminar, [ARGUMENTOS], "{valor:?}");
            assert!(!saneado.argumentos_conservados, "{valor:?}");
        }
    }
}
