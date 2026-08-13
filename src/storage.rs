//! Único módulo que toca SQLite (regla de Arquitectura.md).
//! Por ahora: sesión (session_tabs). Historial y bookmarks vienen después.

use rusqlite::{params, Connection};

use crate::tabs::TabGroup;

pub struct Bookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub folder: Option<i64>,
}

fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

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
                is_active INTEGER NOT NULL DEFAULT 0,
                group_id  INTEGER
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
            );",
        )?;
        // Migración para DBs previas a los grupos: añade la columna si falta.
        let _ = conn.execute("ALTER TABLE session_tabs ADD COLUMN group_id INTEGER", []);
        Ok(Self { conn })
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

    // ---- Marcadores y carpetas ----

    pub fn bookmark_id(&self, url: &str) -> Option<i64> {
        self.conn
            .query_row("SELECT id FROM bookmarks WHERE url = ?1", params![url], |r| {
                r.get(0)
            })
            .ok()
    }

    pub fn add_bookmark(&self, url: &str, title: &str, folder: Option<i64>) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO bookmarks (url, title, folder_id, created_at) VALUES (?1, ?2, ?3, ?4)",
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
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, url, title, folder_id FROM bookmarks ORDER BY created_at DESC",
        ) else {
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
        self.conn
            .execute("INSERT INTO bookmark_folders (name) VALUES (?1)", params![name])?;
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
             WHERE url LIKE '%' || ?1 || '%' OR title LIKE '%' || ?1 || '%'
             ORDER BY
                CASE WHEN url LIKE ?1 || '%'
                       OR url LIKE 'https://' || ?1 || '%'
                       OR url LIKE 'https://www.' || ?1 || '%'
                     THEN 0 ELSE 1 END,
                (visit_count * 2) + (last_visit_at / 86400) DESC
             LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![term, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        match rows {
            Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_session(
        &mut self,
        tabs: &[(String, String, Option<u32>)],
        active: usize,
        groups: &[TabGroup],
    ) -> rusqlite::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;
        for (i, (url, title, group)) in tabs.iter().enumerate() {
            tx.execute(
                "INSERT INTO session_tabs (position, url, title, is_active, group_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![i as i64, url, title, (i == active) as i64, group],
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

    /// Historial para el panel: term vacío = recientes; con term filtra por url/título.
    pub fn history_list(&self, term: &str, limit: usize) -> Vec<(String, String)> {
        // Con term vacío el LIKE '%%' matchea todo → recientes.
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT url, title FROM history
             WHERE url LIKE '%' || ?1 || '%' OR title LIKE '%' || ?1 || '%'
             ORDER BY last_visit_at DESC LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![term, limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        match rows {
            Ok(rows) => rows.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Devuelve (tabs como (url, título, group_id), índice activo). Vacío si no hay sesión.
    pub fn load_session(&self) -> rusqlite::Result<(Vec<(String, String, Option<u32>)>, usize)> {
        let mut stmt = self.conn.prepare(
            "SELECT url, title, is_active, group_id FROM session_tabs ORDER BY position",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<i64>>(3)?,
            ))
        })?;
        let mut tabs = Vec::new();
        let mut active = 0usize;
        for row in rows {
            let (url, title, is_active, group) = row?;
            if is_active != 0 {
                active = tabs.len();
            }
            tabs.push((url, title, group.map(|g| g as u32)));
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
