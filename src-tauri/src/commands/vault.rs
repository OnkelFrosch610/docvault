use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::classifier::{extract_document_date, extract_sender};
use crate::commands::documents::{get_vault_info_core, import_files_core};
use crate::error::{AppError, AppResult};
use crate::models::{BackupResult, ImportReport, SyncVaultReport, VaultInfo};
use crate::state::AppState;
use crate::storage::{
    classify_file_type, sha256_file, FileTypeSupport, VaultStorage, INBOX_DIR_NAME, TRASH_DIR_NAME,
};

#[derive(Debug, Serialize, Deserialize)]
struct LocationPointer {
    base_dir: String,
}

pub fn load_configured_base_dir(app_config_dir: &Path) -> Option<PathBuf> {
    let pointer_file = app_config_dir.join("location.json");
    let raw = fs::read_to_string(pointer_file).ok()?;
    let parsed: LocationPointer = serde_json::from_str(&raw).ok()?;
    let trimmed = parsed.base_dir.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn save_configured_base_dir(app_config_dir: &Path, new_base_dir: &Path) -> AppResult<()> {
    fs::create_dir_all(app_config_dir)?;
    let pointer_file = app_config_dir.join("location.json");
    let json = serde_json::to_string_pretty(&LocationPointer {
        base_dir: new_base_dir.to_string_lossy().to_string(),
    })
    .map_err(|e| AppError::Internal(e.to_string()))?;
    fs::write(pointer_file, json)?;
    Ok(())
}

#[tauri::command]
pub fn change_vault_location(
    state: State<'_, AppState>,
    new_base_dir: String,
    migrate_existing: bool,
) -> AppResult<VaultInfo> {
    change_vault_location_core(&state, Path::new(&new_base_dir), migrate_existing)
}

#[tauri::command]
pub fn create_vault_backup(
    state: State<'_, AppState>,
    destination_dir: String,
) -> AppResult<BackupResult> {
    create_vault_backup_core(&state, Path::new(&destination_dir))
}

#[tauri::command]
pub fn sync_vault_from_disk(state: State<'_, AppState>) -> AppResult<SyncVaultReport> {
    sync_vault_from_disk_core(&state)
}

#[tauri::command]
pub fn set_hot_folder(
    state: State<'_, AppState>,
    path: Option<String>,
) -> AppResult<Option<String>> {
    set_hot_folder_core(&state, path.as_deref())
}

#[tauri::command]
pub fn scan_hot_folder_now(state: State<'_, AppState>) -> AppResult<ImportReport> {
    scan_hot_folder_core(&state)
}

pub fn change_vault_location_core(
    state: &AppState,
    new_base_dir: &Path,
    migrate_existing: bool,
) -> AppResult<VaultInfo> {
    if new_base_dir.as_os_str().is_empty() {
        return Err(AppError::Validation("Zielordner darf nicht leer sein.".to_string()));
    }

    fs::create_dir_all(new_base_dir)?;
    let canonical_target = fs::canonicalize(new_base_dir).unwrap_or_else(|_| new_base_dir.to_path_buf());
    let old_base = state.current_base_dir();
    let old_storage = state.storage_snapshot();
    let old_vault_root = old_storage.vault_root().to_path_buf();

    if canonical_target == old_base {
        return get_vault_info_core(state);
    }

    if canonical_target.starts_with(&old_vault_root) {
        return Err(AppError::Validation(
            "Der neue Speicherort darf nicht innerhalb des aktuellen Tresors liegen.".to_string(),
        ));
    }

    let new_vault_root = canonical_target.join("vault");
    let new_db_path = canonical_target.join("docvault.sqlite3");

    if migrate_existing {
        // Atomic online SQLite backup via VACUUM INTO + copy vault tree
        if new_db_path.exists() {
            return Err(AppError::Conflict(
                "Im gewaehlten Zielordner existiert bereits eine docvault.sqlite3 Datenbank. Waehle einen leeren Ordner oder schalte die Migration aus, um den bestehenden Tresor zu oeffnen."
                    .to_string(),
            ));
        }

        {
            let conn = state.db.lock()?;
            let dest_sql_path = new_db_path.to_string_lossy().replace('\'', "''");
            conn.execute(&format!("VACUUM INTO '{dest_sql_path}'"), [])?;
        }

        copy_dir_recursive(&old_vault_root, &new_vault_root)?;
    }

    let new_storage = VaultStorage::new(new_vault_root.clone())?;
    let canonical_new_vault = new_storage.vault_root().to_path_buf();

    // Switch live DB & rewrite stored disk_path prefixes if migrated
    state.db.reopen(&new_db_path)?;

    if migrate_existing && old_vault_root != canonical_new_vault {
        let mut conn = state.db.lock()?;
        let tx = conn.transaction()?;

        let folder_rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, disk_path FROM folders")?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        for (fid, old_p) in folder_rows {
            if let Ok(rel) = Path::new(&old_p).strip_prefix(&old_vault_root) {
                let updated = canonical_new_vault.join(rel).to_string_lossy().to_string();
                tx.execute(
                    "UPDATE folders SET disk_path = ?1 WHERE id = ?2",
                    params![&updated, fid],
                )?;
            }
        }

        let doc_rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, disk_path FROM documents")?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        for (did, old_p) in doc_rows {
            if let Ok(rel) = Path::new(&old_p).strip_prefix(&old_vault_root) {
                let updated = canonical_new_vault.join(rel).to_string_lossy().to_string();
                tx.execute(
                    "UPDATE documents SET disk_path = ?1 WHERE id = ?2",
                    params![&updated, did],
                )?;
            }
        }

        tx.commit()?;
    }

    state.switch_storage(canonical_target.clone(), new_storage)?;
    save_configured_base_dir(&state.app_config_dir, &canonical_target)?;

    get_vault_info_core(state)
}

