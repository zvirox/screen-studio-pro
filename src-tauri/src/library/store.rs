use crate::util::error::CoreError;
use rusqlite::Connection;
use rusqlite::OptionalExtension;
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

/* Library index — DATABASE.md is the law: SQLite via rusqlite, WAL journal,
hand-rolled `PRAGMA user_version` migrations over embedded .sql files
(§1, §8). Files live on disk; the DB is an index, never a data warehouse.

§6 role split: this 0.8 connection serves the UI commands (prefs). The
pipeline's dedicated writer connection joins with task 1.6 — until then
one Mutex<Connection> is the honest shape. §6.3: every query is
parameterized; no string-built SQL. */

/// Allowed `ui_prefs` key namespaces (DATABASE §2.2/§3: hud.*, pip.*, last.*).
const PREF_NAMESPACES: [&str; 3] = ["hud.", "pip.", "last."];

/// (version, sql) applied in ascending order — §8: order is the identity.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../../sql/0001_recordings.sql")),
    (2, include_str!("../../sql/0002_ui_prefs.sql")),
    (3, include_str!("../../sql/0003_auto_split.sql")),
];

/// Open the connection and set session pragmas (§1/§6.4).
fn open_connection(path: &Path) -> Result<Connection, CoreError> {
    let conn = Connection::open(path).map_err(db_error)?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(db_error)?;
    conn.busy_timeout(std::time::Duration::from_millis(500))
        .map_err(db_error)?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(db_error)?;
    Ok(conn)
}

fn db_error(err: rusqlite::Error) -> CoreError {
    // §6.1: the library index is private metadata — failures are disk-family.
    tracing::error!(error = %err, "library db failure");
    CoreError::disk(
        "disk.write_failed",
        true,
        "ScreenStudio Pro can't access its recordings library on disk.",
    )
}

/// §8 runner: apply pending migrations in order. Each one runs inside a
/// single transaction that ALSO bumps `user_version`, so a failed migration
/// leaves the version at the last good step with no partial schema.
fn migrate(conn: &Connection) -> Result<(), CoreError> {
    migrate_with(conn, MIGRATIONS)
}

fn migrate_with(conn: &Connection, migrations: &[(i64, &str)]) -> Result<(), CoreError> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_error)?;
    for &(version, sql) in migrations {
        if version <= current {
            continue;
        }
        conn.execute_batch(&format!(
            "BEGIN; {sql}; PRAGMA user_version = {version}; COMMIT;"
        ))
        .map_err(|err| {
            tracing::error!(version, error = %err, "library migration failed");
            let _ = conn.execute_batch("ROLLBACK;");
            db_error(err)
        })?;
    }
    Ok(())
}

/// Shared handle for the managed state. `None` = the store failed to open
/// at boot — commands degrade to a typed error instead of crashing the app.
pub struct LibraryHandle(Option<LibraryStore>);

impl LibraryHandle {
    pub fn open(data_dir: &Path) -> Self {
        match LibraryStore::open(data_dir) {
            Ok(store) => Self(Some(store)),
            Err(err) => {
                tracing::error!(code = %err.code(), "library store unavailable at boot");
                Self(None)
            }
        }
    }

    pub fn unavailable_error() -> CoreError {
        CoreError::disk(
            "disk.write_failed",
            true,
            "The recordings library is unavailable. Restart the app to retry.",
        )
    }

    fn with_store<T>(
        &self,
        f: impl FnOnce(&LibraryStore) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let store = self.0.as_ref().ok_or_else(Self::unavailable_error)?;
        f(store)
    }

    /// API §2.6 `prefs_get`: one key, or all keys when `key` is empty.
    pub fn prefs_get(&self, key: &str) -> Result<Value, CoreError> {
        self.with_store(|store| store.prefs_get(key))
    }

    /// API §2.6 `prefs_set`: validated upsert, echoes {key, value}.
    pub fn prefs_set(&self, key: &str, value: &Value) -> Result<Value, CoreError> {
        self.with_store(|store| store.prefs_set(key, value))
    }

