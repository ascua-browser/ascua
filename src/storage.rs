//! Único módulo que toca SQLite (regla de Arquitectura.md).
//! Por ahora: sesión (session_tabs). Historial y bookmarks vienen después.

use rusqlite::{Connection, OpenFlags, params};

use crate::tabs::TabGroup;
use std::sync::Arc;

pub struct Bookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub folder: Option<i64>,
}

/// Pestaña guardada en la sesión: (url, título, group_id, fijada).
/// (url, título, grupo, fijada, favicon en PNG). El favicon solo se guarda de
/// las fijadas: tras reiniciar se ven sin haber cargado su página.
pub type SessionTab = (String, String, Option<u32>, bool, Option<Arc<[u8]>>);

/// Sesión cargada: pestañas guardadas e índice de la activa.
pub type SessionData = (Vec<SessionTab>, usize);

/// Deja `%`, `_` y la propia barra como texto literal en un `LIKE ... ESCAPE '\'`.
fn escapar_like(term: &str) -> String {
    term.replace('\\', r"\\")
        .replace('%', r"\%")
        .replace('_', r"\_")
}

fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Una descarga guardada.
pub struct FilaDescarga {
    pub id: i64,
    pub url: String,
    pub path: String,
    pub total_bytes: Option<u64>,
    pub received_bytes: u64,
    pub state: String,
    /// Motivo de la interrupción, si se conoce.
    pub reason: Option<String>,
    /// Fechas en segundos Unix; el panel no las muestra.
    #[cfg_attr(not(test), allow(dead_code))]
    pub started_at: i64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub finished_at: Option<i64>,
}

/// Variable de entorno que sustituye el directorio de datos (perfil de pruebas).
const DATA_DIR_ENV: &str = "ASCUA_DATA_DIR";

/// Valor de `ASCUA_DATA_DIR` si está definida y no está vacía.
fn data_dir_override() -> Option<String> {
    std::env::var(DATA_DIR_ENV).ok().filter(|v| !v.is_empty())
}

/// Parte pura de `data_dir`: el override (sin barra final) o `<appdata>\ascua`.
fn data_dir_from(override_dir: Option<&str>, appdata: &str) -> String {
    match override_dir.filter(|d| !d.is_empty()) {
        Some(dir) => dir.trim_end_matches(['\\', '/']).to_owned(),
        None => format!("{appdata}\\ascua"),
    }
}

/// Directorio de datos del usuario: %APPDATA%\ascua, salvo que `ASCUA_DATA_DIR`
/// indique otro.
pub fn data_dir() -> String {
    data_dir_from(
        data_dir_override().as_deref(),
        &std::env::var("APPDATA").unwrap_or_default(),
    )
}

/// Resultado de intentar migrar los datos del nombre anterior.
#[derive(Debug, PartialEq, Eq)]
pub enum Migration {
    /// No había nada que migrar.
    Nothing,
    /// Se movió el directorio antiguo y/o se renombró la base de datos.
    Migrated,
}

/// Migra los datos del nombre anterior dentro de `base`. Nunca borra ni
/// sobrescribe nada. Dos pasos independientes:
/// 1. Si `<base>\ascua` no existe y `<base>\kaze` sí, mueve el directorio.
/// 2. Siempre, si `<base>\ascua\kaze.db*` existe y el `ascua.db*` correspondiente
///    no, lo renombra (así un fallo a medias del paso 2 se reintenta en el
///    siguiente arranque aunque el directorio nuevo ya exista).
///
/// Devuelve `Migrated` si hizo algún cambio. Un `Err` deja el estado tal cual
/// (el directorio nuevo no se crea si falla el paso 1).
fn migrate_in(base: &std::path::Path) -> std::io::Result<Migration> {
    let old = base.join("kaze");
    let new = base.join("ascua");
    let mut changed = false;
    if !new.exists() && old.exists() {
        std::fs::rename(&old, &new)?;
        changed = true;
    }
    for suffix in ["", "-wal", "-shm"] {
        let from = new.join(format!("kaze.db{suffix}"));
        let to = new.join(format!("ascua.db{suffix}"));
        if from.exists() && !to.exists() {
            std::fs::rename(&from, &to)?;
            changed = true;
        }
    }
    Ok(if changed {
        Migration::Migrated
    } else {
        Migration::Nothing
    })
}

/// Migra los datos de la versión anterior (%APPDATA%\kaze) a %APPDATA%\ascua.
/// Llamar al principio de `main()`, antes de crear nada en el directorio nuevo.
/// Si falla (p. ej. el navegador antiguo sigue abierto) devuelve el error y no
/// crea nada: el llamador debe avisar y terminar el proceso, de modo que
/// %APPDATA%\ascua no exista y el siguiente arranque reintente la migración.
pub fn migrate_legacy_data_dir() -> std::io::Result<Migration> {
    // Con un directorio de datos propio no se tocan los datos del usuario.
    if data_dir_override().is_some() {
        return Ok(Migration::Nothing);
    }
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    if appdata.is_empty() {
        return Ok(Migration::Nothing);
    }
    migrate_in(std::path::Path::new(&appdata))
}

/// Convierte las URLs internas del nombre anterior (guardadas en la sesión) a
/// las actuales. Cualquier otra URL se devuelve igual.
pub fn normalize_legacy_url(url: String) -> String {
    match url.as_str() {
        "kaze://newtab" => crate::motor::NEWTAB_URL.to_owned(),
        "kaze://private" => crate::motor::PRIVATE_NEWTAB_URL.to_owned(),
        _ => url,
    }
}