pub fn create_vault_backup_core(state: &AppState, destination_dir: &Path) -> AppResult<BackupResult> {
    if !destination_dir.exists() {
        fs::create_dir_all(destination_dir)?;
    }

    let storage = state.storage_snapshot();
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let backup_root = destination_dir.join(format!("DocVault_Backup_{stamp}"));
    fs::create_dir_all(&backup_root)?;

    // 1. Online-safe atomic SQLite snapshot via VACUUM INTO
    let backup_db = backup_root.join("docvault.sqlite3");
    {
        let conn = state.db.lock()?;
        let escaped = backup_db.to_string_lossy().replace('\'', "''");
        conn.execute(&format!("VACUUM INTO '{escaped}'"), [])?;
    }

    // 2. Copy complete physical vault directory tree
    let backup_vault = backup_root.join("vault");
    let files_copied = copy_dir_recursive(storage.vault_root(), &backup_vault)?;

    Ok(BackupResult {
        backup_dir: backup_root.to_string_lossy().to_string(),
        files_copied,
    })
}

/// Scans `vault_root` on disk and reconciles Finder-added folders and files into SQLite + FTS5.
pub fn sync_vault_from_disk_core(state: &AppState) -> AppResult<SyncVaultReport> {
    let storage = state.storage_snapshot();
    let vault_root = storage.vault_root().to_path_buf();

    let mut report = SyncVaultReport {
        folders_added: 0,
        documents_imported: 0,
        duplicates_skipped: 0,
        missing_files: Vec::new(),
    };

    // Map existing folder disk_path -> id
    let mut folder_by_path: HashMap<PathBuf, i64> = {
        let conn = state.db.lock()?;
        let mut stmt = conn.prepare("SELECT id, disk_path FROM folders")?;
        let rows = stmt
            .query_map([], |r| Ok((PathBuf::from(r.get::<_, String>(1)?), r.get::<_, i64>(0)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter().collect()
    };

    // Walk directories breadth-first so parent folders always exist before children
    let mut queue: Vec<(PathBuf, Option<i64>)> = vec![(vault_root.clone(), None)];
    let mut discovered_files: Vec<(PathBuf, Option<i64>)> = Vec::new();

    while let Some((dir, parent_folder_id)) = queue.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let name = match entry.file_name().into_string() {
                Ok(n) => n,
                Err(_) => continue,
            };

            if name.starts_with('.') {
                continue;
            }

            if path.is_dir() {
                if dir == vault_root && name.eq_ignore_ascii_case(TRASH_DIR_NAME) {
                    continue;
                }
                if dir == vault_root && name.eq_ignore_ascii_case(INBOX_DIR_NAME) {
                    // Files directly inside _inbox belong to folder_id = None
                    queue.push((path, None));
                    continue;
                }

                let folder_id = if let Some(&existing_id) = folder_by_path.get(&path) {
                    existing_id
                } else {
                    let conn = state.db.lock()?;
                    let path_str = path.to_string_lossy().to_string();
                    conn.execute(
                        "INSERT OR IGNORE INTO folders (parent_id, name, disk_path, description)
                         VALUES (?1, ?2, ?3, '')",
                        params![parent_folder_id, &name, &path_str],
                    )?;
                    let id: i64 = conn.query_row(
                        "SELECT id FROM folders WHERE disk_path = ?1",
                        params![&path_str],
                        |r| r.get(0),
                    )?;
                    folder_by_path.insert(path.clone(), id);
                    report.folders_added += 1;
                    id
                };

                queue.push((path, Some(folder_id)));
            } else if path.is_file() {
                discovered_files.push((path, parent_folder_id));
            }
        }
    }

    // Index any file on disk inside vault_root that is not yet in `documents`
    for (file_path, folder_id) in discovered_files {
        let file_name = match file_path.file_name().and_then(|s| s.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        let mime_type = match classify_file_type(&file_name) {
            FileTypeSupport::Supported { mime_type, .. } => mime_type,
            _ => continue,
        };

        let path_str = file_path.to_string_lossy().to_string();
        let already_known_by_path: bool = {
            let conn = state.db.lock()?;
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM documents WHERE disk_path = ?1)",
                params![&path_str],
                |r| r.get(0),
            )?
        };
        if already_known_by_path {
            continue;
        }

        let hash = match sha256_file(&file_path) {
            Ok(h) => h,
            Err(_) => continue,
        };

        let duplicate: bool = {
            let conn = state.db.lock()?;
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM documents WHERE sha256 = ?1)",
                params![&hash],
                |r| r.get(0),
            )?
        };
        if duplicate {
            report.duplicates_skipped += 1;
            continue;
        }

        let file_size = fs::metadata(&file_path).map(|m| m.len() as i64).unwrap_or(0);
        let extraction = state.extractor.extract(&file_path).unwrap_or_else(|_| {
            crate::extractor::ExtractionOutcome {
                text: String::new(),
                needs_ocr: false,
            }
        });
        let detected_date = extract_document_date(&file_name, &extraction.text);
        let detected_sender = extract_sender(&extraction.text);
        let status = if folder_id.is_some() { "filed" } else { "inbox" };

        let conn = state.db.lock()?;
        conn.execute(
            "INSERT INTO documents (
                folder_id, file_name, disk_path, mime_type, file_size, sha256,
                extracted_text, doc_date, sender, status, needs_ocr
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                folder_id,
                &file_name,
                &path_str,
                &mime_type,
                file_size,
                &hash,
                &extraction.text,
                &detected_date,
                &detected_sender,
                status,
                if extraction.needs_ocr { 1 } else { 0 }
            ],
        )?;
        report.documents_imported += 1;
    }

    // Check for active DB documents whose physical file disappeared on disk
    let all_docs: Vec<(String, String)> = {
        let conn = state.db.lock()?;
        let mut stmt =
            conn.prepare("SELECT file_name, disk_path FROM documents WHERE deleted_at IS NULL")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    for (name, p) in all_docs {
        if !Path::new(&p).exists() {
            report.missing_files.push(name);
        }
    }

    Ok(report)
}

