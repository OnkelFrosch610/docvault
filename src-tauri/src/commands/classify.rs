use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use rusqlite::{params, OptionalExtension};
use tauri::State;

use crate::classifier::{
    ask_document_local, check_ollama_status, classify_document_local, validate_local_ollama_url,
    FilingExample, FolderContext,
};
use crate::commands::documents::{move_document_internal, SuggestionResolution};
use crate::commands::finance::compute_cancel_by_date;
use crate::commands::fetch_latest_suggestion;
use crate::commands::tags::fetch_tags_for_document;
use crate::error::{AppError, AppResult};
use crate::models::{
    AiSettings, AiStatus, AiSuggestion, BatchApplyResult, BatchClassifyResult,
    BatchOperationFailure, BatchSuggestionDecision, DocumentQaResponse, DocumentSummary,
};
use crate::state::AppState;

#[tauri::command]
pub async fn check_ai_status(state: State<'_, AppState>) -> AppResult<AiStatus> {
    let settings = state.db.load_ai_settings()?;
    Ok(check_ollama_status(&state.http_client, &settings).await)
}

#[tauri::command]
pub async fn start_local_ollama(state: State<'_, AppState>) -> AppResult<AiStatus> {
    let settings = state.db.load_ai_settings()?;
    let current = check_ollama_status(&state.http_client, &settings).await;
    if current.ollama_reachable {
        return Ok(current);
    }

    let ollama_bin = find_local_ollama_binary().ok_or_else(|| {
        let install_hint = if cfg!(target_os = "macos") {
            "Ollama wurde lokal nicht gefunden. Installiere es z. B. mit `brew install ollama` oder von ollama.com."
        } else if cfg!(target_os = "windows") {
            "Ollama wurde lokal nicht gefunden. Installiere es kostenlos unter ollama.com/download/windows."
        } else {
            "Ollama wurde lokal nicht gefunden. Installiere es z. B. ueber ollama.com/download/linux."
        };
        AppError::NotFound(install_hint.to_string())
    })?;

    // Start local loopback-only Ollama daemon detached from DocVault
    let mut cmd = Command::new(&ollama_bin);
    cmd.arg("serve")
        .env("OLLAMA_HOST", "127.0.0.1:11434")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd.spawn()
        .map_err(|e| AppError::Ai(format!("Ollama konnte nicht gestartet werden: {e}")))?;

    for _ in 0..16 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let status = check_ollama_status(&state.http_client, &settings).await;
        if status.ollama_reachable {
            return Ok(status);
        }
    }

    Ok(check_ollama_status(&state.http_client, &settings).await)
}

