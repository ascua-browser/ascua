//! Coincidencias de la paleta: por subcadena en pestañas, marcadores e
//! historial; difusa (por subsecuencia) solo en los comandos.

/// Cada letra coincidente.
const PUNTOS_LETRA: i32 = 1;
/// La letra empieza una palabra.
const PUNTOS_PALABRA: i32 = 6;
/// Además, es la primera del texto.
const PUNTOS_INICIO: i32 = 4;
/// Va pegada a la coincidencia anterior.
const PUNTOS_SEGUIDA: i32 = 8;

/// Extra por letra cuando la consulta aparece seguida: cualquier subcadena
/// puntúa por encima de unas letras sueltas.
const PUNTOS_SUBCADENA: i32 = 8;

/// Minúsculas y sin tildes ni diéresis; la ñ se conserva (ñ ≠ n).
fn normalizar(texto: &str) -> Vec<char> {
    let mut letras: Vec<char> = Vec::with_capacity(texto.len());
    for c in texto.chars().flat_map(char::to_lowercase) {
        match c {
            // Tildes sueltas (texto descompuesto): la virgulilla forma la ñ.
            '\u{303}' if letras.last() == Some(&'n') => {
                letras.pop();
                letras.push('ñ');
            }
            '\u{300}'..='\u{36f}' => {}
            'á' | 'à' | 'ä' | 'â' | 'ã' => letras.push('a'),
            'é' | 'è' | 'ë' | 'ê' => letras.push('e'),
            'í' | 'ì' | 'ï' | 'î' => letras.push('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => letras.push('o'),
            'ú' | 'ù' | 'ü' | 'û' => letras.push('u'),
            _ => letras.push(c),
        }
    }
    letras
}

/// Tramos (en bytes) de `candidate` que hay que resaltar para `query`: la
/// palabra entera si aparece seguida (mejor empezando palabra) y, si no, sus
/// letras sueltas en orden. Vacío si no coincide.
pub(crate) fn resaltado(query: &str, candidate: &str) -> Vec<std::ops::Range<usize>> {
    let query = normalizar(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    // Letras normalizadas con el tramo del original del que sale cada una.
    let mut letras: Vec<(char, usize, usize)> = Vec::new();
    for (i, c) in candidate.char_indices() {
        let fin = i + c.len_utf8();
        let mut uno = [0; 4];
        match normalizar(c.encode_utf8(&mut uno)).first() {
            Some(&n) => letras.push((n, i, fin)),
            // Tilde suelta: va con la letra anterior.
            None => {
                if let Some(anterior) = letras.last_mut() {
                    anterior.2 = fin;
                    if c == '\u{303}' && anterior.0 == 'n' {
                        anterior.0 = 'ñ';
                    }
                }
            }
        }
    }
    let seguidas = |j: usize| {
        letras.len() >= j + query.len() && query.iter().zip(&letras[j..]).all(|(q, l)| *q == l.0)
    };
    let de_palabra = |j: usize| j == 0 || !letras[j - 1].0.is_alphanumeric();
    let inicio = (0..letras.len())
        .find(|&j| seguidas(j) && de_palabra(j))
        .or_else(|| (0..letras.len()).find(|&j| seguidas(j)));
    if let Some(j) = inicio {
        return std::iter::once(letras[j].1..letras[j + query.len() - 1].2).collect();
    }
    let mut tramos: Vec<std::ops::Range<usize>> = Vec::new();
    let mut buscadas = query.iter().peekable();
    for &(letra, desde, hasta) in &letras {
        if buscadas.peek() == Some(&&letra) {
            buscadas.next();
            match tramos.last_mut() {
                Some(t) if t.end == desde => t.end = hasta,
                _ => tramos.push(desde..hasta),
            }
        }
    }
    if buscadas.peek().is_some() {
        tramos.clear();
    }
    tramos
}

/// Si `query` aparece seguida en `candidate`, sin distinguir mayúsculas ni
/// tildes.
pub(crate) fn contiene(query: &str, candidate: &str) -> bool {
    // Sin reservar memoria en el caso corriente: se llama por cada página
    // guardada y en cada cuadro.
    if query.is_ascii() && candidate.is_ascii() {
        let q = query.as_bytes();
        return q.is_empty()
            || candidate
                .as_bytes()
                .windows(q.len())
                .any(|v| v.eq_ignore_ascii_case(q));
    }
    let query = normalizar(query);
    query.is_empty()
        || normalizar(candidate)
            .windows(query.len())
            .any(|v| v == query)
}

/// Puntuación de una subcadena; None si no aparece seguida.
pub(crate) fn puntos_texto(query: &str, candidate: &str) -> Option<i32> {
    if !contiene(query, candidate) {
        return None;
    }
    let letras = i32::try_from(normalizar(query).len()).unwrap_or(0);
    fuzzy_score(query, candidate).map(|p| p + PUNTOS_SUBCADENA * letras)
}

/// Puntuación de un comando: subcadena o, por debajo, letras sueltas estrictas.
pub(crate) fn puntos_comando(query: &str, etiqueta: &str) -> Option<i32> {
    puntos_texto(query, etiqueta).or_else(|| fuzzy_score_strict(query, etiqueta))
}

/// Puntuación de `query` dentro de `candidate`, o None si sus letras no
/// aparecen en orden. Sin distinguir mayúsculas ni tildes.
///
/// Suma 1 por letra, 6 si empieza palabra (4 más si empieza el texto) y 8 si
/// sigue a la anterior; se queda con la mejor de las formas de colocarlas.
/// Una consulta vacía coincide con todo con 0.
pub(crate) fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    puntuar(query, candidate, false)
}

/// Como `fuzzy_score`, pero cada letra tiene que empezar una palabra o ir justo
/// después de la anterior. Para los comandos, que se ejecutan con Enter: una
/// etiqueta larga no debe coincidir con letras sueltas de cualquier parte.
pub(crate) fn fuzzy_score_strict(query: &str, candidate: &str) -> Option<i32> {
    puntuar(query, candidate, true)
}

fn puntuar(query: &str, candidate: &str, estricta: bool) -> Option<i32> {
    let query = normalizar(query);
    let texto = normalizar(candidate);
    let base: Vec<i32> = (0..texto.len())
        .map(|j| {
            PUNTOS_LETRA
                + match j {
                    0 => PUNTOS_PALABRA + PUNTOS_INICIO,
                    _ if !texto[j - 1].is_alphanumeric() => PUNTOS_PALABRA,
                    _ => 0,
                }
        })
        .collect();

    // `previa[j]`: mejor puntuación con la letra anterior colocada en `j`.
    let mut previa: Vec<Option<i32>> = Vec::new();
    for (i, letra) in query.iter().enumerate() {
        let mut fila = vec![None; texto.len()];
        // Mejor puntuación de la letra anterior en cualquier posición < j.
        let mut mejor_antes: Option<i32> = None;
        for j in 0..texto.len() {
            let seguida = if i > 0 && j > 0 {
                mejor_antes = mejor_antes.max(previa[j - 1]);
                previa[j - 1].map(|p| p + PUNTOS_SEGUIDA)
            } else {
                None
            };
            if texto[j] != *letra {
                continue;
            }
            // En estricta, solo se puede saltar hasta un inicio de palabra.
            let salto = !estricta || j == 0 || !texto[j - 1].is_alphanumeric();
            fila[j] = if i == 0 {
                salto.then_some(base[j])
            } else {
                mejor_antes
                    .filter(|_| salto)
                    .max(seguida)
                    .map(|p| p + base[j])
            };
        }
        previa = fila;
    }
    if query.is_empty() {
        Some(0)
    } else {
        previa.into_iter().flatten().max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_coincidencia_devuelve_none() {
        assert_eq!(fuzzy_score("xyz", "Ajustes"), None);
        assert_eq!(fuzzy_score("sa", "as"), None);
        assert_eq!(fuzzy_score("aa", "a"), None);
        assert_eq!(fuzzy_score("a", ""), None);
    }

    #[test]
    fn coincide_por_subsecuencia() {
        assert!(fuzzy_score("npt", "Nueva pestaña").is_some());
        assert!(fuzzy_score("hstrl", "Historial").is_some());
    }

    #[test]
    fn ignora_mayusculas_y_tildes_pero_no_la_enie() {
        assert_eq!(fuzzy_score("ATRAS", "Atrás"), fuzzy_score("atrás", "atras"));
        assert!(fuzzy_score("incognito", "Incógnito").is_some());
        assert!(fuzzy_score("pestaña", "PESTAÑA").is_some());
        assert_eq!(fuzzy_score("pestana", "Pestaña"), None);
        assert_eq!(fuzzy_score("ñ", "nuevo"), None);
        // Texto con las tildes descompuestas.
        assert!(fuzzy_score("atras", "Atra\u{301}s").is_some());
        assert!(fuzzy_score("año", "an\u{303}o").is_some());
    }

    #[test]
    fn inicio_de_palabra_puntua_mas_que_mitad() {
        assert!(fuzzy_score("p", "abrir pagina") > fuzzy_score("p", "abrir mapa"));
        assert!(fuzzy_score("aj", "Ajustes") > fuzzy_score("aj", "Trabajo"));
        assert!(fuzzy_score("a", "Atrás") > fuzzy_score("a", "ir atrás"));
    }

    #[test]
    fn consecutivas_puntuan_mas_que_dispersas() {
        assert!(fuzzy_score("ust", "Ajustes") > fuzzy_score("ust", "Bulas altas"));
        assert!(fuzzy_score("is", "Historial") > fuzzy_score("is", "Cierre sin"));
        // Se elige la mejor colocación, no la primera que aparece.
        assert_eq!(fuzzy_score("ab", "a ab"), fuzzy_score("ab", "x ab"));
    }

    #[test]
    fn estricta_exige_inicio_de_palabra_o_letra_seguida() {
        for (consulta, etiqueta) in [
            ("ajus", "Ajustes"),
            ("np", "Nueva pestaña"),
            ("npi", "Nueva pestaña de incógnito"),
            ("HIST", "Historial"),
            ("marc", "Marcadores"),
            ("marc", "Añadir o quitar marcador"),
            ("nueva pest", "Nueva pestaña"),
            ("atras", "Atrás"),
        ] {
            assert!(
                fuzzy_score_strict(consulta, etiqueta).is_some(),
                "{consulta} en {etiqueta}"
            );
        }
        let larga = "Activar o desactivar el bloqueo de anuncios en este sitio";
        assert!(fuzzy_score("rust", larga).is_some());
        assert_eq!(fuzzy_score_strict("rust", larga), None);
        // Ni empezar a mitad de palabra ni saltar dentro de una.
        assert_eq!(fuzzy_score_strict("justes", "Ajustes"), None);
        assert_eq!(fuzzy_score_strict("hstrl", "Historial"), None);
        assert_eq!(fuzzy_score_strict("", "Ajustes"), Some(0));
    }

    #[test]
    fn la_subcadena_ignora_mayusculas_y_tildes_pero_no_salta_letras() {
        for (consulta, texto) in [
            ("web", "Motores Web en Rust"),
            ("guia", "GUÍA de rendimiento"),
            ("Guía", "guia.example/rust"),
            ("año", "Un AÑO"),
            ("", "Ajustes"),
        ] {
            assert!(contiene(consulta, texto), "{consulta} en {texto}");
        }
        assert!(!contiene("web", "Noticias de software libre"));
        assert!(!contiene("ano", "Un año"));
        assert!(!contiene("largo", "lar"));
        assert_eq!(puntos_texto("web", "Noticias de software libre"), None);
    }

    #[test]
    fn en_los_comandos_la_subcadena_gana_a_las_letras_sueltas() {
        // Iniciales: coinciden, pero por debajo de la palabra escrita.
        assert!(puntos_comando("np", "Nueva pestaña").is_some());
        assert!(puntos_comando("np", "Inpa") > puntos_comando("np", "Nueva pestaña"));
        // A mitad de palabra vale por ser seguida.
        assert!(puntos_comando("justes", "Ajustes").is_some());
        assert_eq!(puntos_comando("rsd", "Ajustes"), None);
        assert_eq!(puntos_comando("", "Ajustes"), Some(0));
    }

    #[test]
    fn consulta_vacia_coincide_con_todo_igual() {
        assert_eq!(fuzzy_score("", "Ajustes"), Some(0));
        assert_eq!(fuzzy_score("", ""), Some(0));
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn resalta_la_palabra_o_las_letras() {
        assert_eq!(resaltado("web", "Motores Web en Rust"), [8..11]);
        // Mejor la que empieza palabra, aunque venga después.
        assert_eq!(resaltado("re", "Tres redes"), [5..7]);
        assert_eq!(resaltado("re", "Sobre Rust"), [3..5]);
        // Sin tildes, con los índices del original.
        assert_eq!(resaltado("cion", "Canción"), [3..8]);
        assert_eq!(resaltado("mr", "Motores Rust"), [0..1, 4..5]);
        assert!(resaltado("zz", "Motores").is_empty());
        assert!(resaltado("", "Motores").is_empty());
    }
}
