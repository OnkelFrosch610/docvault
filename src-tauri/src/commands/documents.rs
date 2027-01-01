use std::path::{Path, PathBuf};

use rusqlite::{params, OptionalExtension};
use tauri::State;

use crate::classifier::{
    build_smart_file_name, extract_document_date, extract_due_date, extract_sender,
    normalize_suggested_file_name, validate_iso_date,
};
use crate::commands::extras::link_documents_core;
use crate::commands::finance::extract_finance_and_contract_from_text;
use crate::commands::folders::{create_folder_core, get_folder_by_id};
use crate::commands::rules::apply_smart_rules_to_document_core;
use crate::commands::security::{
    decrypt_vault_file_on_disk, encrypt_vault_file_on_disk, ensure_document_accessible,
    is_folder_in_secret_subtree,
};
use crate::commands::tags::ensure_tag_by_name;
use crate::extractor::eml::parse_eml_bytes;
use crate::commands::{fetch_document_detail, fetch_document_summary};
use crate::error::{AppError, AppResult};
use crate::models::{
    BatchApplyResult, BatchOperationFailure, DocumentDetail, DocumentSummary, ImportReport,
    ImportSkippedItem, VaultInfo,
};
use crate::state::AppState;
use crate::storage::{classify_file_type, sha256_bytes, sha256_file, FileTypeSupport};

#[tauri::command]
pub fn get_vault_info(state: State<'_, AppState>) -> AppResult<VaultInfo> {
    get_vault_info_core(&state)
}

#[tauri::command]
pub fn list_documents(
    state: State<'_, AppState>,
    folder_id: Option<i64>,
    inbox_only: Option<bool>,
    due_only: Option<bool>,
    tag_id: Option<i64>,
    status_filter: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    sender_filter: Option<String>,
) -> AppResult<Vec<DocumentSummary>> {
    list_documents_filtered_core(
        &state,
        folder_id,
        inbox_only.unwrap_or(false),
        due_only.unwrap_or(false),
        tag_id,
        status_filter.as_deref(),
        date_from.as_deref(),
        date_to.as_deref(),
        sender_filter.as_deref(),
    )
}

#[tauri::command]
pub fn get_document_detail(state: State<'_, AppState>, id: i64) -> AppResult<DocumentDetail> {
    ensure_document_accessible(&state, id)?;
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    fetch_document_detail(&conn, &storage, id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{id} nicht gefunden.")))
}

#[tauri::command]
pub fn import_files(
    state: State<'_, AppState>,
    paths: Vec<String>,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    import_files_core(&state, &paths, target_folder_id)
}

#[tauri::command]
pub fn import_file_bytes(
    state: State<'_, AppState>,
    file_name: String,
    bytes: Vec<u8>,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    import_bytes_core(&state, &file_name, &bytes, target_folder_id)
}

#[tauri::command]
pub fn move_document(
    state: State<'_, AppState>,
    document_id: i64,
    target_folder_id: Option<i64>,
) -> AppResult<DocumentSummary> {
    let next_status = if target_folder_id.is_some() {
        Some("filed")
    } else {
        Some("inbox")
    };
    move_document_internal(&state, document_id, target_folder_id, next_status, None)
}

#[tauri::command]
pub fn update_document_metadata(
    state: State<'_, AppState>,
    document_id: i64,
    doc_date: Option<String>,
    due_date: Option<String>,
    due_label: Option<String>,
    sender: Option<String>,
) -> AppResult<DocumentDetail> {
    update_document_metadata_core(
        &state,
        document_id,
        doc_date.as_deref(),
        due_date.as_deref(),
        due_label.as_deref(),
        sender.as_deref(),
    )
}

#[tauri::command]
pub fn rename_document(
    state: State<'_, AppState>,
    document_id: i64,
    new_name: String,
) -> AppResult<DocumentDetail> {
    rename_document_core(&state, document_id, &new_name)
}

#[tauri::command]
pub fn suggest_document_file_name(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<Option<String>> {
    suggest_document_file_name_core(&state, document_id)
}

#[tauri::command]
pub fn delete_document(state: State<'_, AppState>, document_id: i64) -> AppResult<()> {
    soft_delete_document_core(&state, document_id)
}

#[tauri::command]
pub fn move_documents_batch(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
    target_folder_id: Option<i64>,
) -> AppResult<BatchApplyResult> {
    move_documents_batch_core(&state, &document_ids, target_folder_id)
}

#[tauri::command]
pub fn delete_documents_batch(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
) -> AppResult<usize> {
    soft_delete_documents_batch_core(&state, &document_ids)
}

#[tauri::command]
pub fn list_trash_documents(state: State<'_, AppState>) -> AppResult<Vec<DocumentSummary>> {
    list_trash_documents_core(&state)
}

#[tauri::command]
pub fn restore_document(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<DocumentSummary> {
    restore_document_core(&state, document_id)
}

#[tauri::command]
pub fn restore_documents_batch(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
) -> AppResult<BatchApplyResult> {
    restore_documents_batch_core(&state, &document_ids)
}

#[tauri::command]
pub fn purge_document(state: State<'_, AppState>, document_id: i64) -> AppResult<()> {
    purge_document_core(&state, document_id)
}

#[tauri::command]
pub fn empty_trash(state: State<'_, AppState>) -> AppResult<usize> {
    empty_trash_core(&state)
}

#[tauri::command]
pub fn mark_document_action_done(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<DocumentDetail> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    conn.execute(
        "UPDATE documents
         SET action_item = 'Erledigt',
             action_type = 'archive',
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?1",
        params![document_id],
    )?;
    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

#[tauri::command]
pub fn reextract_document_text(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<DocumentDetail> {
    reextract_document_text_core(&state, document_id)
}

#[tauri::command]
pub fn seed_demo_data(state: State<'_, AppState>) -> AppResult<ImportReport> {
    seed_demo_data_core(&state)
}

pub fn get_vault_info_core(state: &AppState) -> AppResult<VaultInfo> {
    let storage = state.storage_snapshot();
    let base_dir = state.current_base_dir();
    let hot_folder_path = state
        .db
        .get_setting_value("hot_folder_path")?
        .filter(|s| !s.trim().is_empty());

    let conn = state.db.lock()?;
    let inbox_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE status = 'inbox' AND deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let suggested_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE status = 'suggested' AND deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let filed_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE status = 'filed' AND deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let due_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE due_date IS NOT NULL AND deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let trash_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE deleted_at IS NOT NULL",
        [],
        |r| r.get(0),
    )?;
    let action_required_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents
         WHERE deleted_at IS NULL
           AND action_type IS NOT NULL
           AND action_type != 'archive'
           AND COALESCE(action_item, '') != ''",
        [],
        |r| r.get(0),
    )?;
    let unpaid_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE deleted_at IS NULL AND payment_status = 'unpaid'",
        [],
        |r| r.get(0),
    )?;
    let contracts_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents WHERE deleted_at IS NULL AND is_contract = 1",
        [],
        |r| r.get(0),
    )?;
    let urgent_cutoff = (chrono::Local::now().date_naive() + chrono::Duration::days(60))
        .format("%Y-%m-%d")
        .to_string();
    let contracts_urgent_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM documents
         WHERE deleted_at IS NULL AND is_contract = 1
           AND cancel_by_date IS NOT NULL AND cancel_by_date <= ?1",
        params![&urgent_cutoff],
        |r| r.get(0),
    )?;
    let active_rules_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM smart_rules WHERE enabled = 1",
        [],
        |r| r.get(0),
    )?;
    let embedded_documents_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM document_embeddings e
         INNER JOIN documents d ON d.id = e.document_id
         WHERE d.deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let total_documents = inbox_count + suggested_count + filed_count;
    let total_folders: i64 =
        conn.query_row("SELECT COUNT(*) FROM folders", [], |r| r.get(0))?;
    let journal_mode: String =
        conn.query_row("PRAGMA journal_mode;", [], |r| r.get(0))?;

    Ok(VaultInfo {
        base_dir: base_dir.to_string_lossy().to_string(),
        vault_root: storage.vault_root().to_string_lossy().to_string(),
        db_path: state.db.path().to_string_lossy().to_string(),
        hot_folder_path,
        inbox_count,
        suggested_count,
        filed_count,
        due_count,
        trash_count,
        action_required_count,
        unpaid_count,
        contracts_count,
        contracts_urgent_count,
        active_rules_count,
        embedded_documents_count,
        total_documents,
        total_folders,
        journal_mode,
        ocr_provider: state.extractor.ocr_provider_name().to_string(),
        learned_examples_count: filed_count,
    })
}