/// Ruta de Windows como URI `file:`, con lo que no es seguro escapado.
fn uri_de_archivo(ruta: &str) -> String {
    let ruta = ruta.replace('\\', "/");
    // Una ruta de red ya empieza por `//`; a las demás se les pone la raíz.
    let mut uri = String::from(if ruta.starts_with("//") {
        "file://"
    } else {
        "file:///"
    });
    for byte in ruta.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn new() -> rusqlite::Result<Self> {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let conn = Connection::open(format!("{dir}\\ascua.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::from_connection(conn)
    }

    /// Abre la base de datos de `dir` solo para leer, sin crear nada: sirve antes
    /// de la migración. `None` si no existe, si quedan archivos `kaze.db*` sin
    /// migrar (un `ascua.db-wal` nuevo les impediría tomar su nombre) o si no se
    /// puede abrir.
    pub fn solo_lectura(dir: &str) -> Option<Self> {
        let dir = std::path::Path::new(dir);
        let base = dir.join("ascua.db");
        let sin_migrar = ["", "-wal", "-shm"]
            .iter()
            .any(|s| dir.join(format!("kaze.db{s}")).exists());
        if sin_migrar || !base.is_file() {
            return None;
        }
        // Sin WAL la base está completa y nadie la escribe: como `immutable`,
        // SQLite no crea los archivos auxiliares.
        let modo = if dir.join("ascua.db-wal").exists() {
            "mode=ro"
        } else {
            "immutable=1"
        };
        let uri = format!("{}?{modo}", uri_de_archivo(base.to_str()?));
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
        let conn = Connection::open_with_flags(uri, flags).ok()?;
        Some(Self { conn })
    }

    /// Crea el esquema (si falta) sobre una conexión ya abierta.
    fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS session_tabs (
                id        INTEGER PRIMARY KEY,
                position  INTEGER NOT NULL,
                url       TEXT NOT NULL,
                title     TEXT NOT NULL DEFAULT '',
                is_active INTEGER NOT NULL DEFAULT 0,
                group_id  INTEGER,
                pinned    INTEGER NOT NULL DEFAULT 0,
                favicon   BLOB
            );
            CREATE TABLE IF NOT EXISTS tab_groups (
                id        INTEGER PRIMARY KEY,
                name      TEXT NOT NULL DEFAULT '',
                color     TEXT NOT NULL DEFAULT '',
                collapsed INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS history (
                id            INTEGER PRIMARY KEY,
                url           TEXT NOT NULL UNIQUE,
                title         TEXT NOT NULL DEFAULT '',
                visit_count   INTEGER NOT NULL DEFAULT 1,
                last_visit_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_history_rank
                ON history(visit_count DESC, last_visit_at DESC);
            CREATE TABLE IF NOT EXISTS site_settings (
                host        TEXT PRIMARY KEY,
                zoom        REAL NOT NULL DEFAULT 1.0,
                adblock_off INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS bookmark_folders (
                id   INTEGER PRIMARY KEY,
                name TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS bookmarks (
                id         INTEGER PRIMARY KEY,
                url        TEXT NOT NULL,
                title      TEXT NOT NULL DEFAULT '',
                folder_id  INTEGER REFERENCES bookmark_folders(id) ON DELETE SET NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS downloads (
                id             INTEGER PRIMARY KEY,
                url            TEXT NOT NULL,
                path           TEXT NOT NULL,
                total_bytes    INTEGER,
                received_bytes INTEGER NOT NULL,
                state          TEXT NOT NULL,
                started_at     INTEGER NOT NULL,
                finished_at    INTEGER,
                reason         TEXT
            );",
        )?;
        // Migración para DBs previas a los grupos: añade la columna si falta.
        let _ = conn.execute("ALTER TABLE session_tabs ADD COLUMN group_id INTEGER", []);
        // Y para las pestañas fijadas. Aquí el fallo sí se propaga: sin la
        // columna la sesión no se podría leer y la siguiente la sobrescribiría.
        if !conn
            .prepare("SELECT 1 FROM pragma_table_info('session_tabs') WHERE name = 'pinned'")?
            .exists([])?
        {
            conn.execute(
                "ALTER TABLE session_tabs ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        // Y el favicon de las fijadas, con el mismo cuidado.
        if !conn
            .prepare("SELECT 1 FROM pragma_table_info('session_tabs') WHERE name = 'favicon'")?
            .exists([])?
        {
            conn.execute("ALTER TABLE session_tabs ADD COLUMN favicon BLOB", [])?;
        }
        // Igual para el motivo de interrupción de las descargas.
        let _ = conn.execute("ALTER TABLE downloads ADD COLUMN reason TEXT", []);
        Ok(Self { conn })
    }

    /// Base de datos en memoria, solo para tests.
    #[cfg(test)]
    pub(crate) fn in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    /// Hosts con el adblock desactivado (whitelist).
    pub fn load_adblock_whitelist(&self) -> std::collections::HashSet<String> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT host FROM site_settings WHERE adblock_off = 1")
        else {
            return Default::default();
        };
        let rows = stmt.query_map([], |r| r.get::<_, String>(0));
        match rows {
            Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
            Err(_) => Default::default(),
        }
    }

    // ---- Ajustes ----

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // ---- Descargas ----
    // Borrar filas de aquí nunca borra los archivos descargados.

    pub fn insert_download(
        &self,
        url: &str,
        path: &str,
        total: Option<u64>,
        state: &str,
    ) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO downloads (url, path, total_bytes, received_bytes, state, started_at)
             VALUES (?1, ?2, ?3, 0, ?4, ?5)",
            params![url, path, total.map(|t| t as i64), state, now_epoch()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// `finished_at` se fija al dejar de estar en curso o en pausa.
    pub fn update_download(
        &self,
        id: i64,
        state: &str,
        reason: Option<&str>,
        received: u64,
        total: Option<u64>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE downloads SET
                state          = ?2,
                received_bytes = ?3,
                total_bytes    = ?4,
                finished_at    = CASE WHEN ?2 IN ('en_curso', 'pausada') THEN NULL ELSE ?5 END,
                reason         = ?6
             WHERE id = ?1",
            params![
                id,
                state,
                received as i64,
                total.map(|t| t as i64),
                now_epoch(),
                reason
            ],
        )?;
        Ok(())
    }

    /// Descargas guardadas, recientes primero.
    pub fn list_downloads(&self, limit: usize) -> Vec<FilaDescarga> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, url, path, total_bytes, received_bytes, state, started_at, finished_at,
                    reason
             FROM downloads ORDER BY started_at DESC, id DESC LIMIT ?1",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(FilaDescarga {
                id: r.get(0)?,
                url: r.get(1)?,
                path: r.get(2)?,
                total_bytes: r.get::<_, Option<i64>>(3)?.map(|t| t.max(0) as u64),
                received_bytes: r.get::<_, i64>(4)?.max(0) as u64,
                state: r.get(5)?,
                started_at: r.get(6)?,
                finished_at: r.get(7)?,
                reason: r.get(8)?,
            })
        });
        rows.map(|rs| rs.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn delete_download(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Vacía la lista, salvo lo que sigue en marcha.
    pub fn clear_downloads(&self) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM downloads WHERE state NOT IN ('en_curso', 'pausada')",
            [],
        )?;
        Ok(())
    }

    /// Lo que quedó a medias en una sesión anterior ya no va a continuar.
    pub fn interrupt_unfinished_downloads(&self) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE downloads SET state = 'interrumpida', finished_at = ?1, reason = ?2
             WHERE state IN ('en_curso', 'pausada')",
            params![now_epoch(), crate::downloads::MOTIVO_CIERRE],
        )?;
        Ok(())
    }

    // ---- Marcadores y carpetas ----

    pub fn bookmark_id(&self, url: &str) -> Option<i64> {
        self.conn
            .query_row(
                "SELECT id FROM bookmarks WHERE url = ?1",
                params![url],
                |r| r.get(0),
            )
            .ok()
    }

    /// Si la URL ya está marcada no hace nada.
    pub fn add_bookmark(
        &self,
        url: &str,
        title: &str,
        folder: Option<i64>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO bookmarks (url, title, folder_id, created_at)
             SELECT ?1, ?2, ?3, ?4
             WHERE NOT EXISTS (SELECT 1 FROM bookmarks WHERE url = ?1)",
            params![url, title, folder, now_epoch()],
        )?;
        Ok(())
    }

    pub fn remove_bookmark(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn remove_bookmark_by_url(&self, url: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
        Ok(())
    }

    pub fn move_bookmark(&self, id: i64, folder: Option<i64>) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE bookmarks SET folder_id = ?2 WHERE id = ?1",
            params![id, folder],
        )?;
        Ok(())
    }

    /// (id, url, título, folder_id) de todos los marcadores, recientes primero.
    pub fn list_bookmarks(&self) -> Vec<Bookmark> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id, url, title, folder_id FROM bookmarks ORDER BY created_at DESC")
        else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |r| {
            Ok(Bookmark {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                folder: r.get(3)?,
            })
        });
        rows.map(|rs| rs.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn add_folder(&self, name: &str) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO bookmark_folders (name) VALUES (?1)",
            params![name],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_folder(&self, id: i64, name: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE bookmark_folders SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    pub fn remove_folder(&self, id: i64) -> rusqlite::Result<()> {
        // Los marcadores de la carpeta pasan a la raíz (folder_id = NULL).
        self.conn.execute(
            "UPDATE bookmarks SET folder_id = NULL WHERE folder_id = ?1",
            params![id],
        )?;
        self.conn
            .execute("DELETE FROM bookmark_folders WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_folders(&self) -> Vec<(i64, String)> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id, name FROM bookmark_folders ORDER BY name")
        else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)));
        rows.map(|rs| rs.filter_map(|r| r.ok()).collect())
            .unwrap_or_default()
    }

    pub fn set_site_adblock_off(&self, host: &str, off: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO site_settings (host, adblock_off) VALUES (?1, ?2)
             ON CONFLICT(host) DO UPDATE SET adblock_off = excluded.adblock_off",
            params![host, off as i64],
        )?;
        Ok(())
    }

    pub fn record_visit(&self, url: &str, title: &str) -> rusqlite::Result<()> {
        // Un título solo con espacios cuenta como vacío.
        let title = if title.trim().is_empty() { "" } else { title };
        self.conn.execute(
            "INSERT INTO history (url, title, last_visit_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(url) DO UPDATE SET
                visit_count   = visit_count + 1,
                title         = CASE WHEN excluded.title <> '' THEN excluded.title ELSE title END,
                last_visit_at = excluded.last_visit_at",
            params![url, title, now_epoch()],
        )?;
        Ok(())
    }

    pub fn update_title(&self, url: &str, title: &str) -> rusqlite::Result<()> {
        if title.trim().is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE history SET title = ?2 WHERE url = ?1",
            params![url, title],
        )?;
        Ok(())
    }

    /// Sugerencias para la barra: match en url o título, prefijos de URL primero,
    /// después ranking de frecencia (visitas + recencia).
    pub fn autocomplete(&self, term: &str, limit: usize) -> Vec<(String, String)> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT url, title FROM history
             WHERE url LIKE '%' || ?1 || '%' ESCAPE '\\' OR title LIKE '%' || ?1 || '%' ESCAPE '\\'
             ORDER BY
                CASE WHEN url LIKE ?1 || '%' ESCAPE '\\'
                       OR url LIKE 'https://' || ?1 || '%' ESCAPE '\\'
                       OR url LIKE 'https://www.' || ?1 || '%' ESCAPE '\\'
                     THEN 0 ELSE 1 END,
                (visit_count * 2) + (last_visit_at / 86400) DESC
             LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![escapar_like(term), limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        match rows {
            Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Hasta `limit` páginas del historial que `acepta` (url, título), en el
    /// mismo orden que las sugerencias. El filtro va aquí fuera porque `LIKE`
    /// distingue las tildes.
    pub fn history_matching(
        &self,
        term: &str,
        limit: usize,
        acepta: impl Fn(&str, &str) -> bool,
    ) -> Vec<(String, String)> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT url, title FROM history
             ORDER BY
                CASE WHEN url LIKE ?1 || '%' ESCAPE '\\'
                       OR url LIKE 'https://' || ?1 || '%' ESCAPE '\\'
                       OR url LIKE 'https://www.' || ?1 || '%' ESCAPE '\\'
                     THEN 0 ELSE 1 END,
                (visit_count * 2) + (last_visit_at / 86400) DESC",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![escapar_like(term)], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        match rows {
            Ok(rows) => rows
                .filter_map(|r| r.ok())
                .filter(|(url, titulo)| acepta(url, titulo))
                .take(limit)
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_session(
        &mut self,
        tabs: &[SessionTab],
        active: usize,
        groups: &[TabGroup],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;
        for (i, (url, title, group, pinned, favicon)) in tabs.iter().enumerate() {
            tx.execute(
                "INSERT INTO session_tabs
                     (position, url, title, is_active, group_id, pinned, favicon)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    i as i64,
                    url,
                    title,
                    (i == active) as i64,
                    group,
                    pinned,
                    favicon.as_deref()
                ],
            )?;
        }
        tx.execute("DELETE FROM tab_groups", [])?;
        for g in groups {
            let color = format!("{:02x}{:02x}{:02x}", g.color[0], g.color[1], g.color[2]);
            tx.execute(
                "INSERT INTO tab_groups (id, name, color, collapsed) VALUES (?1, ?2, ?3, ?4)",
                params![g.id as i64, g.name, color, g.collapsed as i64],
            )?;
        }
        tx.commit()
    }

    pub fn load_groups(&self) -> Vec<TabGroup> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id, name, color, collapsed FROM tab_groups ORDER BY id")
        else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |r| {
            let id: i64 = r.get(0)?;
            let name: String = r.get(1)?;
            let color: String = r.get(2)?;
            let collapsed: i64 = r.get(3)?;
            Ok((id, name, color, collapsed))
        });
        let Ok(rows) = rows else { return Vec::new() };
        rows.filter_map(|r| r.ok())
            .map(|(id, name, color, collapsed)| TabGroup {
                id: id as u32,
                name,
                color: parse_hex_color(&color),
                collapsed: collapsed != 0,
            })
            .collect()
    }

    /// Historial para el panel: term vacío = recientes; con term filtra por
    /// url/título. Cada entrada, con la hora (epoch) de su última visita.
    pub fn history_list(&self, term: &str, limit: usize) -> Vec<(String, String, i64)> {
        // Con term vacío el LIKE '%%' matchea todo → recientes.
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT url, title, last_visit_at FROM history
             WHERE url LIKE '%' || ?1 || '%' ESCAPE '\\' OR title LIKE '%' || ?1 || '%' ESCAPE '\\'
             ORDER BY last_visit_at DESC LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![escapar_like(term), limit as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        });
        match rows {
            Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Devuelve (pestañas, índice activo). Vacío si no hay sesión.
    pub fn load_session(&self) -> rusqlite::Result<SessionData> {
        let mut stmt = self.conn.prepare(
            "SELECT url, title, is_active, group_id, pinned, favicon
             FROM session_tabs ORDER BY position",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, bool>(4)?,
                r.get::<_, Option<Vec<u8>>>(5)?,
            ))
        })?;
        let mut tabs = Vec::new();
        let mut active = 0usize;
        for row in rows {
            let (url, title, is_active, group, pinned, favicon) = row?;
            if is_active != 0 {
                active = tabs.len();
            }
            let group = group.map(|g| g as u32);
            let favicon = favicon.map(Arc::from);
            tabs.push((normalize_legacy_url(url), title, group, pinned, favicon));
        }
        Ok((tabs, active))
    }
}

