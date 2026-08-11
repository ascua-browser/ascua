//! Único módulo que toca SQLite (regla de Arquitectura.md).
//! Por ahora: sesión (session_tabs). Historial y bookmarks vienen después.

use rusqlite::{params, Connection};

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn new() -> rusqlite::Result<Self> {
        let dir = format!("{}\\kaze", std::env::var("APPDATA").unwrap_or_default());
        let _ = std::fs::create_dir_all(&dir);
        let conn = Connection::open(format!("{dir}\\kaze.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS session_tabs (
                id        INTEGER PRIMARY KEY,
                position  INTEGER NOT NULL,
                url       TEXT NOT NULL,
                title     TEXT NOT NULL DEFAULT '',
                is_active INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        Ok(Self { conn })
    }

    pub fn save_session(
        &mut self,
        tabs: &[(String, String)],
        active: usize,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;
        for (i, (url, title)) in tabs.iter().enumerate() {
            tx.execute(
                "INSERT INTO session_tabs (position, url, title, is_active)
                 VALUES (?1, ?2, ?3, ?4)",
                params![i as i64, url, title, (i == active) as i64],
            )?;
        }
        tx.commit()
    }

    /// Devuelve (tabs como (url, título), índice activo). Vacío si no hay sesión.
    pub fn load_session(&self) -> rusqlite::Result<(Vec<(String, String)>, usize)> {
        let mut stmt = self
            .conn
            .prepare("SELECT url, title, is_active FROM session_tabs ORDER BY position")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let mut tabs = Vec::new();
        let mut active = 0usize;
        for row in rows {
            let (url, title, is_active) = row?;
            if is_active != 0 {
                active = tabs.len();
            }
            tabs.push((url, title));
        }
        Ok((tabs, active))
    }
}