#[allow(dead_code)]
pub fn list_documents_core(
    state: &AppState,
    folder_id: Option<i64>,
    inbox_only: bool,
    status_filter: Option<&str>,
) -> AppResult<Vec<DocumentSummary>> {
    list_documents_filtered_core(
        state,
        folder_id,
        inbox_only,
        false,
        None,
        status_filter,
        None,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn list_documents_filtered_core(
    state: &AppState,
    folder_id: Option<i64>,
    inbox_only: bool,
    due_only: bool,
    tag_id: Option<i64>,
    status_filter: Option<&str>,
    date_from: Option<&str>,
    date_to: Option<&str>,
    sender_filter: Option<&str>,
) -> AppResult<Vec<DocumentSummary>> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let mut sql = String::from(
        "SELECT d.id
         FROM documents d
         WHERE d.deleted_at IS NULL",
    );
    if !state.is_secret_unlocked() {
        sql.push_str(" AND d.is_encrypted = 0");
    }
    let mut param_values: Vec<rusqlite::types::Value> = Vec::new();

    if inbox_only {
        sql.push_str(" AND (d.folder_id IS NULL OR d.status IN ('inbox', 'suggested'))");
    } else if due_only {
        sql.push_str(" AND d.due_date IS NOT NULL");
    } else if let Some(tid) = tag_id {
        sql.push_str(
            " AND EXISTS(SELECT 1 FROM document_tags dt WHERE dt.document_id = d.id AND dt.tag_id = ?)",
        );
        param_values.push(rusqlite::types::Value::Integer(tid));
    } else if let Some(fid) = folder_id {
        sql.push_str(" AND d.folder_id = ?");
        param_values.push(rusqlite::types::Value::Integer(fid));
    }

    if let Some(status) = status_filter {
        if matches!(status, "inbox" | "suggested" | "filed") {
            sql.push_str(" AND d.status = ?");
            param_values.push(rusqlite::types::Value::Text(status.to_string()));
        }
    }

    if let Some(df) = date_from.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND COALESCE(d.doc_date, substr(d.created_at, 1, 10)) >= ?");
        param_values.push(rusqlite::types::Value::Text(df.to_string()));
    }
    if let Some(dt) = date_to.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND COALESCE(d.doc_date, substr(d.created_at, 1, 10)) <= ?");
        param_values.push(rusqlite::types::Value::Text(dt.to_string()));
    }
    if let Some(sf) = sender_filter.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND lower(COALESCE(d.sender, '')) LIKE ?");
        param_values.push(rusqlite::types::Value::Text(format!("%{}%", sf.to_lowercase())));
    }

    if due_only {
        sql.push_str(" ORDER BY d.due_date ASC, d.updated_at DESC");
    } else {
        sql.push_str(" ORDER BY d.updated_at DESC, d.id DESC");
    }

    let mut stmt = conn.prepare(&sql)?;
    let ids: Vec<i64> = stmt
        .query_map(rusqlite::params_from_iter(param_values), |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut results = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(summary) = fetch_document_summary(&conn, &storage, id)? {
            results.push(summary);
        }
    }

    Ok(results)
}

