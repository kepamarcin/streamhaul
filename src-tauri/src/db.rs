use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

/// Pojedynczy wpis w rejestrze pobrań.
#[derive(Serialize, Clone)]
pub struct Record {
    pub id: i64,
    pub url: String,
    pub title: Option<String>,
    pub format: String,
    pub quality: String,
    pub filepath: Option<String>,
    pub filesize: Option<i64>,
    pub status: String, // "ok" | "low_res" | "error"
    pub error: Option<String>,
    pub created_at: String,
    /// Czy plik nadal istnieje we wskazanej lokalizacji (wyliczane przy odczycie).
    pub exists: bool,
}

/// Opakowanie połączenia, trzymane w stanie Tauri.
pub struct Db(pub Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS downloads (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                url        TEXT NOT NULL,
                title      TEXT,
                format     TEXT NOT NULL,
                quality    TEXT NOT NULL,
                filepath   TEXT,
                filesize   INTEGER,
                status     TEXT NOT NULL,
                error      TEXT,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_downloads_url ON downloads(url);
            CREATE INDEX IF NOT EXISTS idx_downloads_created ON downloads(created_at);
            "#,
        )?;
        Ok(Db(Mutex::new(conn)))
    }

    pub fn insert(
        &self,
        url: &str,
        title: Option<&str>,
        format: &str,
        quality: &str,
        filepath: Option<&str>,
        filesize: Option<i64>,
        status: &str,
        error: Option<&str>,
    ) -> anyhow::Result<()> {
        let now = chrono::Local::now().to_rfc3339();
        let conn = self.0.lock().unwrap();
        conn.execute(
            "INSERT INTO downloads
                (url, title, format, quality, filepath, filesize, status, error, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![url, title, format, quality, filepath, filesize, status, error, now],
        )?;
        Ok(())
    }

    pub fn history(&self, limit: i64) -> anyhow::Result<Vec<Record>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, url, title, format, quality, filepath, filesize, status, error, created_at
             FROM downloads ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([limit], |r| {
                let filepath: Option<String> = r.get(5)?;
                // sprawdzamy, czy plik nadal jest na dysku w lokalizacji pobrań
                let exists = filepath
                    .as_deref()
                    .map(|p| Path::new(p).exists())
                    .unwrap_or(false);
                Ok(Record {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    format: r.get(3)?,
                    quality: r.get(4)?,
                    filepath,
                    filesize: r.get(6)?,
                    status: r.get(7)?,
                    error: r.get(8)?,
                    created_at: r.get(9)?,
                    exists,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Usuwa wpis z rejestru. Gdy delete_file == true, kasuje też plik z dysku.
    pub fn remove(&self, id: i64, delete_file: bool) -> anyhow::Result<()> {
        let conn = self.0.lock().unwrap();
        if delete_file {
            let path: Option<String> = conn
                .query_row("SELECT filepath FROM downloads WHERE id = ?1", [id], |r| r.get(0))
                .optional()?;
            if let Some(p) = path {
                let _ = std::fs::remove_file(p); // brak pliku nie jest błędem
            }
        }
        conn.execute("DELETE FROM downloads WHERE id = ?1", [id])?;
        Ok(())
    }
}