pub fn set_hot_folder_core(state: &AppState, raw_path: Option<&str>) -> AppResult<Option<String>> {
    let cleaned = raw_path.map(str::trim).filter(|s| !s.is_empty());

    match cleaned {
        Some(dir_str) => {
            let path = Path::new(dir_str);
            if !path.exists() || !path.is_dir() {
                return Err(AppError::Validation(
                    "Der ausgewaehlte Eingangsordner existiert nicht oder ist kein Verzeichnis."
                        .to_string(),
                ));
            }
            let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            let storage = state.storage_snapshot();
            if canonical.starts_with(storage.vault_root()) {
                return Err(AppError::Validation(
                    "Der ueberwachte Eingangsordner darf nicht innerhalb des Tresors liegen."
                        .to_string(),
                ));
            }
            let val = canonical.to_string_lossy().to_string();
            state.db.set_setting_value("hot_folder_path", &val)?;
            Ok(Some(val))
        }
        None => {
            state.db.set_setting_value("hot_folder_path", "")?;
            Ok(None)
        }
    }
}

pub fn scan_hot_folder_core(state: &AppState) -> AppResult<ImportReport> {
    let hot_path_opt = state
        .db
        .get_setting_value("hot_folder_path")?
        .filter(|s| !s.trim().is_empty());

    let Some(hot_path_str) = hot_path_opt else {
        return Ok(ImportReport {
            imported: Vec::new(),
            duplicates: Vec::new(),
            ignored_images: Vec::new(),
            unsupported: Vec::new(),
            errors: Vec::new(),
        });
    };

    let hot_dir = Path::new(&hot_path_str);
    if !hot_dir.exists() || !hot_dir.is_dir() {
        return Ok(ImportReport {
            imported: Vec::new(),
            duplicates: Vec::new(),
            ignored_images: Vec::new(),
            unsupported: Vec::new(),
            errors: Vec::new(),
        });
    }

    let mut candidate_paths = Vec::new();
    for entry in fs::read_dir(hot_dir)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = match entry.file_name().into_string() {
            Ok(n) => n,
            Err(_) => continue,
        };
        if name.starts_with('.') || name.ends_with(".part") || name.ends_with(".crdownload") {
            continue;
        }
        if matches!(classify_file_type(&name), FileTypeSupport::Supported { .. }) {
            // Skip brand-new files modified in the last 1 second to avoid reading half-written scans
            let recently_modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .map(|age| age.as_secs() < 1)
                .unwrap_or(false);
            if !recently_modified {
                candidate_paths.push(path.to_string_lossy().to_string());
            }
        }
    }

    if candidate_paths.is_empty() {
        return Ok(ImportReport {
            imported: Vec::new(),
            duplicates: Vec::new(),
            ignored_images: Vec::new(),
            unsupported: Vec::new(),
            errors: Vec::new(),
        });
    }

    import_files_core(state, &candidate_paths, None)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> AppResult<usize> {
    fs::create_dir_all(dst)?;
    let mut copied = 0usize;
    for entry in fs::read_dir(src)?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copied += copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to)?;
            copied += 1;
        }
    }
    Ok(copied)
}
