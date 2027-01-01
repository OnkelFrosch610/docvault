use std::path::Path;

use rusqlite::{params, types::Value, Connection, OptionalExtension};
use tauri::State;

use crate::commands::search::build_safe_fts5_query;
use crate::commands::{fetch_document_detail, fetch_document_summary};
use crate::error::{AppError, AppResult};
use crate::models::{
    DocumentDetail, DocumentNote, DocumentSummary, LinkedDocument, SmartFolder, SmartFolderFilter,
};
use crate::state::AppState;
use crate::storage::VaultStorage;

// =========================================================================
// Document Notes
// =========================================================================

#[tauri::command]
pub fn add_document_note(
    state: State<'_, AppState>,
    document_id: i64,
    content: String,
) -> AppResult<DocumentNote> {
    add_document_note_core(&state, document_id, &content)
}

#[tauri::command]
pub fn delete_document_note(state: State<'_, AppState>, note_id: i64) -> AppResult<()> {
    let conn = state.db.lock()?;
    conn.execute("DELETE FROM document_notes WHERE id = ?1", params![note_id])?;
    Ok(())
}

pub fn add_document_note_core(
    state: &AppState,
    document_id: i64,
    raw_content: &str,
) -> AppResult<DocumentNote> {
    let content = raw_content.trim();
    if content.is_empty() {
        return Err(AppError::Validation("Notiz darf nicht leer sein.".to_string()));
    }

    let conn = state.db.lock()?;
    conn.execute(
        "INSERT INTO document_notes (document_id, content) VALUES (?1, ?2)",
        params![document_id, content],
    )?;
    let id = conn.last_insert_rowid();

    let note = conn.query_row(
        "SELECT id, document_id, content, created_at, updated_at
         FROM document_notes WHERE id = ?1",
        params![id],
        |r| {
            Ok(DocumentNote {
                id: r.get(0)?,
                document_id: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
                updated_at: r.get(4)?,
            })
        },
    )?;

    Ok(note)
}