#[tauri::command]
pub async fn stop_local_ollama(state: State<'_, AppState>) -> AppResult<AiStatus> {
    let settings = state.db.load_ai_settings()?;

    #[cfg(target_os = "macos")]
    {
        // Stop Homebrew service if active, otherwise cleanly terminate `ollama serve`
        let _ = Command::new("/opt/homebrew/bin/brew")
            .args(["services", "stop", "ollama"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("pkill")
            .args(["-f", "ollama serve"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/IM", "ollama.exe", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("pkill")
            .args(["-f", "ollama serve"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    tokio::time::sleep(Duration::from_millis(400)).await;
    Ok(check_ollama_status(&state.http_client, &settings).await)
}

fn find_local_ollama_binary() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let candidate = Path::new(&local_app).join("Programs").join("Ollama").join("ollama.exe");
            if candidate.exists() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
        if let Ok(prog_files) = std::env::var("ProgramFiles") {
            let candidate = Path::new(&prog_files).join("Ollama").join("ollama.exe");
            if candidate.exists() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        return Command::new("where")
            .arg("ollama")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .map(|l| l.trim().to_string())
            })
            .filter(|s| !s.is_empty());
    }

    #[cfg(not(target_os = "windows"))]
    {
        for candidate in [
            "/opt/homebrew/bin/ollama",
            "/usr/local/bin/ollama",
            "/usr/bin/ollama",
            "/Applications/Ollama.app/Contents/Resources/ollama",
        ] {
            if Path::new(candidate).exists() {
                return Some(candidate.to_string());
            }
        }
        Command::new("which")
            .arg("ollama")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[tauri::command]
pub async fn update_ai_settings(
    state: State<'_, AppState>,
    ollama_url: String,
    ollama_model: String,
    confidence_threshold: f64,
) -> AppResult<AiStatus> {
    let validated = validate_local_ollama_url(&ollama_url)?;
    let model_trimmed = ollama_model.trim();
    if model_trimmed.is_empty() {
        return Err(AppError::Validation(
            "Modellname darf nicht leer sein (z. B. llama3.2).".to_string(),
        ));
    }

    let settings = AiSettings {
        ollama_url: validated.as_str().trim_end_matches('/').to_string(),
        ollama_model: model_trimmed.to_string(),
        confidence_threshold: confidence_threshold.clamp(0.0, 1.0),
    };

    state.db.save_ai_settings(&settings)?;
    Ok(check_ollama_status(&state.http_client, &settings).await)
}

#[tauri::command]
pub async fn classify_document(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<AiSuggestion> {
    classify_document_core(&state, document_id).await
}

#[tauri::command]
pub async fn classify_inbox(state: State<'_, AppState>) -> AppResult<BatchClassifyResult> {
    classify_inbox_core(&state).await
}

#[tauri::command]
pub async fn classify_documents(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
) -> AppResult<BatchClassifyResult> {
    classify_documents_core(&state, &document_ids).await
}

#[tauri::command]
pub fn decide_suggestion(
    state: State<'_, AppState>,
    suggestion_id: i64,
    decision: String,
    override_folder_id: Option<i64>,
    apply_rename: Option<bool>,
    custom_file_name: Option<String>,
) -> AppResult<DocumentSummary> {
    decide_suggestion_core(
        &state,
        suggestion_id,
        &decision,
        override_folder_id,
        apply_rename.unwrap_or(false),
        custom_file_name.as_deref(),
    )
}

#[tauri::command]
pub fn apply_batch_suggestions(
    state: State<'_, AppState>,
    decisions: Vec<BatchSuggestionDecision>,
) -> AppResult<BatchApplyResult> {
    apply_batch_suggestions_core(&state, &decisions)
}

#[tauri::command]
pub async fn ask_document_ai(
    state: State<'_, AppState>,
    document_id: i64,
    question: String,
) -> AppResult<DocumentQaResponse> {
    let settings = state.db.load_ai_settings()?;
    let (file_name, extracted_text, doc_date, due_date, sender): (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT file_name, extracted_text, doc_date, due_date, sender
             FROM documents WHERE id = ?1",
            params![document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?
    };

    ask_document_local(
        &state.http_client,
        &settings,
        &file_name,
        &extracted_text,
        doc_date.as_deref(),
        due_date.as_deref(),
        sender.as_deref(),
        &question,
    )
    .await
}

pub async fn classify_document_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<AiSuggestion> {
    let settings = state.db.load_ai_settings()?;
    let storage = state.storage_snapshot();

    let (file_name, extracted_text, current_status, folders, examples, existing_tags) = {
        let conn = state.db.lock()?;
        let (file_name, extracted_text, status, doc_sender): (
            String,
            String,
            String,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT file_name, extracted_text, status, sender FROM documents WHERE id = ?1",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;

        let mut fstmt = conn.prepare(
            "SELECT id, name, disk_path, description FROM folders ORDER BY lower(disk_path) ASC",
        )?;
        let folders: Vec<FolderContext> = fstmt
            .query_map([], |row| {
                let disk_path: String = row.get(2)?;
                Ok(FolderContext {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    relative_path: storage.relative_display_path(Path::new(&disk_path)),
                    description: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut tstmt = conn.prepare("SELECT name FROM tags ORDER BY lower(name) ASC")?;
        let existing_tags: Vec<String> = tstmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;

        // Gather up to 4 relevant already-filed documents as few-shot learning examples
        let examples = collect_relevant_filing_examples(
            &conn,
            &storage,
            document_id,
            doc_sender.as_deref(),
            &file_name,
            &extracted_text,
        )?;

        (
            file_name,
            extracted_text,
            status,
            folders,
            examples,
            existing_tags,
        )
    };

    let (output, source) = classify_document_local(
        &state.http_client,
        &settings,
        &file_name,
        &extracted_text,
        &folders,
        &examples,
        &existing_tags,
    )
    .await;

    // Confidence-Gate: never blindly move or overwrite files on disk.
    let conn = state.db.lock()?;

    conn.execute(
        "UPDATE ai_suggestions
         SET decision = 'ignored',
             decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE document_id = ?1 AND decision = 'pending'",
        params![document_id],
    )?;

    let tags_json = if output.suggested_tags.is_empty() {
        None
    } else {
        serde_json::to_string(&output.suggested_tags).ok()
    };

    conn.execute(
        "INSERT INTO ai_suggestions (
            document_id, suggested_folder_id, suggested_file_name,
            suggested_due_date, suggested_due_label, suggested_tags,
            suggested_summary, suggested_action_item, suggested_action_type,
            confidence, doc_date, sender, reasoning, source, decision
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'pending')",
        params![
            document_id,
            output.suggested_folder_id,
            &output.suggested_file_name,
            &output.due_date,
            &output.due_label,
            &tags_json,
            &output.summary,
            &output.action_item,
            &output.action_type,
            output.confidence,
            &output.doc_date,
            &output.sender,
            &output.reasoning,
            source
        ],
    )?;

    // Fill missing document metadata + store AI summary & action badge directly for immediate visibility
    if let Some(ref date) = output.doc_date {
        conn.execute(
            "UPDATE documents SET doc_date = COALESCE(doc_date, ?1) WHERE id = ?2",
            params![date, document_id],
        )?;
    }
    if let Some(ref sender) = output.sender {
        conn.execute(
            "UPDATE documents SET sender = COALESCE(sender, ?1) WHERE id = ?2",
            params![sender, document_id],
        )?;
    }
    if let Some(ref due_date) = output.due_date {
        conn.execute(
            "UPDATE documents
             SET due_date = COALESCE(due_date, ?1),
                 due_label = COALESCE(due_label, ?2)
             WHERE id = ?3",
            params![due_date, &output.due_label, document_id],
        )?;
    }
    if output.summary.is_some() || output.action_item.is_some() {
        conn.execute(
            "UPDATE documents
             SET summary = COALESCE(?1, summary),
                 action_item = COALESCE(?2, action_item),
                 action_type = COALESCE(?3, action_type)
             WHERE id = ?4",
            params![
                &output.summary,
                &output.action_item,
                &output.action_type,
                document_id
            ],
        )?;
    }

    // Persist extracted invoice & contract fields without overwriting manual user edits
    if output.invoice_amount.is_some() || output.invoice_iban.is_some() || output.invoice_number.is_some() {
        let should_mark_unpaid = output.action_type.as_deref() == Some("pay")
            || output.invoice_iban.is_some()
            || output.invoice_amount.is_some();
        conn.execute(
            "UPDATE documents
             SET invoice_amount = COALESCE(invoice_amount, ?1),
                 invoice_vat_amount = COALESCE(invoice_vat_amount, ?2),
                 invoice_iban = COALESCE(invoice_iban, ?3),
                 invoice_bic = COALESCE(invoice_bic, ?4),
                 invoice_recipient = COALESCE(invoice_recipient, ?5),
                 invoice_reference = COALESCE(invoice_reference, ?6),
                 invoice_number = COALESCE(invoice_number, ?7),
                 payment_status = CASE WHEN payment_status = 'none' AND ?8 = 1 THEN 'unpaid' ELSE payment_status END
             WHERE id = ?9",
            params![
                output.invoice_amount,
                output.invoice_vat_amount,
                &output.invoice_iban,
                &output.invoice_bic,
                &output.invoice_recipient,
                &output.invoice_reference,
                &output.invoice_number,
                if should_mark_unpaid { 1 } else { 0 },
                document_id
            ],
        )?;
    }

    if output.is_contract.unwrap_or(false) {
        let cancel_by = compute_cancel_by_date(
            output.contract_end.as_deref(),
            output.notice_period_days,
        );
        conn.execute(
            "UPDATE documents
             SET is_contract = 1,
                 contract_start = COALESCE(contract_start, ?1),
                 contract_end = COALESCE(contract_end, ?2),
                 notice_period_days = COALESCE(notice_period_days, ?3),
                 auto_renewal_months = COALESCE(auto_renewal_months, ?4),
                 cancel_by_date = COALESCE(cancel_by_date, ?5),
                 contract_monthly_cost = COALESCE(contract_monthly_cost, ?6),
                 due_date = COALESCE(due_date, ?5),
                 due_label = COALESCE(due_label, CASE WHEN ?5 IS NOT NULL THEN 'Kuendigungsfrist' ELSE NULL END)
             WHERE id = ?7",
            params![
                &output.contract_start,
                &output.contract_end,
                output.notice_period_days,
                output.auto_renewal_months,
                &cancel_by,
                output.contract_monthly_cost,
                document_id
            ],
        )?;
    }

    if current_status == "inbox" {
        conn.execute(
            "UPDATE documents
             SET status = 'suggested',
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?1",
            params![document_id],
        )?;
    }

    fetch_latest_suggestion(&conn, &storage, document_id, true)?
        .ok_or_else(|| AppError::Internal("KI-Vorschlag konnte nicht geladen werden.".to_string()))
}

fn collect_relevant_filing_examples(
    conn: &rusqlite::Connection,
    storage: &crate::storage::VaultStorage,
    exclude_doc_id: i64,
    sender: Option<&str>,
    file_name: &str,
    extracted_text: &str,
) -> AppResult<Vec<FilingExample>> {
    let mut examples: Vec<FilingExample> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    seen_ids.insert(exclude_doc_id);

    // 1. Exact/similar sender match from previously filed docs
    if let Some(s) = sender.map(str::trim).filter(|s| s.len() >= 3) {
        let pattern = format!("%{}%", s.to_lowercase());
        let mut stmt = conn.prepare(
            "SELECT d.id, d.file_name, d.sender, d.folder_id, f.disk_path
             FROM documents d
             INNER JOIN folders f ON f.id = d.folder_id
             WHERE d.status = 'filed' AND d.deleted_at IS NULL AND d.id != ?1
               AND lower(COALESCE(d.sender, '')) LIKE ?2
             ORDER BY d.updated_at DESC
             LIMIT 3",
        )?;
        let rows = stmt
            .query_map(params![exclude_doc_id, pattern], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        for (did, fname, snd, fid, fdisk) in rows {
            if seen_ids.insert(did) {
                let tags = fetch_tags_for_document(conn, did)?
                    .into_iter()
                    .map(|t| t.name)
                    .collect();
                examples.push(FilingExample {
                    file_name: fname,
                    sender: snd,
                    folder_id: fid,
                    folder_path: storage.relative_display_path(Path::new(&fdisk)),
                    tags,
                });
            }
        }
    }

    // 2. FTS5 similarity lookup using distinct keywords from this document
    if examples.len() < 4 {
        let sample = format!("{file_name} {}", extracted_text.chars().take(600).collect::<String>());
        let fts_terms: Vec<String> = sample
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 5)
            .take(6)
            .map(|w| format!("\"{}\"", w.replace('"', "")))
            .collect();

        if !fts_terms.is_empty() {
            let or_query = fts_terms.join(" OR ");
            if let Ok(mut stmt) = conn.prepare(
                "SELECT d.id, d.file_name, d.sender, d.folder_id, f.disk_path
                 FROM documents_fts
                 INNER JOIN documents d ON d.id = documents_fts.rowid
                 INNER JOIN folders f ON f.id = d.folder_id
                 WHERE documents_fts MATCH ?1 AND d.status = 'filed' AND d.deleted_at IS NULL AND d.id != ?2
                 ORDER BY bm25(documents_fts) ASC
                 LIMIT 4",
            ) {
                if let Ok(mapped) = stmt.query_map(params![or_query, exclude_doc_id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                }) {
                    for row in mapped.flatten() {
                        if examples.len() >= 4 {
                            break;
                        }
                        let (did, fname, snd, fid, fdisk) = row;
                        if seen_ids.insert(did) {
                            let tags = fetch_tags_for_document(conn, did)?
                                .into_iter()
                                .map(|t| t.name)
                                .collect();
                            examples.push(FilingExample {
                                file_name: fname,
                                sender: snd,
                                folder_id: fid,
                                folder_path: storage.relative_display_path(Path::new(&fdisk)),
                                tags,
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. Fill remaining slots with most recently filed examples across folders
    if examples.len() < 4 {
        let mut stmt = conn.prepare(
            "SELECT d.id, d.file_name, d.sender, d.folder_id, f.disk_path
             FROM documents d
             INNER JOIN folders f ON f.id = d.folder_id
             WHERE d.status = 'filed' AND d.deleted_at IS NULL AND d.id != ?1
             ORDER BY d.updated_at DESC
             LIMIT 4",
        )?;
        let rows = stmt
            .query_map(params![exclude_doc_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        for (did, fname, snd, fid, fdisk) in rows {
            if examples.len() >= 4 {
                break;
            }
            if seen_ids.insert(did) {
                let tags = fetch_tags_for_document(conn, did)?
                    .into_iter()
                    .map(|t| t.name)
                    .collect();
                examples.push(FilingExample {
                    file_name: fname,
                    sender: snd,
                    folder_id: fid,
                    folder_path: storage.relative_display_path(Path::new(&fdisk)),
                    tags,
                });
            }
        }
    }

    Ok(examples)
}

pub async fn classify_inbox_core(state: &AppState) -> AppResult<BatchClassifyResult> {
    let inbox_doc_ids: Vec<i64> = {
        let conn = state.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id FROM documents WHERE status = 'inbox' AND deleted_at IS NULL ORDER BY created_at ASC, id ASC",
        )?;
        let ids = stmt
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids
    };

    classify_documents_core(state, &inbox_doc_ids).await
}

pub async fn classify_documents_core(
    state: &AppState,
    document_ids: &[i64],
) -> AppResult<BatchClassifyResult> {
    let mut seen = std::collections::HashSet::new();
    let mut unique_ids = Vec::with_capacity(document_ids.len());
    for &id in document_ids {
        if seen.insert(id) {
            unique_ids.push(id);
        }
    }

    let mut suggestions = Vec::with_capacity(unique_ids.len());
    let mut used_source = "fallback".to_string();

    for doc_id in &unique_ids {
        let sug = classify_document_core(state, *doc_id).await?;
        used_source = sug.source.clone();
        suggestions.push(sug);
    }

    Ok(BatchClassifyResult {
        processed: unique_ids.len(),
        suggestions_created: suggestions.len(),
        used_source,
        suggestions,
    })
}

pub fn apply_batch_suggestions_core(
    state: &AppState,
    decisions: &[BatchSuggestionDecision],
) -> AppResult<BatchApplyResult> {
    let mut succeeded = Vec::new();
    let mut failed = Vec::new();

    for item in decisions {
        match decide_suggestion_core(
            state,
            item.suggestion_id,
            &item.decision,
            item.override_folder_id,
            item.apply_rename,
            item.custom_file_name.as_deref(),
        ) {
            Ok(doc) => succeeded.push(doc),
            Err(err) => failed.push(BatchOperationFailure {
                id: item.suggestion_id,
                reason: err.to_string(),
            }),
        }
    }

    Ok(BatchApplyResult { succeeded, failed })
}

pub fn decide_suggestion_core(
    state: &AppState,
    suggestion_id: i64,
    decision: &str,
    override_folder_id: Option<i64>,
    apply_rename: bool,
    custom_file_name: Option<&str>,
) -> AppResult<DocumentSummary> {
    let (
        document_id,
        suggested_folder_id,
        sug_file_name,
        sug_due_date,
        sug_due_label,
        sug_tags,
        sug_doc_date,
        sug_sender,
    ) = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT document_id, suggested_folder_id, suggested_file_name,
                    suggested_due_date, suggested_due_label, suggested_tags,
                    doc_date, sender
             FROM ai_suggestions
             WHERE id = ?1",
            params![suggestion_id],
            |r| {
                let tags_json: Option<String> = r.get(5)?;
                let tags: Vec<String> = tags_json
                    .as_deref()
                    .and_then(|j| serde_json::from_str(j).ok())
                    .unwrap_or_default();
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    tags,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("KI-Vorschlag #{suggestion_id} nicht gefunden.")))?
    };

    let rename_to = if apply_rename {
        custom_file_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or(sug_file_name)
    } else {
        None
    };

    match decision {
        "accepted" => {
            let target_fid = suggested_folder_id.ok_or_else(|| {
                AppError::Validation(
                    "Dieser Vorschlag enthaelt keinen Zielordner. Bitte waehle einen anderen Ordner."
                        .to_string(),
                )
            })?;

            move_document_internal(
                state,
                document_id,
                Some(target_fid),
                Some("filed"),
                Some(SuggestionResolution {
                    suggestion_id,
                    decision: "accepted",
                    apply_doc_date: sug_doc_date,
                    apply_due_date: sug_due_date,
                    apply_due_label: sug_due_label,
                    apply_sender: sug_sender,
                    apply_tags: sug_tags,
                    rename_to,
                }),
            )
        }
        "overridden" => {
            let target_fid = override_folder_id.ok_or_else(|| {
                AppError::Validation(
                    "Bitte waehle einen Zielordner fuer die manuelle Zuordnung.".to_string(),
                )
            })?;

            move_document_internal(
                state,
                document_id,
                Some(target_fid),
                Some("filed"),
                Some(SuggestionResolution {
                    suggestion_id,
                    decision: "overridden",
                    apply_doc_date: sug_doc_date,
                    apply_due_date: sug_due_date,
                    apply_due_label: sug_due_label,
                    apply_sender: sug_sender,
                    apply_tags: sug_tags,
                    rename_to,
                }),
            )
        }
        "ignored" => {
            let storage = state.storage_snapshot();
            let mut conn = state.db.lock()?;
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE ai_suggestions
                 SET decision = 'ignored',
                     decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?1",
                params![suggestion_id],
            )?;
            tx.execute(
                "UPDATE documents
                 SET status = CASE WHEN folder_id IS NULL THEN 'inbox' ELSE 'filed' END,
                     updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?1",
                params![document_id],
            )?;
            tx.commit()?;

            crate::commands::fetch_document_summary(&conn, &storage, document_id)?
                .ok_or_else(|| {
                    AppError::NotFound(format!("Dokument #{document_id} nicht gefunden."))
                })
        }
        other => Err(AppError::Validation(format!(
            "Unbekannte Entscheidung '{other}'. Erlaubt: accepted, overridden, ignored."
        ))),
    }
}
