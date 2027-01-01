use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;

use crate::commands::documents::move_document_internal;
use crate::error::{AppError, AppResult};
use crate::models::Folder;
use crate::state::AppState;
use crate::storage::VaultStorage;

#[tauri::command]
pub fn list_folders(state: State<'_, AppState>) -> AppResult<Vec<Folder>> {
    list_folders_core(&state)
}

#[tauri::command]
pub fn create_folder(
    state: State<'_, AppState>,
    parent_id: Option<i64>,
    name: String,
    description: Option<String>,
) -> AppResult<Folder> {
    create_folder_core(&state, parent_id, &name, description.as_deref().unwrap_or(""))
}

#[tauri::command]
pub fn update_folder(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    description: String,
) -> AppResult<Folder> {
    update_folder_core(&state, id, &name, &description)
}

#[tauri::command]
pub fn move_folder(
    state: State<'_, AppState>,
    id: i64,
    new_parent_id: Option<i64>,
) -> AppResult<Folder> {
    move_folder_core(&state, id, new_parent_id)
}

#[tauri::command]
pub fn delete_folder(
    state: State<'_, AppState>,
    id: i64,
    move_docs_to_inbox: bool,
) -> AppResult<usize> {
    delete_folder_core(&state, id, move_docs_to_inbox)
}