    /// Task 1.6: upsert a finalized take (DATABASE §6: the pipeline flow
    /// is the writer). Returns the row id for the finished payload.
    #[cfg(feature = "encode")]
    pub fn record_finalize(&self, rec: &FinalizedRecording) -> Result<i64, CoreError> {
        self.with_store(|store| store.record_finalize(rec))
    }

    /// Task 5.2: paged library grid query (API §2.4 `library_list`).
    #[allow(dead_code)]
    pub fn library_list(
        &self,
        filter: LibraryListFilter,
        sort: LibraryListSort,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<LibraryListItem>, i64), CoreError> {
        self.with_store(|store| store.library_list(&filter, &sort, limit, offset))
    }

    /// Task 5.2: fetch a single library row by id (API §2.4 `library_get`).
    #[allow(dead_code)]
    pub fn library_get(&self, id: i64) -> Result<Option<LibraryListItem>, CoreError> {
        self.with_store(|store| store.library_get(id))
    }

    /// Task 5.2: soft-delete a library row (API §2.4 `library_delete`).
    #[allow(dead_code)]
    pub fn library_delete(&self, id: i64) -> Result<(), CoreError> {
        self.with_store(|store| store.library_delete(id))
    }

    /// Audit Phase 4: files a trash-delete must move (main media, every
    /// auto-split segment, thumbnail). Validates the row exactly like
    /// `library_delete` (missing/deleted → not_found, recording →
    /// bad_state) so no file moves when the row cannot be deleted.
    #[cfg(feature = "encode")]
    pub fn deletion_files(&self, id: i64) -> Result<Vec<std::path::PathBuf>, CoreError> {
        self.with_store(|store| store.deletion_files(id))
    }
}

pub struct LibraryStore {
    conn: Mutex<Connection>,
}

/// A finalized take, exactly as the library index wants it (DATABASE
/// §2.1). Built by the IPC stop path from `StopOutcome`; the JSON value
/// columns stay NULL until audio (M4), chapters (flow 7.2) and
/// thumbnails (5.1) exist. `kind` is pinned to `recording` until the
/// V2 seam is used.
pub struct FinalizedRecording {
    pub path: String,
    pub container: String,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub size_bytes: u64,
    pub encoder: String,
    pub is_hw_encoder: bool,
    pub created_at: String,
    pub updated_at: String,
    /// DATABASE §2.1 `audio_json` — the take's audio description, as the
    /// JSON array text (None = video-only take, column stays NULL).
    pub audio_json: Option<String>,
    /// DATABASE §2.1 `chapter_json` — the take's chapter markers, as the
    /// JSON array text (None = no flags on the take, column stays NULL).
    pub chapter_json: Option<String>,
    /// DATABASE §2.1 `segment_json` — ordered gapless segments of the ONE
    /// logical take (None = a single segment, column stays NULL).
    pub segment_json: Option<String>,
    /// DATABASE §2.1 `thumb_path` — the thumbnail PNG path (None = no
    /// thumb extracted yet; 5.1 sets it on finalize).
    pub thumb_path: Option<String>,
}

/// Task 5.2 — filter for `library_list` (API §2.4).
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct LibraryListFilter {
    pub status: Option<String>,
    pub kind: Option<String>,
    pub search: Option<String>,
}

/// Task 5.2 — sort for `library_list` (API §2.4).
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct LibraryListSort {
    pub field: String,
    pub direction: String,
}