pub fn import_files_core(
    state: &AppState,
    paths: &[String],
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    let mut report = ImportReport {
        imported: Vec::new(),
        duplicates: Vec::new(),
        ignored_images: Vec::new(),
        unsupported: Vec::new(),
        errors: Vec::new(),
    };

    let storage = state.storage_snapshot();
    let target_dir = resolve_target_dir(state, &storage, target_folder_id)?;

    for raw_path in paths {
        let src = Path::new(raw_path);
        let display_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(raw_path)
            .to_string();

        if !src.exists() || !src.is_file() {
            report.errors.push(ImportSkippedItem {
                file_name: display_name,
                reason: "Datei nicht gefunden oder kein regulaeres Dokument.".to_string(),
                existing_document_id: None,
            });
            continue;
        }

        let mime_type = match classify_file_type(&display_name) {
            FileTypeSupport::Supported { mime_type, .. } => mime_type,
            FileTypeSupport::IgnoredImage { ext } => {
                report.ignored_images.push(ImportSkippedItem {
                    file_name: display_name,
                    reason: format!(
                        "Reine Bilddatei (.{ext}) wird gemaess Filter von der Sortierung ausgeschlossen."
                    ),
                    existing_document_id: None,
                });
                continue;
            }
            FileTypeSupport::Unsupported { ext } => {
                report.unsupported.push(ImportSkippedItem {
                    file_name: display_name,
                    reason: format!(
                        "Dateiformat '.{ext}' wird nicht unterstuetzt (erlaubt: .pdf, .docx, .odt, .txt, .md, .csv, .xlsx)."
                    ),
                    existing_document_id: None,
                });
                continue;
            }
        };

        let hash = match sha256_file(src) {
            Ok(h) => h,
            Err(err) => {
                report.errors.push(ImportSkippedItem {
                    file_name: display_name,
                    reason: format!("SHA-256 Pruefsumme fehlgeschlagen: {err}"),
                    existing_document_id: None,
                });
                continue;
            }
        };

        if let Some((existing_id, existing_name, in_trash)) = find_duplicate_by_sha256(state, &hash)? {
            let reason = if in_trash {
                format!(
                    "Duplikat erkannt: '{existing_name}' befindet sich aktuell im Papierkorb (dort wiederherstellen oder endgültig löschen)."
                )
            } else {
                format!("Duplikat erkannt (SHA-256 identisch mit '{existing_name}').")
            };
            report.duplicates.push(ImportSkippedItem {
                file_name: display_name,
                reason,
                existing_document_id: Some(existing_id),
            });
            continue;
        }

        match storage.copy_into_vault(src, &target_dir, &display_name) {
            Ok((dest_path, final_name, file_size)) => {
                match persist_imported_document(
                    state,
                    target_folder_id,
                    &final_name,
                    &dest_path,
                    &mime_type,
                    file_size as i64,
                    &hash,
                ) {
                    Ok(doc) => report.imported.push(doc),
                    Err(err) => {
                        let _ = std::fs::remove_file(&dest_path);
                        report.errors.push(ImportSkippedItem {
                            file_name: display_name,
                            reason: format!("Speichern in DB fehlgeschlagen: {err}"),
                            existing_document_id: None,
                        });
                    }
                }
            }
            Err(err) => {
                report.errors.push(ImportSkippedItem {
                    file_name: display_name,
                    reason: format!("Kopieren in Tresor fehlgeschlagen: {err}"),
                    existing_document_id: None,
                });
            }
        }
    }

    Ok(report)
}

pub fn import_bytes_core(
    state: &AppState,
    file_name: &str,
    bytes: &[u8],
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    let mut report = ImportReport {
        imported: Vec::new(),
        duplicates: Vec::new(),
        ignored_images: Vec::new(),
        unsupported: Vec::new(),
        errors: Vec::new(),
    };

    let storage = state.storage_snapshot();
    let target_dir = resolve_target_dir(state, &storage, target_folder_id)?;

    let mime_type = match classify_file_type(file_name) {
        FileTypeSupport::Supported { mime_type, .. } => mime_type,
        FileTypeSupport::IgnoredImage { ext } => {
            report.ignored_images.push(ImportSkippedItem {
                file_name: file_name.to_string(),
                reason: format!(
                    "Reine Bilddatei (.{ext}) wird gemaess Filter von der Sortierung ausgeschlossen."
                ),
                existing_document_id: None,
            });
            return Ok(report);
        }
        FileTypeSupport::Unsupported { ext } => {
            report.unsupported.push(ImportSkippedItem {
                file_name: file_name.to_string(),
                reason: format!("Dateiformat '.{ext}' wird nicht unterstuetzt."),
                existing_document_id: None,
            });
            return Ok(report);
        }
    };

    let hash = sha256_bytes(bytes);
    if let Some((existing_id, existing_name, in_trash)) = find_duplicate_by_sha256(state, &hash)? {
        let reason = if in_trash {
            format!(
                "Duplikat erkannt: '{existing_name}' befindet sich aktuell im Papierkorb (dort wiederherstellen oder endgültig löschen)."
            )
        } else {
            format!("Duplikat erkannt (SHA-256 identisch mit '{existing_name}').")
        };
        report.duplicates.push(ImportSkippedItem {
            file_name: file_name.to_string(),
            reason,
            existing_document_id: Some(existing_id),
        });
        return Ok(report);
    }

    let (dest_path, final_name, file_size) =
        storage.write_bytes_into_vault(bytes, &target_dir, file_name)?;

    match persist_imported_document(
        state,
        target_folder_id,
        &final_name,
        &dest_path,
        &mime_type,
        file_size as i64,
        &hash,
    ) {
        Ok(doc) => report.imported.push(doc),
        Err(err) => {
            let _ = std::fs::remove_file(&dest_path);
            return Err(err);
        }
    }

    Ok(report)
}

