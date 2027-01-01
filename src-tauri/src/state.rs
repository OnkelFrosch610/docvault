use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::extractor::ExtractionPipeline;
use crate::storage::VaultStorage;

pub struct AppState {
    pub app_config_dir: PathBuf,
    pub base_dir: RwLock<PathBuf>,
    pub db: Database,
    pub storage: RwLock<VaultStorage>,
    pub extractor: ExtractionPipeline,
    pub http_client: reqwest::Client,
    pub app_locked: AtomicBool,
    pub secret_unlocked: AtomicBool,
}

impl AppState {
    pub fn initialize(base_dir: PathBuf) -> AppResult<Self> {
        Self::initialize_with_config_dir(base_dir.clone(), base_dir)
    }

    pub fn initialize_with_config_dir(app_config_dir: PathBuf, base_dir: PathBuf) -> AppResult<Self> {
        std::fs::create_dir_all(&app_config_dir)?;
        std::fs::create_dir_all(&base_dir)?;

        let vault_root = base_dir.join("vault");
        let db_path = base_dir.join("docvault.sqlite3");

        let storage = VaultStorage::new(vault_root)?;
        let db = Database::open(&db_path)?;
        let extractor = ExtractionPipeline::with_default_extractors();

        // Strictly local HTTP client: no external proxy, short connect timeout
        let http_client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let vault_lock_enabled = db
            .get_setting_value("vault_lock_enabled")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(false);

        Ok(Self {
            app_config_dir,
            base_dir: RwLock::new(base_dir),
            db,
            storage: RwLock::new(storage),
            extractor,
            http_client,
            app_locked: AtomicBool::new(vault_lock_enabled),
            secret_unlocked: AtomicBool::new(false),
        })
    }

    pub fn is_app_locked(&self) -> bool {
        self.app_locked.load(Ordering::SeqCst)
    }

    pub fn set_app_locked(&self, locked: bool) {
        self.app_locked.store(locked, Ordering::SeqCst);
    }

    pub fn is_secret_unlocked(&self) -> bool {
        self.secret_unlocked.load(Ordering::SeqCst)
    }

    pub fn set_secret_unlocked(&self, unlocked: bool) {
        self.secret_unlocked.store(unlocked, Ordering::SeqCst);
    }

    pub fn storage_snapshot(&self) -> VaultStorage {
        self.storage
            .read()
            .map(|s| s.clone())
            .expect("storage lock")
    }

    pub fn current_base_dir(&self) -> PathBuf {
        self.base_dir
            .read()
            .map(|p| p.clone())
            .expect("base_dir lock")
    }

    pub fn switch_storage(&self, new_base_dir: PathBuf, new_storage: VaultStorage) -> AppResult<()> {
        if let Ok(mut b) = self.base_dir.write() {
            *b = new_base_dir;
        }
        if let Ok(mut s) = self.storage.write() {
            *s = new_storage;
        }
        Ok(())
    }
}
