use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
    data_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    pub content: String,
    pub content_hash: String,
    pub clip_type: String,
    pub language: Option<String>,
    pub source_app: Option<String>,
    pub is_pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl Database {
    pub fn new(app_data_dir: &PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
        let db_path = app_data_dir.join("clipray.db");
        let conn =
            Connection::open(&db_path).map_err(|e| format!("Failed to open database: {}", e))?;

        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA foreign_keys=ON;",
        )
        .map_err(|e| e.to_string())?;

        let db = Database {
            conn: Mutex::new(conn),
            data_dir: app_data_dir.clone(),
        };
        db.init_tables()?;
        db.seed_default_snippets()?;
        Ok(db)
    }

    fn init_tables(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS clips (
                id          TEXT PRIMARY KEY,
                content     TEXT NOT NULL,
                content_hash TEXT NOT NULL,
                type        TEXT NOT NULL DEFAULT 'text',
                language    TEXT,
                source_app  TEXT,
                is_pinned   INTEGER NOT NULL DEFAULT 0,
                created_at  TEXT NOT NULL,
                updated_at  TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_clips_hash ON clips(content_hash);
            CREATE INDEX IF NOT EXISTS idx_clips_pinned ON clips(is_pinned);
            CREATE INDEX IF NOT EXISTS idx_clips_created ON clips(created_at);

            CREATE TABLE IF NOT EXISTS snippets (
                id          TEXT PRIMARY KEY,
                name        TEXT NOT NULL,
                content     TEXT NOT NULL,
                language    TEXT,
                tags        TEXT,
                created_at  TEXT NOT NULL,
                updated_at  TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_snippets_name ON snippets(name);",
        )
        .map_err(|e| format!("Failed to create tables: {}", e))?;
        Ok(())
    }

    fn seed_default_snippets(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM snippets", [], |r| r.get(0),
        ).map_err(|e| e.to_string())?;
        if count > 0 {
            return Ok(());
        }
        let now = chrono::Utc::now().to_rfc3339();
        let defaults = vec![
            ("Hello World (Python)", "print(\"Hello, {{name}}!\")", Some("python"), Some("python, hello")),
            ("Arrow Function (JS)", "const greet = (name: string) => {\n  return `Hello, ${name}!`;\n};", Some("typescript"), Some("javascript, typescript, arrow")),
            ("Debug Print (Rust)", "println!(\"[{{module}}] {{variable}} = {:?}\", {{variable}});", Some("rust"), Some("rust, debug")),
        ];
        for (name, content, lang, tags) in defaults {
            conn.execute(
                "INSERT INTO snippets (id, name, content, language, tags, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![uuid::Uuid::new_v4().to_string(), name, content, lang, tags, now, now],
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn insert_clip(&self, clip: &Clip) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        // Check for duplicate by content hash
        let exists: bool = conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM clips WHERE content_hash = ?1",
                params![clip.content_hash],
                |row| row.get(0),
            )
            .unwrap_or(false);

        if exists {
            return Ok(false);
        }

        conn.execute(
            "INSERT INTO clips (id, content, content_hash, type, language, source_app, is_pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                clip.id,
                clip.content,
                clip.content_hash,
                clip.clip_type,
                clip.language,
                clip.source_app,
                clip.is_pinned as i32,
                clip.created_at,
                clip.updated_at,
            ],
        )
        .map_err(|e| format!("Failed to insert clip: {}", e))?;

        Ok(true)
    }

    pub fn get_clips_count(&self) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clips", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        Ok(count)
    }

    pub fn get_clips(&self, offset: i64, limit: i64) -> Result<Vec<Clip>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, content, content_hash, type, language, source_app, is_pinned, created_at, updated_at
                 FROM clips
                 ORDER BY is_pinned DESC, created_at DESC
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(|e| e.to_string())?;

        let clips = stmt
            .query_map(params![limit, offset], |row| {
                Ok(Clip {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    content_hash: row.get(2)?,
                    clip_type: row.get(3)?,
                    language: row.get(4)?,
                    source_app: row.get(5)?,
                    is_pinned: row.get::<_, i32>(6)? != 0,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?
            .filter_map(|c| c.ok())
            .collect();

        Ok(clips)
    }

    pub fn search_clips(&self, query: &str, limit: i64) -> Result<Vec<Clip>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let pattern = format!("%{}%", query);
        let mut stmt = conn
            .prepare(
                "SELECT id, content, content_hash, type, language, source_app, is_pinned, created_at, updated_at
                 FROM clips
                 WHERE content LIKE ?1
                 ORDER BY is_pinned DESC, created_at DESC
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;

        let clips = stmt
            .query_map(params![pattern, limit], |row| {
                Ok(Clip {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    content_hash: row.get(2)?,
                    clip_type: row.get(3)?,
                    language: row.get(4)?,
                    source_app: row.get(5)?,
                    is_pinned: row.get::<_, i32>(6)? != 0,
                    created_at: row.get(7)?,
                    updated_at: row.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?
            .filter_map(|c| c.ok())
            .collect();

        Ok(clips)
    }

    pub fn delete_clip(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM clips WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete clip: {}", e))?;
        Ok(())
    }

    pub fn clear_clips(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM clips WHERE is_pinned = 0", params![])
            .map_err(|e| format!("Failed to clear clips: {}", e))?;
        Ok(())
    }

    /// Delete oldest unpinned clips so total count <= keep
    pub fn prune_clips(&self, keep: i64) -> Result<(), String> {
        if keep <= 0 {
            return Ok(());
        }
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM clips", [], |r| r.get(0),
        ).map_err(|e| e.to_string())?;
        if count <= keep {
            return Ok(());
        }
        let excess = count - keep;
        conn.execute(
            "DELETE FROM clips WHERE is_pinned = 0 AND id IN (
                SELECT id FROM clips WHERE is_pinned = 0 ORDER BY created_at ASC LIMIT ?1
            )",
            params![excess],
        ).map_err(|e| format!("Failed to prune clips: {}", e))?;
        Ok(())
    }

    pub fn toggle_pin(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let pinned: bool = conn
            .query_row(
                "SELECT is_pinned FROM clips WHERE id = ?1",
                params![id],
                |row| row.get::<_, i32>(0).map(|v| v != 0),
            )
            .map_err(|e| format!("Clip not found: {}", e))?;

        let new_pinned = !pinned;
        conn.execute(
            "UPDATE clips SET is_pinned = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![new_pinned as i32, id],
        )
        .map_err(|e| format!("Failed to toggle pin: {}", e))?;

        Ok(new_pinned)
    }

    /// Save image bytes as a PNG file, returns the relative path (e.g. "images/<id>.png")
    pub fn save_image(&self, id: &str, data: &[u8]) -> Result<String, String> {
        let images_dir = self.data_dir.join("images");
        std::fs::create_dir_all(&images_dir).map_err(|e| e.to_string())?;
        let filename = format!("{}.png", id);
        let path = images_dir.join(&filename);
        std::fs::write(&path, data).map_err(|e| e.to_string())?;
        Ok(format!("images/{}", filename))
    }

    /// Get the full path for a relative image path
    pub fn image_path(&self, relative: &str) -> PathBuf {
        self.data_dir.join(relative)
    }

    // ── Snippet CRUD ──

    pub fn create_snippet(&self, snippet: &Snippet) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO snippets (id, name, content, language, tags, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                snippet.id, snippet.name, snippet.content,
                snippet.language, snippet.tags,
                snippet.created_at, snippet.updated_at,
            ],
        ).map_err(|e| format!("Failed to create snippet: {}", e))?;
        Ok(())
    }

    pub fn get_snippets(&self) -> Result<Vec<Snippet>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, name, content, language, tags, created_at, updated_at FROM snippets ORDER BY updated_at DESC")
            .map_err(|e| e.to_string())?;
        let snippets = stmt
            .query_map([], |row| {
                Ok(Snippet {
                    id: row.get(0)?, name: row.get(1)?, content: row.get(2)?,
                    language: row.get(3)?, tags: row.get(4)?,
                    created_at: row.get(5)?, updated_at: row.get(6)?,
                })
            }).map_err(|e| e.to_string())?
            .filter_map(|s| s.ok())
            .collect();
        Ok(snippets)
    }

    pub fn update_snippet(&self, snippet: &Snippet) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE snippets SET name=?1, content=?2, language=?3, tags=?4, updated_at=?5 WHERE id=?6",
            params![snippet.name, snippet.content, snippet.language, snippet.tags, snippet.updated_at, snippet.id],
        ).map_err(|e| format!("Failed to update snippet: {}", e))?;
        Ok(())
    }

    pub fn delete_snippet(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM snippets WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed to delete snippet: {}", e))?;
        Ok(())
    }

    // ── Sync helpers ──

    /// Export all clips as a JSON string for sync
    pub fn export_clips_json(&self) -> Result<String, String> {
        let clips = self.get_clips(0, 10000)?;
        serde_json::to_string(&clips).map_err(|e| e.to_string())
    }

    /// Import clips from a JSON string (merge: newer wins on conflict)
    pub fn import_clips(&self, json: &str) -> Result<usize, String> {
        let remote_clips: Vec<Clip> =
            serde_json::from_str(json).map_err(|e| format!("Invalid sync data: {}", e))?;

        let local_clips = self.get_clips(0, 10000)?;
        let local_map: std::collections::HashMap<String, &Clip> = local_clips
            .iter()
            .map(|c| (c.id.clone(), c))
            .collect();

        let mut imported = 0;
        for remote in remote_clips {
            if let Some(local) = local_map.get(&remote.id) {
                // Conflict resolution: newer wins
                if remote.updated_at > local.updated_at {
                    self.upsert_clip(&remote)?;
                    imported += 1;
                }
            } else {
                // New clip
                self.insert_clip(&remote)?;
                imported += 1;
            }
        }
        Ok(imported)
    }

    /// Upsert a single clip (used by sync)
    pub fn upsert_clip(&self, clip: &Clip) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO clips (id, content, content_hash, type, language, source_app, is_pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                clip.id,
                clip.content,
                clip.content_hash,
                clip.clip_type,
                clip.language,
                clip.source_app,
                clip.is_pinned as i32,
                clip.created_at,
                clip.updated_at,
            ],
        )
        .map_err(|e| format!("Failed to upsert clip: {}", e))?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub id: String,
    pub name: String,
    pub content: String,
    pub language: Option<String>,
    pub tags: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}