fn persist_imported_document(
    state: &AppState,
    target_folder_id: Option<i64>,
    final_name: &str,
    dest_path: &Path,
    mime_type: &str,
    file_size: i64,
    sha256: &str,
) -> AppResult<DocumentSummary> {
    let is_eml = final_name.to_ascii_lowercase().ends_with(".eml");
    let eml_parsed = if is_eml {
        std::fs::read(dest_path).ok().map(|b| parse_eml_bytes(&b))
    } else {
        None
    };

    let extraction = state.extractor.extract(dest_path).unwrap_or_else(|_| {
        crate::extractor::ExtractionOutcome {
            text: String::new(),
            needs_ocr: false,
        }
    });

    let detected_date = eml_parsed
        .as_ref()
        .and_then(|e| e.iso_date.clone())
        .or_else(|| extract_document_date(final_name, &extraction.text));
    let (mut detected_due_date, mut detected_due_label) = extract_due_date(&extraction.text);
    let detected_sender = eml_parsed
        .as_ref()
        .map(|e| e.from.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| extract_sender(&extraction.text));
    let fin = extract_finance_and_contract_from_text(
        &extraction.text,
        final_name,
        detected_sender.as_deref(),
        detected_date.as_deref(),
    );
    if detected_due_date.is_none() && fin.cancel_by_date.is_some() {
        detected_due_date = fin.cancel_by_date.clone();
        detected_due_label = Some("Kuendigungsfrist".to_string());
    }

    let status = if target_folder_id.is_some() {
        "filed"
    } else {
        "inbox"
    };

    // If importing directly into a Secret folder, encrypt file with AES-256-GCM on disk!
    let target_is_secret = match target_folder_id {
        Some(fid) => {
            let conn = state.db.lock()?;
            is_folder_in_secret_subtree(&conn, fid).unwrap_or(false)
        }
        None => false,
    };
    let (actual_disk_path, is_encrypted_flag) = if target_is_secret {
        let enc_path = encrypt_vault_file_on_disk(state, dest_path)?;
        (enc_path, true)
    } else {
        (dest_path.to_path_buf(), false)
    };

    let storage = state.storage_snapshot();
    let doc_id = {
        let conn = state.db.lock()?;
        let disk_path_str = actual_disk_path.to_string_lossy().to_string();

        conn.execute(
            "INSERT INTO documents (
                folder_id, file_name, disk_path, mime_type, file_size, sha256,
                extracted_text, doc_date, due_date, due_label, sender,
                invoice_amount, invoice_vat_amount, invoice_iban, invoice_bic,
                invoice_recipient, invoice_reference, invoice_number, payment_status,
                is_contract, contract_start, contract_end, notice_period_days,
                auto_renewal_months, cancel_by_date, contract_monthly_cost,
                is_encrypted, status, needs_ocr
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19,
                ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29
             )",
            params![
                target_folder_id,
                final_name,
                &disk_path_str,
                mime_type,
                file_size,
                sha256,
                &extraction.text,
                &detected_date,
                &detected_due_date,
                &detected_due_label,
                &detected_sender,
                fin.invoice_amount,
                fin.invoice_vat_amount,
                &fin.invoice_iban,
                &fin.invoice_bic,
                &fin.invoice_recipient,
                &fin.invoice_reference,
                &fin.invoice_number,
                &fin.payment_status,
                if fin.is_contract { 1 } else { 0 },
                &fin.contract_start,
                &fin.contract_end,
                fin.notice_period_days,
                fin.auto_renewal_months,
                &fin.cancel_by_date,
                fin.contract_monthly_cost,
                if is_encrypted_flag { 1 } else { 0 },
                status,
                if extraction.needs_ocr { 1 } else { 0 }
            ],
        )?;

        conn.last_insert_rowid()
    };

    // Auto-import & cross-link any supported attachments inside imported `.eml` emails!
    if let Some(parsed_email) = eml_parsed {
        for att in parsed_email.attachments {
            if let Ok(att_report) = import_bytes_core(state, &att.file_name, &att.bytes, target_folder_id) {
                for imported_att in att_report.imported {
                    let _ = link_documents_core(state, imported_att.id, doc_id, "Anhang von");
                }
            }
        }
    }

    // Instant deterministic Smart Rules (Hazel-style) on Inbox import (zero LLM wait time!)
    if target_folder_id.is_none() {
        let _ = apply_smart_rules_to_document_core(state, doc_id);
    }

    let conn = state.db.lock()?;
    fetch_document_summary(&conn, &storage, doc_id)?
        .ok_or_else(|| AppError::Internal("Importiertes Dokument konnte nicht geladen werden.".to_string()))
}

fn find_duplicate_by_sha256(
    state: &AppState,
    hash: &str,
) -> AppResult<Option<(i64, String, bool)>> {
    let conn = state.db.lock()?;
    let existing = conn
        .query_row(
            "SELECT id, file_name, deleted_at IS NOT NULL FROM documents WHERE sha256 = ?1",
            params![hash],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            },
        )
        .optional()?;
    Ok(existing)
}

fn resolve_target_dir(
    state: &AppState,
    storage: &crate::storage::VaultStorage,
    target_folder_id: Option<i64>,
) -> AppResult<PathBuf> {
    match target_folder_id {
        Some(fid) => {
            let conn = state.db.lock()?;
            let folder = get_folder_by_id(&conn, fid)?;
            Ok(PathBuf::from(folder.disk_path))
        }
        None => Ok(storage.inbox_dir()),
    }
}

pub struct SuggestionResolution<'a> {
    pub suggestion_id: i64,
    pub decision: &'a str,
    pub apply_doc_date: Option<String>,
    pub apply_due_date: Option<String>,
    pub apply_due_label: Option<String>,
    pub apply_sender: Option<String>,
    pub apply_tags: Vec<String>,
    pub rename_to: Option<String>,
}

/// Safe `move_document` pipeline:
/// 1. Moves the file on disk first.
/// 2. Updates SQLite inside a transaction.
/// 3. Automatically rolls back the file on disk to its original path if the DB step fails.
pub fn move_document_internal(
    state: &AppState,
    document_id: i64,
    target_folder_id: Option<i64>,
    new_status: Option<&str>,
    suggestion: Option<SuggestionResolution<'_>>,
) -> AppResult<DocumentSummary> {
    move_document_with_db_hook(
        state,
        document_id,
        target_folder_id,
        new_status,
        suggestion,
        |_| Ok(()),
    )
}