pub fn fetch_notes_for_document(conn: &Connection, document_id: i64) -> AppResult<Vec<DocumentNote>> {
    let mut stmt = conn.prepare(
        "SELECT id, document_id, content, created_at, updated_at
         FROM document_notes
         WHERE document_id = ?1
         ORDER BY id DESC",
    )?;
    let rows = stmt
        .query_map(params![document_id], |r| {
            Ok(DocumentNote {
                id: r.get(0)?,
                document_id: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// =========================================================================
// Document Cross-References (Links)
// =========================================================================

#[tauri::command]
pub fn link_documents(
    state: State<'_, AppState>,
    source_document_id: i64,
    target_document_id: i64,
    relation_label: Option<String>,
) -> AppResult<Vec<LinkedDocument>> {
    link_documents_core(
        &state,
        source_document_id,
        target_document_id,
        relation_label.as_deref().unwrap_or("Verknüpft"),
    )
}

#[tauri::command]
pub fn unlink_documents(state: State<'_, AppState>, link_id: i64) -> AppResult<()> {
    let conn = state.db.lock()?;
    conn.execute("DELETE FROM document_links WHERE id = ?1", params![link_id])?;
    Ok(())
}

pub fn link_documents_core(
    state: &AppState,
    source_id: i64,
    target_id: i64,
    raw_label: &str,
) -> AppResult<Vec<LinkedDocument>> {
    if source_id == target_id {
        return Err(AppError::Validation(
            "Ein Dokument kann nicht mit sich selbst verknuepft werden.".to_string(),
        ));
    }

    let label = {
        let t = raw_label.trim();
        if t.is_empty() { "Verknüpft" } else { t }
    };

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    // Ensure no duplicate reverse link exists
    let exists: bool = conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM document_links
            WHERE (source_document_id = ?1 AND target_document_id = ?2)
               OR (source_document_id = ?2 AND target_document_id = ?1)
         )",
        params![source_id, target_id],
        |r| r.get(0),
    )?;

    if exists {
        conn.execute(
            "UPDATE document_links
             SET relation_label = ?1
             WHERE (source_document_id = ?2 AND target_document_id = ?3)
                OR (source_document_id = ?3 AND target_document_id = ?2)",
            params![label, source_id, target_id],
        )?;
    } else {
        conn.execute(
            "INSERT INTO document_links (source_document_id, target_document_id, relation_label)
             VALUES (?1, ?2, ?3)",
            params![source_id, target_id, label],
        )?;
    }

    fetch_links_for_document(&conn, &storage, source_id)
}

pub fn fetch_links_for_document(
    conn: &Connection,
    storage: &VaultStorage,
    document_id: i64,
) -> AppResult<Vec<LinkedDocument>> {
    let mut stmt = conn.prepare(
        "SELECT l.id, d.id, d.file_name, f.disk_path, d.doc_date, d.sender, d.asn,
                l.relation_label, l.created_at
         FROM document_links l
         INNER JOIN documents d
           ON d.id = CASE
                WHEN l.source_document_id = ?1 THEN l.target_document_id
                ELSE l.source_document_id
              END
         LEFT JOIN folders f ON f.id = d.folder_id
         WHERE (l.source_document_id = ?1 OR l.target_document_id = ?1)
           AND d.deleted_at IS NULL
         ORDER BY l.id DESC",
    )?;

    let rows = stmt
        .query_map(params![document_id], |r| {
            let fdisk: Option<String> = r.get(3)?;
            let folder_path = fdisk
                .as_deref()
                .map(|p| storage.relative_display_path(Path::new(p)));
            Ok(LinkedDocument {
                link_id: r.get(0)?,
                document_id: r.get(1)?,
                file_name: r.get(2)?,
                folder_path,
                doc_date: r.get(4)?,
                sender: r.get(5)?,
                asn: r.get(6)?,
                relation_label: r.get(7)?,
                created_at: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

// =========================================================================
// Archive Serial Numbers (ASN)
// =========================================================================

#[tauri::command]
pub fn assign_next_asn(state: State<'_, AppState>, document_id: i64) -> AppResult<DocumentDetail> {
    assign_next_asn_core(&state, document_id)
}

#[tauri::command]
pub fn set_document_asn(
    state: State<'_, AppState>,
    document_id: i64,
    asn: Option<i64>,
) -> AppResult<DocumentDetail> {
    set_document_asn_core(&state, document_id, asn)
}

pub fn assign_next_asn_core(state: &AppState, document_id: i64) -> AppResult<DocumentDetail> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let existing: Option<i64> = conn
        .query_row(
            "SELECT asn FROM documents WHERE id = ?1",
            params![document_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;

    if existing.is_none() {
        let next_asn: i64 = conn.query_row(
            "SELECT COALESCE(MAX(asn), 0) + 1 FROM documents",
            [],
            |r| r.get(0),
        )?;
        conn.execute(
            "UPDATE documents
             SET asn = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            params![next_asn, document_id],
        )?;
    }

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

pub fn set_document_asn_core(
    state: &AppState,
    document_id: i64,
    asn: Option<i64>,
) -> AppResult<DocumentDetail> {
    if let Some(num) = asn {
        if num < 1 {
            return Err(AppError::Validation(
                "Archiv-Seriennummer (ASN) muss mindestens 1 sein.".to_string(),
            ));
        }
    }

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    if let Some(num) = asn {
        let conflict: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE asn = ?1 AND id != ?2)",
            params![num, document_id],
            |r| r.get(0),
        )?;
        if conflict {
            return Err(AppError::Conflict(format!(
                "ASN-{num:04} ist bereits einem anderen Dokument zugewiesen."
            )));
        }
    }

    conn.execute(
        "UPDATE documents
         SET asn = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?2",
        params![asn, document_id],
    )?;

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

// =========================================================================
// Smart Folders (Saved Dynamic Views)
// =========================================================================

#[tauri::command]
pub fn list_smart_folders(state: State<'_, AppState>) -> AppResult<Vec<SmartFolder>> {
    list_smart_folders_core(&state)
}

#[tauri::command]
pub fn create_smart_folder(
    state: State<'_, AppState>,
    name: String,
    icon: Option<String>,
    color: Option<String>,
    filter: SmartFolderFilter,
) -> AppResult<SmartFolder> {
    create_smart_folder_core(
        &state,
        &name,
        icon.as_deref().unwrap_or("filter"),
        color.as_deref().unwrap_or("#3b5bdb"),
        &filter,
    )
}

#[tauri::command]
pub fn delete_smart_folder(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let conn = state.db.lock()?;
    conn.execute("DELETE FROM smart_folders WHERE id = ?1", params![id])?;
    Ok(())
}

#[tauri::command]
pub fn list_smart_folder_documents(
    state: State<'_, AppState>,
    smart_folder_id: i64,
) -> AppResult<Vec<DocumentSummary>> {
    list_smart_folder_documents_core(&state, smart_folder_id)
}

pub fn list_smart_folders_core(state: &AppState) -> AppResult<Vec<SmartFolder>> {
    let conn = state.db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT id, name, icon, color, filter_json, created_at
         FROM smart_folders
         ORDER BY sort_order ASC, lower(name) ASC",
    )?;
    let raw_rows: Vec<(i64, String, String, String, String, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(raw_rows.len());
    for (id, name, icon, color, filter_json, created_at) in raw_rows {
        let filter: SmartFolderFilter = serde_json::from_str(&filter_json).unwrap_or_default();
        let document_count = count_docs_for_filter(&conn, &filter)?;
        out.push(SmartFolder {
            id,
            name,
            icon,
            color,
            filter,
            document_count,
            created_at,
        });
    }

    Ok(out)
}

pub fn create_smart_folder_core(
    state: &AppState,
    raw_name: &str,
    icon: &str,
    color: &str,
    filter: &SmartFolderFilter,
) -> AppResult<SmartFolder> {
    let name = raw_name.trim();
    if name.is_empty() {
        return Err(AppError::Validation(
            "Name der gespeicherten Ansicht darf nicht leer sein.".to_string(),
        ));
    }

    let filter_json = serde_json::to_string(filter)
        .map_err(|e| AppError::Internal(format!("Filter konnte nicht serialisiert werden: {e}")))?;

    let conn = state.db.lock()?;
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM smart_folders WHERE lower(name) = lower(?1))",
        params![name],
        |r| r.get(0),
    )?;
    if exists {
        return Err(AppError::Conflict(format!(
            "Eine gespeicherte Ansicht namens '{name}' existiert bereits."
        )));
    }

    conn.execute(
        "INSERT INTO smart_folders (name, icon, color, filter_json, sort_order)
         VALUES (?1, ?2, ?3, ?4, 100)",
        params![name, icon, color, &filter_json],
    )?;
    let id = conn.last_insert_rowid();
    let created_at: String = conn.query_row(
        "SELECT created_at FROM smart_folders WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    let document_count = count_docs_for_filter(&conn, filter)?;

    Ok(SmartFolder {
        id,
        name: name.to_string(),
        icon: icon.to_string(),
        color: color.to_string(),
        filter: filter.clone(),
        document_count,
        created_at,
    })
}

pub fn list_smart_folder_documents_core(
    state: &AppState,
    smart_folder_id: i64,
) -> AppResult<Vec<DocumentSummary>> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let filter_json: String = conn
        .query_row(
            "SELECT filter_json FROM smart_folders WHERE id = ?1",
            params![smart_folder_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            AppError::NotFound(format!("Gespeicherte Ansicht #{smart_folder_id} nicht gefunden."))
        })?;

    let filter: SmartFolderFilter = serde_json::from_str(&filter_json).unwrap_or_default();
    let (where_clause, params_vec, order_by) = build_smart_folder_sql(&filter);
    let secret_clause = if state.is_secret_unlocked() {
        ""
    } else {
        " AND d.is_encrypted = 0"
    };

    let sql = format!("SELECT d.id FROM documents d {where_clause}{secret_clause} {order_by} LIMIT 250");
    let mut stmt = conn.prepare(&sql)?;
    let ids: Vec<i64> = stmt
        .query_map(rusqlite::params_from_iter(params_vec), |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(doc) = fetch_document_summary(&conn, &storage, id)? {
            out.push(doc);
        }
    }
    Ok(out)
}

fn count_docs_for_filter(conn: &Connection, filter: &SmartFolderFilter) -> AppResult<i64> {
    let (where_clause, params_vec, _) = build_smart_folder_sql(filter);
    let sql = format!("SELECT COUNT(*) FROM documents d {where_clause}");
    let count: i64 =
        conn.query_row(&sql, rusqlite::params_from_iter(params_vec), |r| r.get(0))?;
    Ok(count)
}

fn build_smart_folder_sql(filter: &SmartFolderFilter) -> (String, Vec<Value>, &'static str) {
    let mut joins = String::new();
    let mut conds: Vec<String> = vec!["d.deleted_at IS NULL".to_string()];
    let mut values: Vec<Value> = Vec::new();

    if let Some(ref q) = filter.query {
        if let Some(fts) = build_safe_fts5_query(q) {
            joins.push_str(" INNER JOIN documents_fts ON documents_fts.rowid = d.id ");
            conds.push("documents_fts MATCH ?".to_string());
            values.push(Value::Text(fts));
        }
    }

    if let Some(ref st) = filter.status {
        if matches!(st.as_str(), "inbox" | "suggested" | "filed") {
            conds.push("d.status = ?".to_string());
            values.push(Value::Text(st.clone()));
        }
    }

    if let Some(tid) = filter.tag_id {
        conds.push(
            "EXISTS(SELECT 1 FROM document_tags dt WHERE dt.document_id = d.id AND dt.tag_id = ?)"
                .to_string(),
        );
        values.push(Value::Integer(tid));
    }

    if filter.without_tags {
        conds.push(
            "NOT EXISTS(SELECT 1 FROM document_tags dt WHERE dt.document_id = d.id)".to_string(),
        );
    }

    if filter.has_due_date {
        conds.push("d.due_date IS NOT NULL".to_string());
    }

    if let Some(days) = filter.due_within_days {
        let limit_date = (chrono::Local::now().date_naive()
            + chrono::Duration::days(days.max(0)))
        .format("%Y-%m-%d")
        .to_string();
        conds.push("d.due_date IS NOT NULL AND d.due_date <= ?".to_string());
        values.push(Value::Text(limit_date));
    }

    if filter.action_required_only {
        conds.push(
            "d.action_type IS NOT NULL AND d.action_type != 'archive' AND COALESCE(d.action_item, '') != ''"
                .to_string(),
        );
    }

    if let Some(ref df) = filter.date_from {
        if !df.trim().is_empty() {
            conds.push("COALESCE(d.doc_date, substr(d.created_at, 1, 10)) >= ?".to_string());
            values.push(Value::Text(df.trim().to_string()));
        }
    }

    if let Some(ref dt) = filter.date_to {
        if !dt.trim().is_empty() {
            conds.push("COALESCE(d.doc_date, substr(d.created_at, 1, 10)) <= ?".to_string());
            values.push(Value::Text(dt.trim().to_string()));
        }
    }

    if let Some(ref snd) = filter.sender {
        if !snd.trim().is_empty() {
            conds.push("lower(COALESCE(d.sender, '')) LIKE ?".to_string());
            values.push(Value::Text(format!("%{}%", snd.trim().to_lowercase())));
        }
    }

    if filter.has_asn {
        conds.push("d.asn IS NOT NULL".to_string());
    }

    if filter.unpaid_only {
        conds.push("d.payment_status = 'unpaid'".to_string());
    }

    if filter.contracts_only {
        conds.push("d.is_contract = 1".to_string());
    }

    let order_by = if filter.contracts_only {
        "ORDER BY CASE WHEN d.cancel_by_date IS NULL THEN 1 ELSE 0 END, d.cancel_by_date ASC, d.updated_at DESC"
    } else if filter.due_within_days.is_some() || filter.has_due_date || filter.unpaid_only {
        "ORDER BY CASE WHEN d.due_date IS NULL THEN 1 ELSE 0 END, d.due_date ASC, d.updated_at DESC"
    } else {
        "ORDER BY d.updated_at DESC, d.id DESC"
    };

    (
        format!("{joins} WHERE {}", conds.join(" AND ")),
        values,
        order_by,
    )
}