fn parse_hex_color(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    if s.len() >= 6 {
        [byte(0), byte(2), byte(4)]
    } else {
        [0x7a, 0xa2, 0xf7]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// El historial del panel, sin las horas.
    fn listado(s: &Storage, term: &str, limit: usize) -> Vec<(String, String)> {
        let filas = s.history_list(term, limit);
        filas.into_iter().map(|(u, t, _)| (u, t)).collect()
    }

    #[test]
    fn descargas_ida_y_vuelta_interrupcion_y_vaciado() {
        let s = Storage::in_memory().unwrap();
        let a = s
            .insert_download("https://a.es/a", "C:\\d\\a", Some(10), "en_curso")
            .unwrap();
        let b = s
            .insert_download("https://a.es/b", "C:\\d\\b", None, "en_curso")
            .unwrap();
        s.update_download(a, "completada", None, 10, Some(10))
            .unwrap();
        let filas = s.list_downloads(10);
        // Recientes primero.
        assert_eq!(filas.iter().map(|f| f.id).collect::<Vec<_>>(), [b, a]);
        assert_eq!(filas[1].url, "https://a.es/a");
        assert_eq!(filas[1].path, "C:\\d\\a");
        assert_eq!(filas[1].total_bytes, Some(10));
        assert_eq!(filas[1].received_bytes, 10);
        assert_eq!(filas[1].state, "completada");
        assert!(filas[1].started_at > 0 && filas[1].finished_at.is_some());
        assert_eq!(filas[0].total_bytes, None);
        assert_eq!(filas[0].finished_at, None);
        assert_eq!(s.list_downloads(1).len(), 1);

        // Vaciar no toca lo que sigue en marcha.
        s.clear_downloads().unwrap();
        assert_eq!(s.list_downloads(10).len(), 1);
        s.interrupt_unfinished_downloads().unwrap();
        assert_eq!(s.list_downloads(10)[0].state, "interrumpida");
        s.clear_downloads().unwrap();
        assert!(s.list_downloads(10).is_empty());

        let c = s
            .insert_download("https://a.es/c", "C:\\d\\c", None, "en_curso")
            .unwrap();
        s.delete_download(c).unwrap();
        assert!(s.list_downloads(10).is_empty());
    }

    #[test]
    fn la_tabla_de_descargas_antigua_gana_el_motivo_sin_perder_filas() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE downloads (
                id INTEGER PRIMARY KEY, url TEXT NOT NULL, path TEXT NOT NULL,
                total_bytes INTEGER, received_bytes INTEGER NOT NULL,
                state TEXT NOT NULL, started_at INTEGER NOT NULL, finished_at INTEGER
            );
            INSERT INTO downloads VALUES (1, 'https://a.es/a', 'C:\\d\\a', 10, 5, 'en_curso', 1, NULL);",
        )
        .unwrap();
        let s = Storage::from_connection(conn).unwrap();
        assert_eq!(s.list_downloads(10)[0].reason, None);
        s.interrupt_unfinished_downloads().unwrap();
        let fila = &s.list_downloads(10)[0];
        assert_eq!(fila.received_bytes, 5);
        assert_eq!(fila.reason.as_deref(), Some("Ascua se cerró"));
    }

    #[test]
    fn data_dir_respeta_el_override() {
        let appdata = "C:\\Users\\x\\AppData\\Roaming";
        let defecto = format!("{appdata}\\ascua");
        assert_eq!(data_dir_from(None, appdata), defecto);
        assert_eq!(data_dir_from(Some(""), appdata), defecto);
        assert_eq!(data_dir_from(Some("D:\\perfil"), appdata), "D:\\perfil");
        assert_eq!(data_dir_from(Some("D:\\perfil\\"), appdata), "D:\\perfil");
        assert_eq!(data_dir_from(Some("D:/perfil/"), appdata), "D:/perfil");
    }

    /// Directorio temporal único bajo temp_dir(); se borra al soltarse.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("ascua-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn migra_solo_antiguo() {
        let t = Tmp::new("solo-antiguo");
        let old = t.0.join("kaze");
        std::fs::create_dir_all(old.join("filters")).unwrap();
        std::fs::write(old.join("kaze.db"), b"db").unwrap();
        std::fs::write(old.join("kaze.db-wal"), b"wal").unwrap();
        std::fs::write(old.join("kaze.db-shm"), b"shm").unwrap();

        assert_eq!(migrate_in(&t.0).unwrap(), Migration::Migrated);
        let new = t.0.join("ascua");
        assert!(!old.exists());
        assert!(new.join("filters").is_dir());
        assert_eq!(std::fs::read(new.join("ascua.db")).unwrap(), b"db");
        assert_eq!(std::fs::read(new.join("ascua.db-wal")).unwrap(), b"wal");
        assert_eq!(std::fs::read(new.join("ascua.db-shm")).unwrap(), b"shm");
        assert!(!new.join("kaze.db").exists());
    }

    #[test]
    fn existen_ambos_no_toca_nada() {
        let t = Tmp::new("ambos");
        let (old, new) = (t.0.join("kaze"), t.0.join("ascua"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("kaze.db"), b"viejo").unwrap();
        std::fs::write(new.join("ascua.db"), b"nuevo").unwrap();

        assert_eq!(migrate_in(&t.0).unwrap(), Migration::Nothing);
        assert_eq!(std::fs::read(old.join("kaze.db")).unwrap(), b"viejo");
        assert_eq!(std::fs::read(new.join("ascua.db")).unwrap(), b"nuevo");
        assert!(!new.join("kaze.db").exists());
    }

    #[test]
    fn renombra_db_si_el_directorio_nuevo_ya_existe() {
        // Caso: el rename del directorio tuvo éxito pero el de la base de datos falló.
        let t = Tmp::new("db-pendiente");
        let new = t.0.join("ascua");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("kaze.db"), b"db").unwrap();
        std::fs::write(new.join("kaze.db-wal"), b"wal").unwrap();

        assert_eq!(migrate_in(&t.0).unwrap(), Migration::Migrated);
        assert_eq!(std::fs::read(new.join("ascua.db")).unwrap(), b"db");
        assert_eq!(std::fs::read(new.join("ascua.db-wal")).unwrap(), b"wal");
        assert!(!new.join("kaze.db").exists());
        assert!(!new.join("kaze.db-wal").exists());
    }

    #[test]
    fn no_sobrescribe_db_nueva_en_directorio_nuevo() {
        let t = Tmp::new("db-ambas");
        let new = t.0.join("ascua");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("kaze.db"), b"viejo").unwrap();
        std::fs::write(new.join("ascua.db"), b"nuevo").unwrap();

        assert_eq!(migrate_in(&t.0).unwrap(), Migration::Nothing);
        assert_eq!(std::fs::read(new.join("kaze.db")).unwrap(), b"viejo");
        assert_eq!(std::fs::read(new.join("ascua.db")).unwrap(), b"nuevo");
    }

    #[test]
    fn no_existe_ninguno() {
        let t = Tmp::new("ninguno");
        assert_eq!(migrate_in(&t.0).unwrap(), Migration::Nothing);
        assert!(!t.0.join("ascua").exists());
        assert!(!t.0.join("kaze").exists());
    }

    #[test]
    fn normaliza_urls_antiguas() {
        assert_eq!(
            normalize_legacy_url("kaze://newtab".into()),
            "ascua://newtab"
        );
        assert_eq!(
            normalize_legacy_url("kaze://private".into()),
            "ascua://private"
        );
        assert_eq!(
            normalize_legacy_url("https://example.com/kaze://newtab".into()),
            "https://example.com/kaze://newtab"
        );
    }

    fn db() -> Storage {
        Storage::in_memory().unwrap()
    }

    fn par(url: &str, titulo: &str) -> (String, String) {
        (url.to_owned(), titulo.to_owned())
    }

    /// Fija la fecha de una visita para que el orden no dependa del reloj.
    fn fechar_visita(s: &Storage, url: &str, epoch: i64) {
        s.conn
            .execute(
                "UPDATE history SET last_visit_at = ?2 WHERE url = ?1",
                params![url, epoch],
            )
            .unwrap();
    }

    fn contar_visitas(s: &Storage, url: &str) -> i64 {
        s.conn
            .query_row(
                "SELECT visit_count FROM history WHERE url = ?1",
                params![url],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn grupo(id: u32, name: &str, color: [u8; 3], collapsed: bool) -> TabGroup {
        TabGroup {
            id,
            name: name.to_owned(),
            color,
            collapsed,
        }
    }

    #[test]
    fn anade_y_busca_marcador_por_url() {
        let s = db();
        assert_eq!(s.bookmark_id("https://a.com"), None);
        s.add_bookmark("https://a.com", "A", None).unwrap();
        let lista = s.list_bookmarks();
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].url, "https://a.com");
        assert_eq!(lista[0].title, "A");
        assert_eq!(lista[0].folder, None);
        assert_eq!(s.bookmark_id("https://a.com"), Some(lista[0].id));
    }

    #[test]
    fn lista_marcadores_recientes_primero() {
        let s = db();
        for (url, fecha) in [
            ("https://b.com", 200),
            ("https://a.com", 100),
            ("https://c.com", 300),
        ] {
            s.add_bookmark(url, "", None).unwrap();
            s.conn
                .execute(
                    "UPDATE bookmarks SET created_at = ?2 WHERE url = ?1",
                    params![url, fecha],
                )
                .unwrap();
        }
        let urls: Vec<String> = s.list_bookmarks().into_iter().map(|b| b.url).collect();
        assert_eq!(urls, ["https://c.com", "https://b.com", "https://a.com"]);
    }

    #[test]
    fn mueve_marcador_a_carpeta_y_a_la_raiz() {
        let s = db();
        let carpeta = s.add_folder("Trabajo").unwrap();
        s.add_bookmark("https://a.com", "A", None).unwrap();
        let id = s.bookmark_id("https://a.com").unwrap();
        s.move_bookmark(id, Some(carpeta)).unwrap();
        assert_eq!(s.list_bookmarks()[0].folder, Some(carpeta));
        s.move_bookmark(id, None).unwrap();
        assert_eq!(s.list_bookmarks()[0].folder, None);
    }

    #[test]
    fn carpeta_inexistente_se_rechaza() {
        // SQLite empaquetado trae las claves foráneas activadas.
        let s = db();
        assert!(s.add_bookmark("https://a.com", "A", Some(999)).is_err());
        assert!(s.list_bookmarks().is_empty());
    }

    #[test]
    fn borra_marcador_por_id() {
        let s = db();
        s.add_bookmark("https://a.com", "A", None).unwrap();
        s.add_bookmark("https://b.com", "B", None).unwrap();
        s.remove_bookmark(s.bookmark_id("https://a.com").unwrap())
            .unwrap();
        assert_eq!(s.bookmark_id("https://a.com"), None);
        assert!(s.bookmark_id("https://b.com").is_some());
    }

    #[test]
    fn marcar_dos_veces_la_misma_url_no_duplica() {
        let s = db();
        s.add_bookmark("https://a.com", "A", None).unwrap();
        s.add_bookmark("https://a.com", "A otra vez", None).unwrap();
        s.add_bookmark("https://b.com", "B", None).unwrap();
        assert_eq!(s.list_bookmarks().len(), 2);
        s.remove_bookmark_by_url("https://a.com").unwrap();
        let lista = s.list_bookmarks();
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].url, "https://b.com");
    }

    #[test]
    fn crea_renombra_y_lista_carpetas_por_nombre() {
        let s = db();
        let z = s.add_folder("Zeta").unwrap();
        let m = s.add_folder("Media").unwrap();
        assert_eq!(
            s.list_folders(),
            [(m, "Media".to_owned()), (z, "Zeta".to_owned())]
        );
        s.rename_folder(z, "Alfa").unwrap();
        assert_eq!(
            s.list_folders(),
            [(z, "Alfa".to_owned()), (m, "Media".to_owned())]
        );
    }

    #[test]
    fn borrar_carpeta_pasa_sus_marcadores_a_la_raiz() {
        let s = db();
        let borrada = s.add_folder("Borrada").unwrap();
        let otra = s.add_folder("Otra").unwrap();
        s.add_bookmark("https://a.com", "A", Some(borrada)).unwrap();
        s.add_bookmark("https://b.com", "B", Some(otra)).unwrap();
        s.remove_folder(borrada).unwrap();
        assert_eq!(s.list_folders(), [(otra, "Otra".to_owned())]);
        let lista = s.list_bookmarks();
        assert_eq!(lista.len(), 2);
        for b in lista {
            let esperada = (b.url == "https://b.com").then_some(otra);
            assert_eq!(b.folder, esperada);
        }
    }

    #[test]
    fn visita_repetida_incrementa_el_contador_sin_duplicar() {
        let s = db();
        s.record_visit("https://a.com", "A").unwrap();
        assert_eq!(contar_visitas(&s, "https://a.com"), 1);
        s.record_visit("https://a.com", "A nueva").unwrap();
        s.record_visit("https://a.com", "").unwrap();
        assert_eq!(contar_visitas(&s, "https://a.com"), 3);
        // El título vacío no pisa el anterior.
        assert_eq!(listado(&s, "", 10), [par("https://a.com", "A nueva")]);
    }

    #[test]
    fn actualiza_titulo_ignorando_los_vacios() {
        let s = db();
        s.record_visit("https://a.com", "A").unwrap();
        s.update_title("https://a.com", "   ").unwrap();
        assert_eq!(listado(&s, "", 10), [par("https://a.com", "A")]);
        s.update_title("https://a.com", "Nuevo").unwrap();
        s.update_title("https://no-visitada.com", "X").unwrap();
        assert_eq!(listado(&s, "", 10), [par("https://a.com", "Nuevo")]);
    }

    #[test]
    fn visita_con_titulo_en_blanco_no_pisa_el_anterior() {
        let s = db();
        s.record_visit("https://a.com", "A").unwrap();
        s.record_visit("https://a.com", "   ").unwrap();
        assert_eq!(listado(&s, "", 10), [par("https://a.com", "A")]);
    }

    #[test]
    fn historial_ordena_por_ultima_visita_filtra_y_limita() {
        let s = db();
        for (url, titulo, fecha) in [
            ("https://uno.com", "Primero", 100),
            ("https://dos.com", "Segundo", 300),
            ("https://tres.com", "Tercero", 200),
        ] {
            s.record_visit(url, titulo).unwrap();
            fechar_visita(&s, url, fecha);
        }
        assert_eq!(
            listado(&s, "", 2),
            [
                par("https://dos.com", "Segundo"),
                par("https://tres.com", "Tercero")
            ]
        );
        // Filtra por título o por url.
        assert_eq!(
            listado(&s, "Primero", 10),
            [par("https://uno.com", "Primero")]
        );
        assert_eq!(
            listado(&s, "tres", 10),
            [par("https://tres.com", "Tercero")]
        );
        assert!(listado(&s, "nada", 10).is_empty());
    }

    #[test]
    fn autocompletado_prioriza_prefijos_de_url() {
        let s = db();
        let dia = 86_400;
        // Solo coincide por título, con muchas visitas.
        for _ in 0..50 {
            s.record_visit("https://otro.com", "rust").unwrap();
        }
        s.record_visit("https://www.rust-lang.org", "").unwrap();
        s.record_visit("https://rustup.rs", "").unwrap();
        s.record_visit("rust.local", "").unwrap();
        fechar_visita(&s, "https://www.rust-lang.org", 100 * dia);
        fechar_visita(&s, "https://rustup.rs", 105 * dia);
        fechar_visita(&s, "rust.local", 101 * dia);
        fechar_visita(&s, "https://otro.com", 100 * dia);
        let urls: Vec<String> = s
            .autocomplete("rust", 10)
            .into_iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(
            urls,
            [
                "https://rustup.rs",
                "rust.local",
                "https://www.rust-lang.org",
                "https://otro.com"
            ]
        );
        assert_eq!(s.autocomplete("rust", 2).len(), 2);
        assert!(s.autocomplete("nada", 10).is_empty());
    }

    #[test]
    fn autocompletado_puntua_visitas_y_recencia() {
        let s = db();
        let dia = 86_400;
        // Puntuación: visitas * 2 + día de la última visita.
        for _ in 0..3 {
            s.record_visit("https://pag-frecuente.com", "").unwrap();
        }
        s.record_visit("https://pag-reciente.com", "").unwrap();
        fechar_visita(&s, "https://pag-frecuente.com", 100 * dia);
        fechar_visita(&s, "https://pag-reciente.com", 103 * dia);
        assert_eq!(s.autocomplete("pag", 1)[0].0, "https://pag-frecuente.com");
        fechar_visita(&s, "https://pag-reciente.com", 105 * dia);
        assert_eq!(s.autocomplete("pag", 1)[0].0, "https://pag-reciente.com");
    }

    #[test]
    fn autocompletado_no_trata_http_sin_s_como_prefijo() {
        let s = db();
        s.record_visit("http://abc.com", "").unwrap();
        s.record_visit("https://abc.org", "").unwrap();
        fechar_visita(&s, "http://abc.com", 200 * 86_400);
        fechar_visita(&s, "https://abc.org", 100 * 86_400);
        // Comportamiento actual; ver informe
        assert_eq!(s.autocomplete("abc", 10)[0].0, "https://abc.org");
    }

    #[test]
    fn comodines_de_like_se_buscan_como_texto() {
        let s = db();
        s.record_visit("https://a.com", "A").unwrap();
        assert!(s.autocomplete("%", 10).is_empty());
        assert!(s.autocomplete("_", 10).is_empty());
        assert!(listado(&s, "a_com", 10).is_empty());
        s.record_visit("https://b.com/x_y%20", r"C:\tmp").unwrap();
        assert_eq!(s.autocomplete("x_y%", 10).len(), 1);
        assert_eq!(listado(&s, r"C:\tmp", 10).len(), 1);
    }

    #[test]
    fn sesion_ida_y_vuelta_con_activa_y_grupos() {
        let mut s = db();
        let tabs = vec![
            ("https://a.com".to_owned(), "A".to_owned(), None, true, None),
            (
                "https://b.com".to_owned(),
                "B".to_owned(),
                Some(3),
                false,
                None,
            ),
            (
                "https://c.com".to_owned(),
                "C".to_owned(),
                Some(0),
                false,
                None,
            ),
        ];
        s.save_session(&tabs, 1, &[]).unwrap();
        assert_eq!(s.load_session().unwrap(), (tabs, 1));
    }

    #[test]
    fn guardar_sesion_reemplaza_la_anterior() {
        let mut s = db();
        let vieja = vec![
            (
                "https://a.com".to_owned(),
                "A".to_owned(),
                Some(1),
                false,
                None,
            ),
            (
                "https://b.com".to_owned(),
                "B".to_owned(),
                None,
                false,
                None,
            ),
        ];
        s.save_session(&vieja, 1, &[grupo(1, "Viejo", [1, 2, 3], false)])
            .unwrap();
        let nueva = vec![(
            "https://c.com".to_owned(),
            "C".to_owned(),
            None,
            false,
            None,
        )];
        s.save_session(&nueva, 0, &[]).unwrap();
        assert_eq!(s.load_session().unwrap(), (nueva, 0));
        assert!(s.load_groups().is_empty());
    }

    #[test]
    fn sesion_vacia_o_indice_fuera_de_rango() {
        let mut s = db();
        assert_eq!(s.load_session().unwrap(), (Vec::new(), 0));
        let tabs = vec![("https://a.com".to_owned(), String::new(), None, false, None)];
        s.save_session(&tabs, 7, &[]).unwrap();
        assert_eq!(s.load_session().unwrap(), (tabs, 0));
    }

    #[test]
    fn carga_grupos_ordenados_por_id() {
        let mut s = db();
        let grupos = [
            grupo(5, "Cinco", [0x00, 0x0a, 0xff], true),
            grupo(0, "Cero", [0x7c, 0x3a, 0xed], false),
        ];
        s.save_session(&[], 0, &grupos).unwrap();
        let leidos: Vec<_> = s
            .load_groups()
            .into_iter()
            .map(|g| (g.id, g.name, g.color, g.collapsed))
            .collect();
        assert_eq!(
            leidos,
            [
                (0, "Cero".to_owned(), [0x7c, 0x3a, 0xed], false),
                (5, "Cinco".to_owned(), [0x00, 0x0a, 0xff], true),
            ]
        );
    }

    #[test]
    fn sesion_guardada_con_urls_antiguas_se_normaliza() {
        let mut s = db();
        let tabs = vec![
            ("kaze://newtab".to_owned(), String::new(), None, false, None),
            (
                "kaze://private".to_owned(),
                String::new(),
                None,
                false,
                None,
            ),
        ];
        s.save_session(&tabs, 0, &[]).unwrap();
        let urls: Vec<String> = s
            .load_session()
            .unwrap()
            .0
            .into_iter()
            .map(|t| t.0)
            .collect();
        assert_eq!(urls, ["ascua://newtab", "ascua://private"]);
    }

    #[test]
    fn esquema_antiguo_recibe_la_columna_de_grupo() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE session_tabs (
                id        INTEGER PRIMARY KEY,
                position  INTEGER NOT NULL,
                url       TEXT NOT NULL,
                title     TEXT NOT NULL DEFAULT '',
                is_active INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO session_tabs (position, url, title, is_active)
            VALUES (0, 'https://a.com', 'A', 1);",
        )
        .unwrap();
        let s = Storage::from_connection(conn).unwrap();
        assert_eq!(
            s.load_session().unwrap(),
            (
                vec![(
                    "https://a.com".to_owned(),
                    "A".to_owned(),
                    None,
                    false,
                    None
                )],
                0
            )
        );
    }

    #[test]
    fn la_sesion_de_la_0_2_0_gana_las_fijadas_sin_perder_nada() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE session_tabs (
                id        INTEGER PRIMARY KEY,
                position  INTEGER NOT NULL,
                url       TEXT NOT NULL,
                title     TEXT NOT NULL DEFAULT '',
                is_active INTEGER NOT NULL DEFAULT 0,
                group_id  INTEGER
            );
            CREATE TABLE tab_groups (
                id        INTEGER PRIMARY KEY,
                name      TEXT NOT NULL DEFAULT '',
                color     TEXT NOT NULL DEFAULT '',
                collapsed INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO session_tabs (position, url, title, is_active, group_id)
            VALUES (0, 'https://a.com', 'A', 0, NULL), (1, 'https://b.com', 'B', 1, 2);
            INSERT INTO tab_groups VALUES (2, 'Trabajo', '7c3aed', 1);",
        )
        .unwrap();
        let mut s = Storage::from_connection(conn).unwrap();
        let antes = vec![
            (
                "https://a.com".to_owned(),
                "A".to_owned(),
                None,
                false,
                None,
            ),
            (
                "https://b.com".to_owned(),
                "B".to_owned(),
                Some(2),
                false,
                None,
            ),
        ];
        assert_eq!(s.load_session().unwrap(), (antes.clone(), 1));
        assert_eq!(s.load_groups()[0].name, "Trabajo");
        // Volver a abrirla no falla y lo fijado se conserva.
        let mut fijada = antes;
        fijada[0].3 = true;
        s.save_session(&fijada, 0, &[]).unwrap();
        let s = Storage::from_connection(s.conn).unwrap();
        assert_eq!(s.load_session().unwrap(), (fijada, 0));
    }

    #[test]
    fn el_favicon_de_una_fijada_sobrevive_al_reinicio() {
        let mut s = db();
        let icono: Arc<[u8]> = Arc::from([1u8, 2, 3].as_slice());
        let tabs = vec![(
            "https://a.com".to_owned(),
            "A".to_owned(),
            None,
            true,
            Some(icono),
        )];
        s.save_session(&tabs, 0, &[]).unwrap();
        // Volver a abrirla no intenta crear la columna otra vez.
        let s = Storage::from_connection(s.conn).unwrap();
        assert_eq!(s.load_session().unwrap(), (tabs, 0));
    }

    #[test]
    fn lista_blanca_de_adblock_se_activa_y_desactiva() {
        let s = db();
        assert!(s.load_adblock_whitelist().is_empty());
        s.set_site_adblock_off("a.com", true).unwrap();
        s.set_site_adblock_off("a.com", true).unwrap();
        s.set_site_adblock_off("b.com", true).unwrap();
        s.set_site_adblock_off("b.com", false).unwrap();
        let lista = s.load_adblock_whitelist();
        assert_eq!(lista.len(), 1);
        assert!(lista.contains("a.com"));
    }

    #[test]
    fn color_hex_valido_con_y_sin_almohadilla() {
        assert_eq!(parse_hex_color("7c3aed"), [0x7c, 0x3a, 0xed]);
        assert_eq!(parse_hex_color("#7C3AED"), [0x7c, 0x3a, 0xed]);
        assert_eq!(parse_hex_color("##000102"), [0, 1, 2]);
        // Sobran caracteres: se ignoran.
        assert_eq!(parse_hex_color("11223344"), [0x11, 0x22, 0x33]);
    }

    #[test]
    fn color_hex_corto_usa_el_color_por_defecto() {
        let defecto = [0x7a, 0xa2, 0xf7];
        assert_eq!(parse_hex_color(""), defecto);
        assert_eq!(parse_hex_color("fff"), defecto);
        assert_eq!(parse_hex_color("#12345"), defecto);
    }

    #[test]
    fn color_hex_con_caracteres_invalidos_da_ceros() {
        // Comportamiento actual; ver informe
        assert_eq!(parse_hex_color("zzzzzz"), [0, 0, 0]);
        assert_eq!(parse_hex_color("ffzz10"), [0xff, 0, 0x10]);
        assert_eq!(parse_hex_color("ééé"), [0, 0, 0]);
    }

    fn carpeta_vacia(nombre: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ascua-ro-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn archivos(dir: &std::path::Path) -> Vec<String> {
        let mut nombres: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        nombres
    }

    /// Base como la de la aplicación (en WAL) con las actualizaciones apagadas.
    fn base_apagada(dir: &std::path::Path) -> Storage {
        let conn = Connection::open(dir.join("ascua.db")).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        let storage = Storage::from_connection(conn).unwrap();
        storage.set_setting("auto_update", "false").unwrap();
        storage
    }

    #[test]
    fn solo_lectura_no_crea_nada() {
        // Con caracteres que en una URI hay que escapar.
        let dir = carpeta_vacia("nada #1 100% ñ");
        let ruta = dir.to_str().unwrap();
        let ausente = dir.join("no-existe");
        assert!(Storage::solo_lectura(ausente.to_str().unwrap()).is_none());
        assert!(!ausente.exists());
        assert!(Storage::solo_lectura(ruta).is_none());
        assert!(archivos(&dir).is_empty());
        // Cerrada del todo: se lee sin que aparezcan `-wal` ni `-shm`.
        drop(base_apagada(&dir));
        assert_eq!(archivos(&dir), ["ascua.db"]);
        let lectura = Storage::solo_lectura(ruta).unwrap();
        assert_eq!(lectura.get_setting("auto_update").as_deref(), Some("false"));
        assert!(lectura.set_setting("auto_update", "true").is_err());
        drop(lectura);
        assert_eq!(archivos(&dir), ["ascua.db"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn solo_lectura_ve_lo_que_sigue_en_el_wal() {
        let dir = carpeta_vacia("wal");
        let abierta = base_apagada(&dir);
        let lectura = Storage::solo_lectura(dir.to_str().unwrap()).unwrap();
        assert_eq!(lectura.get_setting("auto_update").as_deref(), Some("false"));
        drop((lectura, abierta));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn solo_lectura_no_toca_una_migracion_a_medias() {
        let dir = carpeta_vacia("a-medias");
        drop(base_apagada(&dir));
        std::fs::write(dir.join("kaze.db-wal"), b"x").unwrap();
        assert!(Storage::solo_lectura(dir.to_str().unwrap()).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn el_ajuste_guardado_decide_si_se_aplica_al_arrancar() {
        use crate::settings::EnvOverrides;
        let dir = carpeta_vacia("ajuste");
        let ruta = dir.to_str().unwrap();
        let sin = EnvOverrides::default();
        // Sin base de datos, el defecto: encendido.
        assert!(sin.auto_update_guardado(ruta));
        drop(base_apagada(&dir));
        assert!(!sin.auto_update_guardado(ruta));
        let apagado = EnvOverrides {
            auto_update: Some(false),
            ..EnvOverrides::default()
        };
        std::fs::write(dir.join("ascua.db"), b"esto no es una base de datos").unwrap();
        assert!(sin.auto_update_guardado(ruta), "ilegible = defecto");
        assert!(!apagado.auto_update_guardado(ruta));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
