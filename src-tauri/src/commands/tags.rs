use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::commands::fetch_document_detail;
use crate::error::{AppError, AppResult};
use crate::models::{DocumentDetail, Tag};
use crate::state::AppState;

const TAG_PALETTE: &[&str] = &[
    "#3b5bdb", "#0ca678", "#e67700", "#ae3ec9", "#d6336c", "#1c7ed6", "#2f9e44", "#f08c00",
];

#[tauri::command]
pub fn list_tags(state: State<'_, AppState>) -> AppResult<Vec<Tag>> {
    list_tags_core(&state)
}

#[tauri::command]
pub fn create_tag(
    state: State<'_, AppState>,
    name: String,
    color: Option<String>,
) -> AppResult<Tag> {
    create_tag_core(&state, &name, color.as_deref())
}

#[tauri::command]
pub fn delete_tag(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let conn = state.db.lock()?;
    conn.execute("DELETE FROM tags WHERE id = ?1", params![id])?;
    Ok(())
}

#[tauri::command]
pub fn set_document_tags(
    state: State<'_, AppState>,
    document_id: i64,
    tag_ids: Vec<i64>,
) -> AppResult<DocumentDetail> {
    set_document_tags_core(&state, document_id, &tag_ids)
}

#[tauri::command]
pub fn add_tag_to_documents(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
    tag_id: i64,
) -> AppResult<usize> {
    let mut conn = state.db.lock()?;
    let tx = conn.transaction()?;
    let mut added = 0usize;
    for doc_id in document_ids {
        let rows = tx.execute(
            "INSERT OR IGNORE INTO document_tags (document_id, tag_id) VALUES (?1, ?2)",
            params![doc_id, tag_id],
        )?;
        added += rows;
    }
    tx.commit()?;
    Ok(added)
}

#[tauri::command]
pub fn export_documents_zip(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
    destination_zip_path: String,
) -> AppResult<usize> {
    export_documents_zip_core(&state, &document_ids, &destination_zip_path)
}

pub fn list_tags_core(state: &AppState) -> AppResult<Vec<Tag>> {
    let conn = state.db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.color,
                (SELECT COUNT(*) FROM document_tags dt
                 INNER JOIN documents d ON d.id = dt.document_id
                 WHERE dt.tag_id = t.id AND d.deleted_at IS NULL) AS doc_count
         FROM tags t
         ORDER BY lower(t.name) ASC",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                document_count: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn create_tag_core(state: &AppState, raw_name: &str, color: Option<&str>) -> AppResult<Tag> {
    let name = raw_name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("Tag-Name darf nicht leer sein.".to_string()));
    }
    if name.len() > 48 {
        return Err(AppError::Validation(
            "Tag-Name darf maximal 48 Zeichen lang sein.".to_string(),
        ));
    }

    let conn = state.db.lock()?;
    ensure_tag_by_name(&conn, name, color)
}

pub fn ensure_tag_by_name(conn: &Connection, raw_name: &str, color: Option<&str>) -> AppResult<Tag> {
    let name = raw_name.trim();
    if let Some(existing) = conn
        .query_row(
            "SELECT t.id, t.name, t.color,
                    (SELECT COUNT(*) FROM document_tags dt WHERE dt.tag_id = t.id)
             FROM tags t
             WHERE lower(t.name) = lower(?1)",
            params![name],
            |row| {
                Ok(Tag {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    color: row.get(2)?,
                    document_count: row.get(3)?,
                })
            },
        )
        .optional()?
    {
        return Ok(existing);
    }

    let chosen_color = match color.map(str::trim).filter(|c| c.starts_with('#') && c.len() == 7) {
        Some(c) => c.to_string(),
        None => {
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0))?;
            TAG_PALETTE[(count as usize) % TAG_PALETTE.len()].to_string()
        }
    };

    conn.execute(
        "INSERT INTO tags (name, color) VALUES (?1, ?2)",
        params![name, &chosen_color],
    )?;
    let id = conn.last_insert_rowid();
    Ok(Tag {
        id,
        name: name.to_string(),
        color: chosen_color,
        document_count: 0,
    })
}