pub fn list_folders_core(state: &AppState) -> AppResult<Vec<Folder>> {
    let conn = state.db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT f.id, f.parent_id, f.name, f.disk_path, f.description, f.is_secret,
                (SELECT COUNT(*) FROM documents d WHERE d.folder_id = f.id AND d.deleted_at IS NULL) AS doc_count,
                f.created_at, f.updated_at
         FROM folders f
         ORDER BY lower(f.disk_path) ASC",
    )?;

    let rows = stmt
        .query_map([], |row| {
            Ok(Folder {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                name: row.get(2)?,
                disk_path: row.get(3)?,
                description: row.get(4)?,
                is_secret: row.get::<_, i64>(5)? != 0,
                document_count: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

pub fn get_folder_by_id(conn: &Connection, id: i64) -> AppResult<Folder> {
    conn.query_row(
        "SELECT f.id, f.parent_id, f.name, f.disk_path, f.description, f.is_secret,
                (SELECT COUNT(*) FROM documents d WHERE d.folder_id = f.id AND d.deleted_at IS NULL) AS doc_count,
                f.created_at, f.updated_at
         FROM folders f
         WHERE f.id = ?1",
        params![id],
        |row| {
            Ok(Folder {
                id: row.get(0)?,
                parent_id: row.get(1)?,
                name: row.get(2)?,
                disk_path: row.get(3)?,
                description: row.get(4)?,
                is_secret: row.get::<_, i64>(5)? != 0,
                document_count: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("Ordner #{id} nicht gefunden.")))
}

pub fn create_folder_core(
    state: &AppState,
    parent_id: Option<i64>,
    raw_name: &str,
    description: &str,
) -> AppResult<Folder> {
    let safe_name = VaultStorage::validate_folder_name(raw_name)?;
    let trimmed_desc = description.trim();
    let storage = state.storage_snapshot();

    let target_path: PathBuf = {
        let conn = state.db.lock()?;
        let parent_dir = match parent_id {
            Some(pid) => {
                let parent = get_folder_by_id(&conn, pid)?;
                PathBuf::from(parent.disk_path)
            }
            None => storage.vault_root().to_path_buf(),
        };

        let sibling_exists: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM folders
                WHERE COALESCE(parent_id, -1) = COALESCE(?1, -1) AND lower(name) = lower(?2)
             )",
            params![parent_id, &safe_name],
            |row| row.get(0),
        )?;

        if sibling_exists {
            return Err(AppError::Conflict(format!(
                "Ein Ordner namens '{safe_name}' existiert auf dieser Ebene bereits."
            )));
        }

        storage.ensure_within_vault(&parent_dir.join(&safe_name))?
    };

    // Disk first, then DB with rollback on failure
    let existed_before = target_path.exists();
    storage.create_dir_on_disk(&target_path)?;

    let insert_result: AppResult<Folder> = (|| {
        let conn = state.db.lock()?;
        let disk_path_str = target_path.to_string_lossy().to_string();
        conn.execute(
            "INSERT INTO folders (parent_id, name, disk_path, description) VALUES (?1, ?2, ?3, ?4)",
            params![parent_id, &safe_name, &disk_path_str, trimmed_desc],
        )?;
        let new_id = conn.last_insert_rowid();
        get_folder_by_id(&conn, new_id)
    })();

    if insert_result.is_err() && !existed_before {
        let _ = std::fs::remove_dir(&target_path);
    }

    insert_result
}

pub fn update_folder_core(
    state: &AppState,
    id: i64,
    raw_name: &str,
    description: &str,
) -> AppResult<Folder> {
    let safe_name = VaultStorage::validate_folder_name(raw_name)?;
    let trimmed_desc = description.trim().to_string();
    let storage = state.storage_snapshot();

    let (old_folder, new_path) = {
        let conn = state.db.lock()?;
        let folder = get_folder_by_id(&conn, id)?;

        let sibling_conflict: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM folders
                WHERE id != ?1
                  AND COALESCE(parent_id, -1) = COALESCE(?2, -1)
                  AND lower(name) = lower(?3)
             )",
            params![id, folder.parent_id, &safe_name],
            |row| row.get(0),
        )?;

        if sibling_conflict {
            return Err(AppError::Conflict(format!(
                "Ein Ordner namens '{safe_name}' existiert auf dieser Ebene bereits."
            )));
        }

        let parent_dir = match folder.parent_id {
            Some(pid) => PathBuf::from(get_folder_by_id(&conn, pid)?.disk_path),
            None => storage.vault_root().to_path_buf(),
        };
        let target = storage.ensure_within_vault(&parent_dir.join(&safe_name))?;
        (folder, target)
    };

    let old_path = PathBuf::from(&old_folder.disk_path);
    let moved_on_disk = old_path != new_path;

    if moved_on_disk {
        storage.move_dir_on_disk(&old_path, &new_path)?;
    }

    let db_result: AppResult<Folder> = (|| {
        let mut conn = state.db.lock()?;
        let tx = conn.transaction()?;
        let new_path_str = new_path.to_string_lossy().to_string();

        tx.execute(
            "UPDATE folders
             SET name = ?1, description = ?2, disk_path = ?3,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?4",
            params![&safe_name, &trimmed_desc, &new_path_str, id],
        )?;

        if moved_on_disk {
            rewrite_subtree_paths(&tx, id, &old_path, &new_path)?;
        }

        tx.commit()?;
        get_folder_by_id(&conn, id)
    })();

    if db_result.is_err() && moved_on_disk {
        let _ = storage.move_dir_on_disk(&new_path, &old_path);
    }

    db_result
}

pub fn move_folder_core(
    state: &AppState,
    id: i64,
    new_parent_id: Option<i64>,
) -> AppResult<Folder> {
    if new_parent_id == Some(id) {
        return Err(AppError::Validation(
            "Ein Ordner kann nicht in sich selbst verschoben werden.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let (old_folder, new_path) = {
        let conn = state.db.lock()?;
        let folder = get_folder_by_id(&conn, id)?;

        if folder.parent_id == new_parent_id {
            return Ok(folder);
        }

        // Cycle check: ensure new_parent_id is not a descendant of `id`
        if let Some(target_pid) = new_parent_id {
            let is_descendant: bool = conn.query_row(
                "WITH RECURSIVE ancestors(fid, pid) AS (
                    SELECT id, parent_id FROM folders WHERE id = ?1
                    UNION ALL
                    SELECT f.id, f.parent_id FROM folders f
                    INNER JOIN ancestors a ON f.id = a.pid
                 )
                 SELECT EXISTS(SELECT 1 FROM ancestors WHERE fid = ?2)",
                params![target_pid, id],
                |row| row.get(0),
            )?;
            if is_descendant {
                return Err(AppError::Validation(
                    "Ein Ordner kann nicht in einen eigenen Unterordner verschoben werden."
                        .to_string(),
                ));
            }
        }

        let sibling_conflict: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM folders
                WHERE id != ?1
                  AND COALESCE(parent_id, -1) = COALESCE(?2, -1)
                  AND lower(name) = lower(?3)
             )",
            params![id, new_parent_id, &folder.name],
            |row| row.get(0),
        )?;

        if sibling_conflict {
            return Err(AppError::Conflict(format!(
                "Im Zielordner existiert bereits ein Ordner namens '{}'.",
                folder.name
            )));
        }

        let new_parent_dir = match new_parent_id {
            Some(pid) => PathBuf::from(get_folder_by_id(&conn, pid)?.disk_path),
            None => storage.vault_root().to_path_buf(),
        };
        let target = storage.ensure_within_vault(&new_parent_dir.join(&folder.name))?;
        (folder, target)
    };

    let old_path = PathBuf::from(&old_folder.disk_path);
    storage.move_dir_on_disk(&old_path, &new_path)?;

    let db_result: AppResult<Folder> = (|| {
        let mut conn = state.db.lock()?;
        let tx = conn.transaction()?;
        let new_path_str = new_path.to_string_lossy().to_string();

        tx.execute(
            "UPDATE folders
             SET parent_id = ?1, disk_path = ?2,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?3",
            params![new_parent_id, &new_path_str, id],
        )?;

        rewrite_subtree_paths(&tx, id, &old_path, &new_path)?;

        tx.commit()?;
        get_folder_by_id(&conn, id)
    })();

    if db_result.is_err() {
        let _ = storage.move_dir_on_disk(&new_path, &old_path);
    }

    db_result
}

pub fn delete_folder_core(
    state: &AppState,
    id: i64,
    move_docs_to_inbox: bool,
) -> AppResult<usize> {
    let (folder, subtree_ids_bottom_up, affected_doc_ids) = {
        let conn = state.db.lock()?;
        let folder = get_folder_by_id(&conn, id)?;

        let mut stmt = conn.prepare(
            "WITH RECURSIVE sub(fid, depth) AS (
                SELECT id, 0 FROM folders WHERE id = ?1
                UNION ALL
                SELECT f.id, s.depth + 1 FROM folders f
                INNER JOIN sub s ON f.parent_id = s.fid
             )
             SELECT fid FROM sub ORDER BY depth DESC",
        )?;
        let subtree_ids: Vec<i64> = stmt
            .query_map(params![id], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;

        let mut doc_ids = Vec::new();
        for fid in &subtree_ids {
            let mut dstmt = conn.prepare(
                "SELECT id FROM documents WHERE folder_id = ?1 AND deleted_at IS NULL",
            )?;
            let found = dstmt
                .query_map(params![fid], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            doc_ids.extend(found);
        }

        (folder, subtree_ids, doc_ids)
    };

    if !affected_doc_ids.is_empty() && !move_docs_to_inbox {
        return Err(AppError::Conflict(format!(
            "Der Ordner '{}' enthaelt noch {} Dokument(e). Verschiebe sie zuerst in den Posteingang.",
            folder.name,
            affected_doc_ids.len()
        )));
    }

    // Safely move each contained document back to Inbox (disk-first + rollback per doc)
    for doc_id in &affected_doc_ids {
        move_document_internal(state, *doc_id, None, Some("inbox"), None)?;
    }

    // Delete folders bottom-up in SQLite
    {
        let mut conn = state.db.lock()?;
        let tx = conn.transaction()?;
        for fid in &subtree_ids_bottom_up {
            tx.execute("DELETE FROM folders WHERE id = ?1", params![fid])?;
        }
        tx.commit()?;
    }

    // Remove directory tree on disk
    let storage = state.storage_snapshot();
    let folder_path = PathBuf::from(&folder.disk_path);
    storage.remove_dir_tree_on_disk(&folder_path)?;

    Ok(affected_doc_ids.len())
}

fn rewrite_subtree_paths(
    tx: &rusqlite::Transaction<'_>,
    root_folder_id: i64,
    old_root: &Path,
    new_root: &Path,
) -> AppResult<()> {
    // Update all descendant folder disk_paths
    let descendants: Vec<(i64, String)> = {
        let mut stmt = tx.prepare(
            "WITH RECURSIVE sub(fid, disk_path) AS (
                SELECT id, disk_path FROM folders WHERE parent_id = ?1
                UNION ALL
                SELECT f.id, f.disk_path FROM folders f
                INNER JOIN sub s ON f.parent_id = s.fid
             )
             SELECT fid, disk_path FROM sub",
        )?;
        let rows = stmt
            .query_map(params![root_folder_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    for (fid, old_str) in &descendants {
        let rel = Path::new(old_str).strip_prefix(old_root).map_err(|_| {
            AppError::Internal(format!(
                "Unterordner-Pfad '{old_str}' passt nicht zum Elternpfad '{}'.",
                old_root.display()
            ))
        })?;
        let updated = new_root.join(rel).to_string_lossy().to_string();
        tx.execute(
            "UPDATE folders
             SET disk_path = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            params![&updated, fid],
        )?;
    }

    // Update all document disk_paths within root + descendants
    let docs: Vec<(i64, String)> = {
        let mut stmt = tx.prepare(
            "WITH RECURSIVE sub(fid) AS (
                SELECT id FROM folders WHERE id = ?1
                UNION ALL
                SELECT f.id FROM folders f
                INNER JOIN sub s ON f.parent_id = s.fid
             )
             SELECT d.id, d.disk_path
             FROM documents d
             INNER JOIN sub s ON d.folder_id = s.fid
             WHERE d.deleted_at IS NULL",
        )?;
        let rows = stmt
            .query_map(params![root_folder_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    for (doc_id, old_doc_str) in &docs {
        let rel = Path::new(old_doc_str).strip_prefix(old_root).map_err(|_| {
            AppError::Internal(format!(
                "Dokumentpfad '{old_doc_str}' passt nicht zum Ordnerpfad '{}'.",
                old_root.display()
            ))
        })?;
        let updated = new_root.join(rel).to_string_lossy().to_string();
        tx.execute(
            "UPDATE documents
             SET disk_path = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            params![&updated, doc_id],
        )?;
    }

    Ok(())
}