/// Task 5.2 — one row of the library grid (API §2.4 `library_list` item).
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct LibraryListItem {
    pub id: i64,
    pub path: String,
    pub file_name: String,
    pub kind: String,
    pub container: String,
    pub status: String,
    pub duration_ms: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<i64>,
    pub size_bytes: i64,
    pub encoder: String,
    pub is_hw_encoder: i64,
    pub audio_json: Option<String>,
    pub chapter_json: Option<String>,
    pub segment_json: Option<String>,
    pub thumb_path: Option<String>,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl LibraryStore {
    pub fn open(data_dir: &Path) -> Result<Self, CoreError> {
        std::fs::create_dir_all(data_dir).map_err(|_| {
            CoreError::disk(
                "disk.path_unwritable",
                false,
                "ScreenStudio Pro can't create its data folder. Check the folder's permissions.",
            )
        })?;
        let path = data_dir.join("library.db");
        let conn = open_connection(&path)?;
        set_owner_only(&path);
        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn prefs_get(&self, key: &str) -> Result<Value, CoreError> {
        let conn = self.lock();
        if key.is_empty() {
            let mut stmt = conn
                .prepare("SELECT key, value_json FROM ui_prefs ORDER BY key")
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(db_error)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_error)?;
            let prefs = rows
                .into_iter()
                .map(|(k, json)| {
                    // §2.2: rows are app-written JSON; a corrupt row degrades
                    // to null rather than failing the whole listing.
                    serde_json::json!({ "key": k, "value": parse_json(&json).unwrap_or(Value::Null) })
                })
                .collect::<Vec<_>>();
            Ok(serde_json::json!({ "prefs": prefs }))
        } else {
            // `optional()`: a missing key is the normal first-run read
            // (the frontend probes unset prefs at boot), not a db failure
            // — routing QueryReturnedNoRows through `db_error` logged a
            // spurious ERROR at every startup.
            let json: Option<String> = conn
                .query_row(
                    "SELECT value_json FROM ui_prefs WHERE key = ?1",
                    [key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(db_error)?;
            Ok(serde_json::json!({
                "key": key,
                // Unknown keys read as null — prefs are optional by design.
                "value": json.as_deref().and_then(parse_json).unwrap_or(Value::Null),
            }))
        }
    }

    fn prefs_set(&self, key: &str, value: &Value) -> Result<Value, CoreError> {
        if !PREF_NAMESPACES.iter().any(|ns| key.starts_with(ns)) {
            return Err(CoreError::settings(
                "settings.invalid_value",
                false,
                "That preference key isn't recognized.",
            ));
        }
        // §2.2: value_json is a single valid JSON value — Value IS that guarantee.
        let json = value.to_string();
        let conn = self.lock();
        // §2.2 note: app-maintained timestamps; created_at wins on first write.
        conn.execute(
            "INSERT INTO ui_prefs (key, value_json) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')",
            rusqlite::params![key, json],
        )
        .map_err(db_error)?;
        Ok(serde_json::json!({ "key": key, "value": value }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the connection would poison the mutex; the
        // connection itself stays usable — recover it.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Task 5.2 — paged library grid query (API §2.4).
    /// Only `status='ready' AND deleted_at IS NULL` rows are served
    /// (DATABASE §5 partial index). `search` is LIKE on file_name/path.
    pub fn library_list(
        &self,
        filter: &LibraryListFilter,
        sort: &LibraryListSort,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<LibraryListItem>, i64), CoreError> {
        let conn = self.lock();

        // Build the WHERE clause from the filter.
        let mut where_sql = String::from("status = 'ready' AND deleted_at IS NULL");
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(status) = &filter.status {
            where_sql.push_str(" AND status = ?");
            params.push(Box::new(status.clone()));
        }
        if let Some(kind) = &filter.kind {
            where_sql.push_str(" AND kind = ?");
            params.push(Box::new(kind.clone()));
        }
        if let Some(search) = &filter.search {
            where_sql.push_str(" AND (file_name LIKE ? OR path LIKE ?)");
            let like = format!("%{}%", search);
            params.push(Box::new(like.clone()));
            params.push(Box::new(like));
        }

        // Count total matching rows.
        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let total: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM recordings WHERE {where_sql}"),
                param_refs.as_slice(),
                |row| row.get(0),
            )
            .map_err(db_error)?;

        // Build ORDER BY from the sort.
        let order_by = match sort.field.as_str() {
            "duration" => "duration_ms",
            "size" => "size_bytes",
            _ => "created_at", // default
        };
        let direction = if sort.direction == "asc" {
            "ASC"
        } else {
            "DESC"
        };

        // Fetch the page.
        let mut stmt = conn
            .prepare(&format!(
                "SELECT id, path, file_name, kind, container, status, duration_ms,
                 width, height, fps, size_bytes, encoder, is_hw_encoder,
                 audio_json, chapter_json, segment_json, thumb_path, deleted_at,
                 created_at, updated_at
                 FROM recordings WHERE {where_sql}
                 ORDER BY {order_by} {direction}
                 LIMIT ? OFFSET ?"
            ))
            .map_err(db_error)?;

        let mut all_param_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();
        all_param_refs.push(&limit);
        all_param_refs.push(&offset);

        let rows = stmt
            .query_map(all_param_refs.as_slice(), |row| {
                Ok(LibraryListItem {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    file_name: row.get(2)?,
                    kind: row.get(3)?,
                    container: row.get(4)?,
                    status: row.get(5)?,
                    duration_ms: row.get(6)?,
                    width: row.get(7)?,
                    height: row.get(8)?,
                    fps: row.get(9)?,
                    size_bytes: row.get(10)?,
                    encoder: row.get(11)?,
                    is_hw_encoder: row.get(12)?,
                    audio_json: row.get(13)?,
                    chapter_json: row.get(14)?,
                    segment_json: row.get(15)?,
                    thumb_path: row.get(16)?,
                    deleted_at: row.get(17)?,
                    created_at: row.get(18)?,
                    updated_at: row.get(19)?,
                })
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;

        Ok((rows, total))
    }

    /// Task 5.2 — fetch a single library row by id (API §2.4 `library_get`).
    pub fn library_get(&self, id: i64) -> Result<Option<LibraryListItem>, CoreError> {
        let conn = self.lock();
        let query_result = conn.query_row(
            "SELECT id, path, file_name, kind, container, status, duration_ms,
             width, height, fps, size_bytes, encoder, is_hw_encoder,
             audio_json, chapter_json, segment_json, thumb_path, deleted_at,
             created_at, updated_at
             FROM recordings WHERE id = ?1",
            [id],
            |row| {
                Ok(LibraryListItem {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    file_name: row.get(2)?,
                    kind: row.get(3)?,
                    container: row.get(4)?,
                    status: row.get(5)?,
                    duration_ms: row.get(6)?,
                    width: row.get(7)?,
                    height: row.get(8)?,
                    fps: row.get(9)?,
                    size_bytes: row.get(10)?,
                    encoder: row.get(11)?,
                    is_hw_encoder: row.get(12)?,
                    audio_json: row.get(13)?,
                    chapter_json: row.get(14)?,
                    segment_json: row.get(15)?,
                    thumb_path: row.get(16)?,
                    deleted_at: row.get(17)?,
                    created_at: row.get(18)?,
                    updated_at: row.get(19)?,
                })
            },
        );
        let row: Option<LibraryListItem> = match query_result {
            Ok(row) => Some(row),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(err) => return Err(db_error(err)),
        };
        Ok(row)
    }

    /// Task 5.2 — soft-delete a library row (API §2.4 `library_delete`).
    /// Sets `deleted_at` instead of removing the row (DATABASE §2.1).
    /// Returns an error if a recording is still in progress (ipc.bad_state).
    pub fn library_delete(&self, id: i64) -> Result<(), CoreError> {
        let conn = self.lock();
        let affected = conn
            .execute(
                "UPDATE recordings SET deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
                 WHERE id = ?1 AND deleted_at IS NULL AND status != 'recording'",
                [id],
            )
            .map_err(db_error)?;
        if affected == 0 {
            // Check if the row exists but is still recording.
            let status: Option<String> = conn
                .query_row("SELECT status FROM recordings WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(db_error)?;
            match status {
                Some(s) if s == "recording" => {
                    return Err(CoreError::ipc(
                        "ipc.bad_state",
                        false,
                        "Cannot delete a recording that is still in progress.",
                    ));
                }
                _ => {
                    return Err(CoreError::ipc(
                        "library.not_found",
                        false,
                        "No recording with that id exists.",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Audit Phase 4: media files belonging to one row (see handle docs).
    #[cfg(feature = "encode")]
    pub fn deletion_files(&self, id: i64) -> Result<Vec<std::path::PathBuf>, CoreError> {
        let conn = self.lock();
        let row = conn
            .query_row(
                "SELECT path, segment_json, thumb_path, status, deleted_at
                 FROM recordings WHERE id = ?1",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(db_error)?;
        let Some((path, segment_json, thumb_path, status, deleted_at)) = row else {
            return Err(CoreError::ipc(
                "library.not_found",
                false,
                "No recording with that id exists.",
            ));
        };
        if status == "recording" {
            return Err(CoreError::ipc(
                "ipc.bad_state",
                false,
                "Cannot delete a recording that is still in progress.",
            ));
        }
        if deleted_at.is_some() {
            return Err(CoreError::ipc(
                "library.not_found",
                false,
                "No recording with that id exists.",
            ));
        }
        let mut files = vec![std::path::PathBuf::from(&path)];
        if let Some(segments) = segment_json
            .as_deref()
            .and_then(|j| serde_json::from_str::<Value>(j).ok())
            .and_then(|v| v.as_array().cloned())
        {
            for segment in &segments {
                if let Some(p) = segment.get("path").and_then(Value::as_str) {
                    files.push(std::path::PathBuf::from(p));
                }
            }
        }
        if let Some(thumb) = thumb_path.filter(|t| !t.is_empty()) {
            files.push(std::path::PathBuf::from(thumb));
        }
        Ok(files)
    }

    /// Task 1.6 — the stop-path upsert (PLAN: "status finalizing→ready").
    /// Two writes inside ONE transaction: the row first exists as
    /// `finalizing` (crash between INSERT and the UPDATE leaves an honest
    /// `finalizing` row the library hides, not a fake `ready` one), then
    /// the UPDATE commits the final facts. `path` is the upsert key
    /// (§5); `created_at` survives a conflict (§2.1 note: the first
    /// write wins — session start is immutable history).
    // no-default builds compile this lib target without the stop path;
    // the store tests still exercise it, so allow dead code there.
    #[cfg_attr(not(feature = "encode"), allow(dead_code))]
    fn record_finalize(&self, rec: &FinalizedRecording) -> Result<i64, CoreError> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute(
            "INSERT INTO recordings
                (path, file_name, kind, container, status, size_bytes,
                 encoder, is_hw_encoder, created_at, updated_at)
             VALUES (?1, ?2, 'recording', ?3, 'finalizing', 0, ?4, ?5, ?6, ?7)
             ON CONFLICT(path) DO UPDATE SET
                file_name = excluded.file_name,
                container = excluded.container,
                status = 'finalizing',
                encoder = excluded.encoder,
                is_hw_encoder = excluded.is_hw_encoder,
                updated_at = excluded.updated_at",
            rusqlite::params![
                rec.path,
                file_name_of(&rec.path),
                rec.container,
                rec.encoder,
                rec.is_hw_encoder as i64,
                rec.created_at,
                rec.updated_at,
            ],
        )
        .map_err(db_error)?;
        tx.execute(
            "UPDATE recordings SET
                status = 'ready',
                duration_ms = ?2, width = ?3, height = ?4, fps = ?5,
                size_bytes = ?6, updated_at = ?7,
                audio_json = COALESCE(?8, audio_json),
                chapter_json = COALESCE(?9, chapter_json),
                segment_json = COALESCE(?10, segment_json),
                thumb_path = COALESCE(?11, thumb_path)
             WHERE path = ?1",
            rusqlite::params![
                rec.path,
                rec.duration_ms as i64,
                rec.width as i64,
                rec.height as i64,
                rec.fps as i64,
                rec.size_bytes as i64,
                rec.updated_at,
                rec.audio_json,
                rec.chapter_json,
                rec.segment_json,
                rec.thumb_path,
            ],
        )
        .map_err(db_error)?;
        let id: i64 = tx
            .query_row(
                "SELECT id FROM recordings WHERE path = ?1",
                [&rec.path],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(id)
    }
}

/// §2.1: `file_name` is the display name — the path's last component.
fn file_name_of(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok()
}

#[cfg(unix)]
fn set_owner_only(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn open_tmp() -> (tempfile::TempDir, LibraryStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = LibraryStore::open(tmp.path()).expect("open");
        (tmp, store)
    }

    fn version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn fresh_db_migrates_to_version_3_with_seed_rows() {
        let (tmp, store) = open_tmp();
        let conn = store.lock();
        assert_eq!(version(&conn), 3);
        let seeds: i64 = conn
            .query_row("SELECT COUNT(*) FROM ui_prefs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(seeds, 7); // DATABASE §7.1
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('recordings','ui_prefs')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 2);
        drop(conn);
        drop(store);
        tmp.close().unwrap();
    }

    #[test]
    fn journal_mode_is_wal() {
        let (_, store) = open_tmp();
        let conn = store.lock();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");
    }

    #[test]
    fn reopen_is_idempotent_and_does_not_duplicate_seeds() {
        let tmp = tempfile::tempdir().unwrap();
        {
            let _ = LibraryStore::open(tmp.path()).unwrap();
        }
        {
            let store = LibraryStore::open(tmp.path()).unwrap();
            let conn = store.lock();
            assert_eq!(version(&conn), 3);
            let seeds: i64 = conn
                .query_row("SELECT COUNT(*) FROM ui_prefs", [], |r| r.get(0))
                .unwrap();
            assert_eq!(seeds, 7);
        }
    }

    #[test]
    fn created_db_file_is_owner_only_0600() {
        let tmp = tempfile::tempdir().unwrap();
        let _ = LibraryStore::open(tmp.path()).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(tmp.path().join("library.db"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600); // §6.1
    }

    #[test]
    fn prefs_set_upserts_without_duplicating() {
        let (_, store) = open_tmp();
        store.prefs_set("pip.size", &json!(360)).unwrap();
        store.prefs_set("pip.size", &json!(442)).unwrap();
        {
            let conn = store.lock();
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM ui_prefs WHERE key = 'pip.size'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 1);
            let updated: String = conn
                .query_row(
                    "SELECT value_json FROM ui_prefs WHERE key = 'pip.size'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(updated, "442");
        }
        // The lock guard above must drop first — prefs_get takes the same mutex.
        assert_eq!(store.prefs_get("pip.size").unwrap()["value"], json!(442));
    }

    #[test]
    fn unknown_namespace_is_typed_invalid_value() {
        let (_, store) = open_tmp();
        let err = store.prefs_set("theme.color", &json!("teal")).unwrap_err();
        assert_eq!(err.code(), "settings.invalid_value"); // API §2.6
    }

    #[test]
    fn missing_key_reads_as_null_value() {
        let (_, store) = open_tmp();
        let reply = store.prefs_get("pip.shape").unwrap();
        assert_eq!(reply["key"], "pip.shape");
        assert_eq!(reply["value"], json!("circle")); // seeded
        let reply = store.prefs_get("pip.unknown").unwrap();
        assert_eq!(reply["value"], serde_json::Value::Null);
    }

    #[test]
    fn empty_key_lists_every_pref() {
        let (_, store) = open_tmp();
        let all = store.prefs_get("").unwrap();
        let prefs = all["prefs"].as_array().unwrap();
        assert_eq!(prefs.len(), 7);
        let keys: Vec<&str> = prefs.iter().map(|p| p["key"].as_str().unwrap()).collect();
        assert!(keys.contains(&"last.preset_id"));
    }

    #[test]
    fn failed_migration_leaves_user_version_at_last_good_step() {
        // §8: atomicity lives in the runner, so test it generically.
        let conn = Connection::open_in_memory().unwrap();
        let bad: &[(i64, &str)] = &[
            (1, "CREATE TABLE t (id INTEGER);"),
            (2, "CREATE TABLE t (this, statement, is, wrong);"),
        ];
        let err = super::migrate_with(&conn, bad);
        assert!(err.is_err());
        assert_eq!(version(&conn), 1); // v1 committed, v2 rolled back whole
    }

    /// A finalized take shaped the way the stop path delivers it (the
    /// JSON value columns stay NULL: audio M4, chapters flow 7.2,
    /// thumbnails 5.1).
    fn finalized() -> super::FinalizedRecording {
        super::FinalizedRecording {
            path: "/home/u/Videos/SSP/first-rec.mkv".into(),
            container: "mkv".into(),
            duration_ms: 1_540,
            width: 1920,
            height: 1080,
            fps: 60,
            size_bytes: 402_117,
            encoder: "x264".into(),
            is_hw_encoder: false,
            created_at: "2026-11-02T09:00:00Z".into(), // take started
            updated_at: "2026-11-02T09:00:02Z".into(), // trailer written
            audio_json: None,                          // 2.1: row tests stay video-only
            chapter_json: None,                        // 2.5: chapter row tests added in 2.5
            segment_json: None,                        // 9.3: single-segment take
            thumb_path: None,                          // 5.1: thumbnail not yet extracted
        }
    }

    /// PLAN 1.6 verify: the upsert writes a COMPLETE row — status ready,
    /// real dims, and app-maintained timestamps — readable right back.
    #[cfg(feature = "encode")]
    #[test]
    fn deletion_files_collects_media_segments_and_thumb() {
        let (_tmp, store) = open_tmp();
        let mut rec = finalized();
        rec.segment_json = Some(
            serde_json::json!([
                { "path": "/vids/a-1.mp4", "size_bytes": 10, "duration_ms": 100 },
                { "path": "/vids/a-2.mp4", "size_bytes": 20, "duration_ms": 200 },
            ])
            .to_string(),
        );
        rec.thumb_path = Some("/vids/a.png".into());
        let id = store.record_finalize(&rec).unwrap();
        let files = store.deletion_files(id).expect("files");
        assert_eq!(
            files,
            vec![
                std::path::PathBuf::from("/home/u/Videos/SSP/first-rec.mkv"),
                std::path::PathBuf::from("/vids/a-1.mp4"),
                std::path::PathBuf::from("/vids/a-2.mp4"),
                std::path::PathBuf::from("/vids/a.png"),
            ]
        );
        // Missing id refuses before any file ops; a recording row refuses too.
        assert_eq!(
            store.deletion_files(999).unwrap_err().code(),
            "library.not_found"
        );
        let mut live = finalized();
        live.path = "/vids/live.mp4".into();
        let live_id = store.record_finalize(&live).unwrap();
        store
            .lock()
            .execute(
                "UPDATE recordings SET status = 'recording' WHERE id = ?1",
                rusqlite::params![live_id],
            )
            .expect("mark recording");
        assert_eq!(
            store.deletion_files(live_id).unwrap_err().code(),
            "ipc.bad_state"
        );
    }

    #[test]
    fn record_finalize_writes_a_complete_ready_row() {
        let (_, store) = open_tmp();
        let id = store.record_finalize(&finalized()).unwrap();
        let conn = store.lock();
        let row: (
            String,
            String,
            String,
            i64,
            i64,
            i64,
            i64,
            i64,
            String,
            i64,
            String,
            String,
        ) = conn
            .query_row(
                "SELECT status, kind, container, duration_ms, width, height, fps, size_bytes,
                        encoder, is_hw_encoder, created_at, updated_at
                 FROM recordings WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                    ))
                },
            )
            .unwrap();
        drop(conn);
        assert_eq!(row.0, "ready");
        assert_eq!(row.1, "recording"); // DATABASE §2.1 kind default
        assert_eq!(row.2, "mkv");
        assert_eq!(row.3, 1_540);
        assert_eq!(row.4, 1920);
        assert_eq!(row.5, 1080);
        assert_eq!(row.6, 60);
        assert_eq!(row.7, 402_117);
        assert_eq!(row.8, "x264");
        assert_eq!(row.9, 0);
        assert_eq!(row.10, "2026-11-02T09:00:00Z"); // session start
        assert_eq!(row.11, "2026-11-02T09:00:02Z"); // app-maintained on write
    }

    /// `path` is the upsert key (DATABASE §5 uq_recordings_path): a
    /// re-finalize updates in place — one row, same id, created_at from
    /// the first write survives (§2.1 note: created_at wins on upsert).
    #[test]
    fn record_finalize_upserts_by_path_without_duplicating() {
        let (_, store) = open_tmp();
        let first = store.record_finalize(&finalized()).unwrap();
        let mut again = finalized();
        again.duration_ms = 1_600;
        again.size_bytes = 410_000;
        // A second finalize must not rewrite history: even if the caller
        // delivers a different session start, §2.1 keeps the first write.
        again.created_at = "2026-11-02T10:00:00Z".into();
        again.updated_at = "2026-11-02T09:00:03Z".into();
        let second = store.record_finalize(&again).unwrap();
        assert_eq!(first, second, "same path → same row identity");
        let conn = store.lock();
        let (count, duration, updated): (i64, i64, String) = conn
            .query_row(
                "SELECT COUNT(*), MAX(duration_ms), MAX(updated_at) FROM recordings WHERE path = ?1",
                [finalized().path],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let created: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT created_at FROM recordings WHERE path = ?1")
                .unwrap();
            stmt.query_map([finalized().path], |r| r.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        drop(conn);
        assert_eq!(count, 1);
        assert_eq!(duration, 1_600);
        assert_eq!(updated, "2026-11-02T09:00:03Z");
        assert_eq!(created, vec!["2026-11-02T09:00:00Z"]);
    }

    /// 9.3: an auto-split take is still ONE row; `segment_json` round-trips
    /// in order, and a re-finalize keeps `created_at` while bumping
    /// `updated_at` (DATABASE §2.1 mutation law).
    #[test]
    fn segment_json_round_trips_and_upsert_preserves_created_at() {
        let (_, store) = open_tmp();
        let mut rec = finalized();
        rec.segment_json = Some(
            r#"[{"path":"/v/one.mkv","size_bytes":100,"duration_ms":900},
                {"path":"/v/two.mkv","size_bytes":80,"duration_ms":600}]"#
                .into(),
        );
        let id = store.record_finalize(&rec).unwrap();
        {
            let conn = store.lock();
            let json: String = conn
                .query_row(
                    "SELECT segment_json FROM recordings WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            let segments: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap();
            assert_eq!(segments.len(), 2);
            assert_eq!(segments[0]["path"], "/v/one.mkv");
            assert_eq!(segments[1]["path"], "/v/two.mkv");
        }
        // Re-finalize the same logical take with a later update stamp.
        rec.updated_at = "2026-11-02T09:00:09Z".into();
        rec.created_at = "2026-11-02T11:00:00Z".into(); // must NOT overwrite
        assert_eq!(store.record_finalize(&rec).unwrap(), id);
        let conn = store.lock();
        let (created, updated, count): (String, String, i64) = conn
            .query_row(
                "SELECT created_at, updated_at, COUNT(*) FROM recordings WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(created, "2026-11-02T09:00:00Z");
        assert_eq!(updated, "2026-11-02T09:00:09Z");
        assert_eq!(count, 1);
    }
}