pub(crate) fn move_document_with_db_hook<F>(
    state: &AppState,
    document_id: i64,
    target_folder_id: Option<i64>,
    new_status: Option<&str>,
    suggestion: Option<SuggestionResolution<'_>>,
    before_commit_hook: F,
) -> AppResult<DocumentSummary>
where
    F: FnOnce(&rusqlite::Transaction<'_>) -> AppResult<()>,
{
    let storage = state.storage_snapshot();
    let (old_path, old_file_name, current_status, target_dir) = {
        let conn = state.db.lock()?;
        let (disk_path, file_name, status): (String, String, String) = conn
            .query_row(
                "SELECT disk_path, file_name, status FROM documents WHERE id = ?1",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;

        let target_dir = match target_folder_id {
            Some(fid) => PathBuf::from(get_folder_by_id(&conn, fid)?.disk_path),
            None => storage.inbox_dir(),
        };

        (PathBuf::from(disk_path), file_name, status, target_dir)
    };

    let desired_file_name = suggestion
        .as_ref()
        .and_then(|s| s.rename_to.as_deref())
        .and_then(|raw| normalize_suggested_file_name(raw, &old_file_name))
        .unwrap_or_else(|| old_file_name.clone());

    let same_dir = old_path.parent() == Some(target_dir.as_path());
    let same_name = desired_file_name == old_file_name;
    let (new_path, new_file_name) = if same_dir && same_name {
        (old_path.clone(), old_file_name.clone())
    } else if same_dir && desired_file_name.eq_ignore_ascii_case(&old_file_name) {
        (
            storage.ensure_within_vault(&target_dir.join(&desired_file_name))?,
            desired_file_name,
        )
    } else {
        storage.unique_file_path(&target_dir, &desired_file_name)?
    };

    let moved_on_disk = old_path != new_path;

    // STEP 1: Move file on disk FIRST
    if moved_on_disk {
        storage.move_file_on_disk(&old_path, &new_path)?;
    }

    // STEP 2: Update SQLite inside a transaction
    let final_status = new_status.unwrap_or(&current_status).to_string();
    let db_result: AppResult<DocumentSummary> = (|| {
        let mut conn = state.db.lock()?;
        let tx = conn.transaction()?;

        let new_path_str = new_path.to_string_lossy().to_string();
        tx.execute(
            "UPDATE documents
             SET folder_id = ?1,
                 disk_path = ?2,
                 file_name = ?3,
                 status = ?4,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?5",
            params![
                target_folder_id,
                &new_path_str,
                &new_file_name,
                &final_status,
                document_id
            ],
        )?;

        if let Some(res) = suggestion {
            tx.execute(
                "UPDATE ai_suggestions
                 SET decision = ?1,
                     decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?2 AND document_id = ?3",
                params![res.decision, res.suggestion_id, document_id],
            )?;

            if let Some(date) = res.apply_doc_date {
                tx.execute(
                    "UPDATE documents
                     SET doc_date = COALESCE(doc_date, ?1)
                     WHERE id = ?2",
                    params![date, document_id],
                )?;
            }
            if let Some(sender) = res.apply_sender {
                tx.execute(
                    "UPDATE documents
                     SET sender = COALESCE(sender, ?1)
                     WHERE id = ?2",
                    params![sender, document_id],
                )?;
            }
            if let Some(due_date) = res.apply_due_date {
                tx.execute(
                    "UPDATE documents
                     SET due_date = COALESCE(due_date, ?1),
                         due_label = COALESCE(due_label, ?2)
                     WHERE id = ?3",
                    params![due_date, res.apply_due_label, document_id],
                )?;
            }
            for tag_name in res.apply_tags {
                if let Ok(tag) = ensure_tag_by_name(&tx, &tag_name, None) {
                    let _ = tx.execute(
                        "INSERT OR IGNORE INTO document_tags (document_id, tag_id) VALUES (?1, ?2)",
                        params![document_id, tag.id],
                    );
                }
            }
        } else if final_status == "filed" {
            // If user manually moved a suggested document directly into a folder, mark pending suggestions overridden
            tx.execute(
                "UPDATE ai_suggestions
                 SET decision = 'overridden',
                     decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE document_id = ?1 AND decision = 'pending'",
                params![document_id],
            )?;
        }

        before_commit_hook(&tx)?;
        tx.commit()?;

        fetch_document_summary(&conn, &storage, document_id)?.ok_or_else(|| {
            AppError::Internal("Verschobenes Dokument konnte nicht geladen werden.".to_string())
        })
    })();

    // STEP 3: Rollback disk move if DB update failed
    let moved_doc = match db_result {
        Ok(doc) => doc,
        Err(err) => {
            if moved_on_disk {
                if let Err(rollback_err) = storage.move_file_on_disk(&new_path, &old_path) {
                    return Err(AppError::Internal(format!(
                        "DB-Fehler ({err}); zusaetzlich Fehler beim Datei-Rollback ({rollback_err})."
                    )));
                }
            }
            return Err(err);
        }
    };

    // STEP 4: Keep AES-256-GCM disk encryption in sync when moving into or out of a Secret folder
    let target_is_secret = match target_folder_id {
        Some(fid) => {
            let conn = state.db.lock()?;
            is_folder_in_secret_subtree(&conn, fid).unwrap_or(false)
        }
        None => false,
    };

    if target_is_secret && !moved_doc.is_encrypted {
        let enc_path = encrypt_vault_file_on_disk(state, Path::new(&moved_doc.disk_path))?;
        let conn = state.db.lock()?;
        conn.execute(
            "UPDATE documents SET disk_path = ?1, is_encrypted = 1 WHERE id = ?2",
            params![enc_path.to_string_lossy().as_ref(), document_id],
        )?;
        return fetch_document_summary(&conn, &storage, document_id)?
            .ok_or_else(|| AppError::Internal("Verschluesseltes Dokument nicht gefunden.".to_string()));
    } else if !target_is_secret && moved_doc.is_encrypted {
        let plain_path = decrypt_vault_file_on_disk(state, Path::new(&moved_doc.disk_path))?;
        let conn = state.db.lock()?;
        conn.execute(
            "UPDATE documents SET disk_path = ?1, is_encrypted = 0 WHERE id = ?2",
            params![plain_path.to_string_lossy().as_ref(), document_id],
        )?;
        return fetch_document_summary(&conn, &storage, document_id)?
            .ok_or_else(|| AppError::Internal("Entschluesseltes Dokument nicht gefunden.".to_string()));
    }

    Ok(moved_doc)
}

pub fn update_document_metadata_core(
    state: &AppState,
    document_id: i64,
    doc_date: Option<&str>,
    due_date: Option<&str>,
    due_label: Option<&str>,
    sender: Option<&str>,
) -> AppResult<DocumentDetail> {
    let cleaned_date = match doc_date.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(validate_iso_date(raw).ok_or_else(|| {
            AppError::Validation(
                "Datum muss im ISO-Format JJJJ-MM-TT angegeben werden (z. B. 2026-03-15)."
                    .to_string(),
            )
        })?),
        None => None,
    };

    let cleaned_due_date = match due_date.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(validate_iso_date(raw).ok_or_else(|| {
            AppError::Validation(
                "Fristdatum muss im ISO-Format JJJJ-MM-TT angegeben werden.".to_string(),
            )
        })?),
        None => None,
    };

    let cleaned_due_label = if cleaned_due_date.is_some() {
        due_label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or_else(|| Some("Frist".to_string()))
    } else {
        None
    };

    let cleaned_sender = sender
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    let affected = conn.execute(
        "UPDATE documents
         SET doc_date = ?1,
             due_date = ?2,
             due_label = ?3,
             sender = ?4,
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?5",
        params![
            &cleaned_date,
            &cleaned_due_date,
            &cleaned_due_label,
            &cleaned_sender,
            document_id
        ],
    )?;

    if affected == 0 {
        return Err(AppError::NotFound(format!(
            "Dokument #{document_id} nicht gefunden."
        )));
    }

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

/// Safely renames a managed document directly on disk AND in SQLite (updating FTS5 via trigger).
/// Preserves the original file extension and rolls back on disk if the DB transaction fails.
pub fn rename_document_core(
    state: &AppState,
    document_id: i64,
    raw_new_name: &str,
) -> AppResult<DocumentDetail> {
    rename_document_with_db_hook(state, document_id, raw_new_name, |_| Ok(()))
}

pub(crate) fn rename_document_with_db_hook<F>(
    state: &AppState,
    document_id: i64,
    raw_new_name: &str,
    before_commit_hook: F,
) -> AppResult<DocumentDetail>
where
    F: FnOnce(&rusqlite::Transaction<'_>) -> AppResult<()>,
{
    let trimmed = raw_new_name.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Dateiname darf nicht leer sein.".to_string(),
        ));
    }

    let (old_file_name, old_path) = {
        let conn = state.db.lock()?;
        let (name, path_str): (String, String) = conn
            .query_row(
                "SELECT file_name, disk_path FROM documents WHERE id = ?1",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (name, PathBuf::from(path_str))
    };

    let safe_input = crate::storage::VaultStorage::sanitize_file_name(trimmed)?;

    // Protect original file extension so users never accidentally break PDF/DOCX/XLSX types
    let orig_ext = Path::new(&old_file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let final_name = if !orig_ext.is_empty() {
        let expected_suffix = format!(".{}", orig_ext.to_ascii_lowercase());
        if safe_input.to_ascii_lowercase().ends_with(&expected_suffix) {
            let stem = &safe_input[..safe_input.len() - expected_suffix.len()];
            if stem.trim().is_empty() {
                return Err(AppError::Validation(
                    "Dateiname darf nicht nur aus der Dateiendung bestehen.".to_string(),
                ));
            }
            safe_input
        } else {
            format!("{safe_input}.{orig_ext}")
        }
    } else {
        safe_input
    };

    let storage = state.storage_snapshot();
    if final_name == old_file_name {
        let conn = state.db.lock()?;
        return fetch_document_detail(&conn, &storage, document_id)?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")));
    }

    let parent_dir = old_path.parent().ok_or_else(|| {
        AppError::Internal("Elternverzeichnis der Datei konnte nicht ermittelt werden.".to_string())
    })?;
    let new_path = storage.ensure_within_vault(&parent_dir.join(&final_name))?;

    let case_only = old_path
        .to_string_lossy()
        .eq_ignore_ascii_case(&new_path.to_string_lossy());
    if !case_only && new_path.exists() {
        return Err(AppError::Conflict(format!(
            "In diesem Ordner existiert bereits eine Datei namens '{final_name}'."
        )));
    }

    // STEP 1: Rename file on disk FIRST
    storage.move_file_on_disk(&old_path, &new_path)?;

    // STEP 2: Update SQLite (automatically updates FTS5 via trigger)
    let db_result: AppResult<DocumentDetail> = (|| {
        let mut conn = state.db.lock()?;
        let tx = conn.transaction()?;
        let new_path_str = new_path.to_string_lossy().to_string();

        tx.execute(
            "UPDATE documents
             SET file_name = ?1,
                 disk_path = ?2,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?3",
            params![&final_name, &new_path_str, document_id],
        )?;

        before_commit_hook(&tx)?;
        tx.commit()?;

        fetch_document_detail(&conn, &storage, document_id)?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
    })();

    // STEP 3: Roll back file name on disk if DB update failed
    if let Err(err) = db_result {
        if let Err(rollback_err) = storage.move_file_on_disk(&new_path, &old_path) {
            return Err(AppError::Internal(format!(
                "DB-Fehler ({err}); zusaetzlich Fehler beim Umbenennungs-Rollback ({rollback_err})."
            )));
        }
        return Err(err);
    }

    db_result
}

pub fn suggest_document_file_name_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<Option<String>> {
    let conn = state.db.lock()?;
    let (file_name, extracted_text, doc_date, sender, folder_name): (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT d.file_name, d.extracted_text, d.doc_date, d.sender, f.name
             FROM documents d
             LEFT JOIN folders f ON f.id = d.folder_id
             WHERE d.id = ?1",
            params![document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;

    let effective_date = doc_date.or_else(|| extract_document_date(&file_name, &extracted_text));
    let effective_sender = sender.or_else(|| extract_sender(&extracted_text));

    Ok(build_smart_file_name(
        &file_name,
        effective_date.as_deref(),
        effective_sender.as_deref(),
        folder_name.as_deref(),
        &extracted_text,
    ))
}

/// Soft-deletes a document safely by moving it into `<vault_root>/_trash/` first,
/// then setting `deleted_at` in SQLite (with automatic disk rollback on DB error).
pub fn soft_delete_document_core(state: &AppState, document_id: i64) -> AppResult<()> {
    let storage = state.storage_snapshot();
    let (file_name, old_path, already_deleted): (String, PathBuf, bool) = {
        let conn = state.db.lock()?;
        let (name, path_str, del): (String, String, Option<String>) = conn
            .query_row(
                "SELECT file_name, disk_path, deleted_at FROM documents WHERE id = ?1",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (name, PathBuf::from(path_str), del.is_some())
    };

    if already_deleted {
        return Ok(());
    }

    let trash_dir = storage.trash_dir();
    storage.create_dir_on_disk(&trash_dir)?;
    let (trash_path, _) = storage.unique_file_path(&trash_dir, &file_name)?;

    let moved_on_disk = if old_path.exists() {
        storage.move_file_on_disk(&old_path, &trash_path)?;
        true
    } else {
        false
    };

    let db_res: AppResult<()> = (|| {
        let conn = state.db.lock()?;
        let trash_path_str = trash_path.to_string_lossy().to_string();
        conn.execute(
            "UPDATE documents
             SET disk_path = ?1,
                 deleted_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now'),
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            params![&trash_path_str, document_id],
        )?;
        Ok(())
    })();

    if let Err(err) = db_res {
        if moved_on_disk {
            let _ = storage.move_file_on_disk(&trash_path, &old_path);
        }
        return Err(err);
    }

    Ok(())
}

pub fn soft_delete_documents_batch_core(state: &AppState, document_ids: &[i64]) -> AppResult<usize> {
    let mut seen = std::collections::HashSet::new();
    let mut count = 0usize;
    for &doc_id in document_ids {
        if !seen.insert(doc_id) {
            continue;
        }
        soft_delete_document_core(state, doc_id)?;
        count += 1;
    }
    Ok(count)
}

pub fn list_trash_documents_core(state: &AppState) -> AppResult<Vec<DocumentSummary>> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    let mut stmt = conn.prepare(
        "SELECT id FROM documents WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC",
    )?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(doc) = fetch_document_summary(&conn, &storage, id)? {
            out.push(doc);
        }
    }
    Ok(out)
}

/// Restores a soft-deleted document from `_trash/` back to its original folder (or `_inbox/`).
pub fn restore_document_core(state: &AppState, document_id: i64) -> AppResult<DocumentSummary> {
    let storage = state.storage_snapshot();
    let (file_name, trash_path, orig_folder_id, target_dir) = {
        let conn = state.db.lock()?;
        let (name, path_str, folder_id, del): (String, String, Option<i64>, Option<String>) = conn
            .query_row(
                "SELECT file_name, disk_path, folder_id, deleted_at FROM documents WHERE id = ?1",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;

        if del.is_none() {
            return fetch_document_summary(&conn, &storage, document_id)?
                .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")));
        }

        let target_dir = match folder_id {
            Some(fid) => match get_folder_by_id(&conn, fid) {
                Ok(f) => PathBuf::from(f.disk_path),
                Err(_) => storage.inbox_dir(),
            },
            None => storage.inbox_dir(),
        };

        (name, PathBuf::from(path_str), folder_id, target_dir)
    };

    storage.create_dir_on_disk(&target_dir)?;
    let (restored_path, restored_name) = storage.unique_file_path(&target_dir, &file_name)?;

    let moved_on_disk = if trash_path.exists() {
        storage.move_file_on_disk(&trash_path, &restored_path)?;
        true
    } else {
        false
    };

    let db_res: AppResult<DocumentSummary> = (|| {
        let conn = state.db.lock()?;
        let restored_path_str = restored_path.to_string_lossy().to_string();
        let effective_folder_id = if target_dir == storage.inbox_dir() {
            None
        } else {
            orig_folder_id
        };
        conn.execute(
            "UPDATE documents
             SET folder_id = ?1,
                 file_name = ?2,
                 disk_path = ?3,
                 deleted_at = NULL,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?4",
            params![effective_folder_id, &restored_name, &restored_path_str, document_id],
        )?;

        fetch_document_summary(&conn, &storage, document_id)?.ok_or_else(|| {
            AppError::Internal("Wiederhergestelltes Dokument konnte nicht geladen werden.".to_string())
        })
    })();

    if let Err(err) = db_res {
        if moved_on_disk {
            let _ = storage.move_file_on_disk(&restored_path, &trash_path);
        }
        return Err(err);
    }

    db_res
}

pub fn restore_documents_batch_core(
    state: &AppState,
    document_ids: &[i64],
) -> AppResult<BatchApplyResult> {
    let mut seen = std::collections::HashSet::new();
    let mut succeeded = Vec::new();
    let mut failed = Vec::new();

    for &doc_id in document_ids {
        if !seen.insert(doc_id) {
            continue;
        }
        match restore_document_core(state, doc_id) {
            Ok(doc) => succeeded.push(doc),
            Err(err) => failed.push(BatchOperationFailure {
                id: doc_id,
                reason: err.to_string(),
            }),
        }
    }

    Ok(BatchApplyResult { succeeded, failed })
}

/// Permanently removes a document from SQLite and disk (used inside Trash view).
pub fn purge_document_core(state: &AppState, document_id: i64) -> AppResult<()> {
    let disk_path: PathBuf = {
        let conn = state.db.lock()?;
        let path_str: String = conn
            .query_row(
                "SELECT disk_path FROM documents WHERE id = ?1",
                params![document_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        PathBuf::from(path_str)
    };

    let storage = state.storage_snapshot();
    storage.ensure_within_vault(&disk_path)?;

    {
        let conn = state.db.lock()?;
        conn.execute("DELETE FROM documents WHERE id = ?1", params![document_id])?;
    }

    if disk_path.exists() {
        let _ = std::fs::remove_file(&disk_path);
    }

    Ok(())
}

pub fn empty_trash_core(state: &AppState) -> AppResult<usize> {
    let trashed_ids: Vec<i64> = {
        let conn = state.db.lock()?;
        let mut stmt = conn.prepare("SELECT id FROM documents WHERE deleted_at IS NOT NULL")?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    let mut purged = 0usize;
    for id in trashed_ids {
        purge_document_core(state, id)?;
        purged += 1;
    }
    Ok(purged)
}

#[allow(dead_code)]
pub fn delete_document_core(state: &AppState, document_id: i64) -> AppResult<()> {
    purge_document_core(state, document_id)
}

#[allow(dead_code)]
pub fn delete_documents_batch_core(state: &AppState, document_ids: &[i64]) -> AppResult<usize> {
    soft_delete_documents_batch_core(state, document_ids)
}

pub fn move_documents_batch_core(
    state: &AppState,
    document_ids: &[i64],
    target_folder_id: Option<i64>,
) -> AppResult<BatchApplyResult> {
    let mut seen = std::collections::HashSet::new();
    let mut succeeded = Vec::new();
    let mut failed = Vec::new();
    let next_status = if target_folder_id.is_some() {
        Some("filed")
    } else {
        Some("inbox")
    };

    for &doc_id in document_ids {
        if !seen.insert(doc_id) {
            continue;
        }
        match move_document_internal(state, doc_id, target_folder_id, next_status, None) {
            Ok(doc) => succeeded.push(doc),
            Err(err) => failed.push(BatchOperationFailure {
                id: doc_id,
                reason: err.to_string(),
            }),
        }
    }

    Ok(BatchApplyResult { succeeded, failed })
}

pub fn reextract_document_text_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<DocumentDetail> {
    let (file_name, disk_path) = {
        let conn = state.db.lock()?;
        let (name, path_str): (String, String) = conn
            .query_row(
                "SELECT file_name, disk_path FROM documents WHERE id = ?1",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (name, PathBuf::from(path_str))
    };

    if !disk_path.exists() {
        return Err(AppError::NotFound(format!(
            "Datei nicht mehr auf der Platte gefunden: {}",
            disk_path.display()
        )));
    }

    let storage = state.storage_snapshot();
    let extraction = state.extractor.extract(&disk_path)?;
    let detected_date = extract_document_date(&file_name, &extraction.text);
    let (detected_due_date, detected_due_label) = extract_due_date(&extraction.text);
    let detected_sender = extract_sender(&extraction.text);

    let conn = state.db.lock()?;
    conn.execute(
        "UPDATE documents
         SET extracted_text = ?1,
             needs_ocr = ?2,
             doc_date = COALESCE(doc_date, ?3),
             due_date = COALESCE(due_date, ?4),
             due_label = COALESCE(due_label, ?5),
             sender = COALESCE(sender, ?6),
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?7",
        params![
            &extraction.text,
            if extraction.needs_ocr { 1 } else { 0 },
            &detected_date,
            &detected_due_date,
            &detected_due_label,
            &detected_sender,
            document_id
        ],
    )?;

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

/// Seeds a realistic nested German folder hierarchy + 3 sample documents in Inbox for immediate testing.
pub fn seed_demo_data_core(state: &AppState) -> AppResult<ImportReport> {
    let ensure_folder = |parent: Option<i64>, name: &str, desc: &str| -> AppResult<i64> {
        {
            let conn = state.db.lock()?;
            let existing: Option<i64> = conn
                .query_row(
                    "SELECT id FROM folders
                     WHERE COALESCE(parent_id, -1) = COALESCE(?1, -1) AND lower(name) = lower(?2)",
                    params![parent, name],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                return Ok(id);
            }
        }
        Ok(create_folder_core(state, parent, name, desc)?.id)
    };

    let finanzen = ensure_folder(
        None,
        "Finanzen",
        "Bank, Kontoauszuege, Finanzen, Zahlungen, Ueberweisungen",
    )?;
    let _rechnungen = ensure_folder(
        Some(finanzen),
        "Rechnungen",
        "Stromrechnung, Gas, Wasser, Internet, Stadtwerke, Rechnungen, Quittungen, Abschlag",
    )?;
    let _steuern = ensure_folder(
        Some(finanzen),
        "Steuern",
        "Finanzamt, Steuerbescheid, Einkommensteuer, Lohnsteuerbescheinigung, Elster, Steuernummer",
    )?;
    let vertraege = ensure_folder(
        None,
        "Vertraege",
        "Vertrag, Vereinbarung, Kuendigung, Laufzeit",
    )?;
    let _versicherungen = ensure_folder(
        Some(vertraege),
        "Versicherungen",
        "Haftpflicht, Hausrat, KFZ, Krankenkasse, Police, Versicherungsschein, Beitrag",
    )?;
    let _wohnen = ensure_folder(
        Some(vertraege),
        "Wohnen",
        "Mietvertrag, Nebenkostenabrechnung, Hausverwaltung, Kaution, Wohnung",
    )?;

    let samples: &[(&str, &str)] = &[
        (
            "Stadtwerke_Stromrechnung_2026-03.txt",
            "Absender: Stadtwerke Musterstadt GmbH\nDatum: 14.03.2026\nRechnungsnummer: SW-2026-88412\n\nSehr geehrte Kundin, sehr geehrter Kunde,\n\nanbei erhalten Sie Ihre Stromrechnung fuer den Abrechnungszeitraum 01.01.2026 bis 28.02.2026.\nVerbrauch: 412 kWh\nGesamtbetrag: 148,90 EUR\nDer neue monatliche Abschlag betraegt ab April 75,00 EUR.\n",
        ),
        (
            "Finanzamt_Einkommensteuerbescheid_2025.md",
            "# Bescheid fuer 2025 ueber Einkommensteuer\n\nAbsender: Finanzamt Berlin Mitte\nDatum: 2026-05-08\nSteuernummer: 12/345/67890\n\nDie festgesetzte Einkommensteuer betraegt 6.420,00 EUR.\nEs ergibt sich eine Erstattung in Hoehe von 485,30 EUR, die auf Ihr angegebenes Konto ueberwiesen wird.\n",
        ),
        (
            "Haftpflicht_Police_Nachtrag_2026.txt",
            "Absender: Allianz Versicherungs-AG\nDatum: 02.02.2026\nVersicherungsschein-Nr.: HP-992014\n\nNachtrag zur Privathaftpflichtversicherung (Police 2026).\nDie Deckungssumme betraegt pauschal 50 Mio. EUR fuer Personen-, Sach- und Vermoegensschaeden.\nJahresbeitrag inkl. Versicherungssteuer: 64,20 EUR.\n",
        ),
    ];

    let mut combined = ImportReport {
        imported: Vec::new(),
        duplicates: Vec::new(),
        ignored_images: Vec::new(),
        unsupported: Vec::new(),
        errors: Vec::new(),
    };

    for (name, content) in samples {
        let part = import_bytes_core(state, name, content.as_bytes(), None)?;
        combined.imported.extend(part.imported);
        combined.duplicates.extend(part.duplicates);
        combined.ignored_images.extend(part.ignored_images);
        combined.unsupported.extend(part.unsupported);
        combined.errors.extend(part.errors);
    }

    Ok(combined)
}