pub fn set_document_tags_core(
    state: &AppState,
    document_id: i64,
    tag_ids: &[i64],
) -> AppResult<DocumentDetail> {
    let storage = state.storage_snapshot();
    let mut conn = state.db.lock()?;
    let tx = conn.transaction()?;

    tx.execute(
        "DELETE FROM document_tags WHERE document_id = ?1",
        params![document_id],
    )?;

    let mut seen = HashSet::new();
    for &tid in tag_ids {
        if !seen.insert(tid) {
            continue;
        }
        tx.execute(
            "INSERT OR IGNORE INTO document_tags (document_id, tag_id) VALUES (?1, ?2)",
            params![document_id, tid],
        )?;
    }

    tx.commit()?;
    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

pub fn fetch_tags_for_document(conn: &Connection, document_id: i64) -> AppResult<Vec<Tag>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.color, 0
         FROM tags t
         INNER JOIN document_tags dt ON dt.tag_id = t.id
         WHERE dt.document_id = ?1
         ORDER BY lower(t.name) ASC",
    )?;
    let rows = stmt
        .query_map(params![document_id], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                document_count: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn export_documents_zip_core(
    state: &AppState,
    document_ids: &[i64],
    destination_zip_path: &str,
) -> AppResult<usize> {
    if document_ids.is_empty() {
        return Err(AppError::Validation(
            "Keine Dokumente fuer den ZIP-Export vorhanden.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let unlocked = state.is_secret_unlocked();
    let entries: Vec<(String, PathBuf, bool)> = {
        let conn = state.db.lock()?;
        let mut seen = HashSet::new();
        let mut list = Vec::new();

        for &doc_id in document_ids {
            if !seen.insert(doc_id) {
                continue;
            }
            if let Some((file_name, disk_path, folder_disk_path, is_encrypted)) = conn
                .query_row(
                    "SELECT d.file_name, d.disk_path, f.disk_path, d.is_encrypted
                     FROM documents d
                     LEFT JOIN folders f ON f.id = d.folder_id
                     WHERE d.id = ?1",
                    params![doc_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i64>(3)? != 0,
                        ))
                    },
                )
                .optional()?
            {
                if is_encrypted && !unlocked {
                    continue;
                }
                let path = PathBuf::from(disk_path);
                if storage.ensure_within_vault(&path).is_ok() && path.exists() {
                    let entry_name = match folder_disk_path {
                        Some(f_path) => {
                            let rel_folder = storage.relative_display_path(std::path::Path::new(&f_path));
                            format!("{rel_folder}/{file_name}")
                        }
                        None => format!("Posteingang/{file_name}"),
                    };
                    list.push((entry_name, path, is_encrypted));
                }
            }
        }
        list
    };

    if entries.is_empty() {
        return Err(AppError::NotFound(
            "Keine exportierbaren Dateien gefunden.".to_string(),
        ));
    }

    let dest = PathBuf::from(destination_zip_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let file = File::create(&dest)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut used_names = HashSet::new();
    let mut count = 0usize;

    for (raw_entry, disk_path, is_encrypted) in entries {
        let mut unique_name = raw_entry.clone();
        let mut idx = 1usize;
        while !used_names.insert(unique_name.clone()) {
            unique_name = format!("{idx}_{raw_entry}");
            idx += 1;
        }
        let bytes = crate::commands::security::read_document_bytes_decrypted(
            state,
            &disk_path,
            is_encrypted,
        )?;
        zip.start_file(unique_name, options)
            .map_err(|e| AppError::Internal(format!("ZIP-Fehler: {e}")))?;
        zip.write_all(&bytes)?;
        count += 1;
    }

    zip.finish()
        .map_err(|e| AppError::Internal(format!("ZIP konnte nicht abgeschlossen werden: {e}")))?;

    Ok(count)
}
