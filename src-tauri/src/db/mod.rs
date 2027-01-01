use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::{params, Connection};

use crate::error::{AppError, AppResult};
use crate::models::AiSettings;

const MIGRATION_001_INITIAL: &str = include_str!("../../migrations/001_initial.sql");
const MIGRATION_002_SUGGESTED_FILENAME: &str =
    include_str!("../../migrations/002_suggested_filename.sql");
const MIGRATION_003_TAGS_DEADLINES_WATCHER: &str =
    include_str!("../../migrations/003_tags_deadlines_watcher.sql");
const MIGRATION_004_PHASE1_POWER_FEATURES: &str =
    include_str!("../../migrations/004_phase1_power_features.sql");
const MIGRATION_005_PHASE2_GAMECHANGERS: &str =
    include_str!("../../migrations/005_phase2_gamechangers.sql");
const MIGRATION_006_PHASE3_NATIVE_SECURITY: &str =
    include_str!("../../migrations/006_phase3_native_security.sql");

pub struct Database {
    conn: Mutex<Connection>,
    path: Mutex<PathBuf>,
}

impl Database {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(db_path)?;
        configure_connection(&conn)?;
        run_migrations(&conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
            path: Mutex::new(db_path.to_path_buf()),
        })
    }

    pub fn path(&self) -> PathBuf {
        self.path
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default()
    }

    /// Reopens the SQLite connection against a new database file (used when relocating vault).
    pub fn reopen(&self, new_db_path: &Path) -> AppResult<()> {
        if let Some(parent) = new_db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let new_conn = Connection::open(new_db_path)?;
        configure_connection(&new_conn)?;
        run_migrations(&new_conn)?;

        let mut conn_guard = self.lock()?;
        *conn_guard = new_conn;
        if let Ok(mut path_guard) = self.path.lock() {
            *path_guard = new_db_path.to_path_buf();
        }
        Ok(())
    }

    pub fn get_setting_value(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.lock()?;
        get_setting(&conn, key)
    }

    pub fn set_setting_value(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.lock()?;
        set_setting(&conn, key, value)
    }

    pub fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::Internal("Datenbank-Lock vergiftet".to_string()))
    }

    pub fn load_ai_settings(&self) -> AppResult<AiSettings> {
        let conn = self.lock()?;
        let ollama_url = get_setting(&conn, "ollama_url")?
            .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());
        let ollama_model =
            get_setting(&conn, "ollama_model")?.unwrap_or_else(|| "gemma3:4b".to_string());
        let confidence_threshold = get_setting(&conn, "confidence_threshold")?
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.65)
            .clamp(0.0, 1.0);

        Ok(AiSettings {
            ollama_url,
            ollama_model,
            confidence_threshold,
        })
    }

    pub fn save_ai_settings(&self, settings: &AiSettings) -> AppResult<()> {
        let conn = self.lock()?;
        set_setting(&conn, "ollama_url", &settings.ollama_url)?;
        set_setting(&conn, "ollama_model", &settings.ollama_model)?;
        set_setting(
            &conn,
            "confidence_threshold",
            &format!("{:.2}", settings.confidence_threshold.clamp(0.0, 1.0)),
        )?;
        Ok(())
    }
}

fn configure_connection(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        PRAGMA temp_store = MEMORY;
        ",
    )?;
    Ok(())
}

fn run_migrations(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
        );
        ",
    )?;

    let migrations: &[(i64, &str, &str)] = &[
        (1, "001_initial", MIGRATION_001_INITIAL),
        (2, "002_suggested_filename", MIGRATION_002_SUGGESTED_FILENAME),
        (
            3,
            "003_tags_deadlines_watcher",
            MIGRATION_003_TAGS_DEADLINES_WATCHER,
        ),
        (
            4,
            "004_phase1_power_features",
            MIGRATION_004_PHASE1_POWER_FEATURES,
        ),
        (
            5,
            "005_phase2_gamechangers",
            MIGRATION_005_PHASE2_GAMECHANGERS,
        ),
        (
            6,
            "006_phase3_native_security",
            MIGRATION_006_PHASE3_NATIVE_SECURITY,
        ),
    ];

    for (version, name, sql) in migrations {
        let already_applied: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
            params![version],
            |row| row.get(0),
        )?;

        if !already_applied {
            conn.execute_batch(sql)?;
            conn.execute(
                "INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)",
                params![version, name],
            )?;
        }
    }

    Ok(())
}

fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    match conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![key],
        |row| row.get(0),
    ) {
        Ok(value) => Ok(Some(value)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
