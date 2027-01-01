use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use tauri::State;

use crate::commands::documents::{move_document_internal, rename_document_core};
use crate::commands::extras::assign_next_asn_core;
use crate::commands::fetch_document_summary;
use crate::error::{AppError, AppResult};
use crate::models::{
    DocumentSummary, RuleAppliedHit, RuleRunReport, SmartRule, SmartRuleInput,
};
use crate::state::AppState;
use crate::storage::VaultStorage;

#[tauri::command]
pub fn list_smart_rules(state: State<'_, AppState>) -> AppResult<Vec<SmartRule>> {
    list_smart_rules_core(&state)
}

#[tauri::command]
pub fn create_smart_rule(
    state: State<'_, AppState>,
    input: SmartRuleInput,
) -> AppResult<SmartRule> {
    create_smart_rule_core(&state, &input)
}

#[tauri::command]
pub fn update_smart_rule(
    state: State<'_, AppState>,
    id: i64,
    input: SmartRuleInput,
) -> AppResult<SmartRule> {
    update_smart_rule_core(&state, id, &input)
}

#[tauri::command]
pub fn delete_smart_rule(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let conn = state.db.lock()?;
    conn.execute("DELETE FROM smart_rules WHERE id = ?1", params![id])?;
    Ok(())
}

#[tauri::command]
pub fn toggle_smart_rule(
    state: State<'_, AppState>,
    id: i64,
    enabled: bool,
) -> AppResult<SmartRule> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    conn.execute(
        "UPDATE smart_rules SET enabled = ?1 WHERE id = ?2",
        params![if enabled { 1 } else { 0 }, id],
    )?;
    fetch_smart_rule_by_id(&conn, &storage, id)?
        .ok_or_else(|| AppError::NotFound(format!("Regel #{id} nicht gefunden.")))
}

#[tauri::command]
pub fn preview_smart_rule(
    state: State<'_, AppState>,
    input: SmartRuleInput,
) -> AppResult<Vec<DocumentSummary>> {
    preview_smart_rule_core(&state, &input)
}

#[tauri::command]
pub fn run_smart_rules_on_inbox(state: State<'_, AppState>) -> AppResult<RuleRunReport> {
    run_smart_rules_on_inbox_core(&state)
}

// =========================================================================
// Core Engine
// =========================================================================

pub fn list_smart_rules_core(state: &AppState) -> AppResult<Vec<SmartRule>> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    fetch_all_smart_rules(&conn, &storage)
}

pub fn create_smart_rule_core(state: &AppState, input: &SmartRuleInput) -> AppResult<SmartRule> {
    validate_rule_input(input)?;
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let mode = normalize_match_mode(input.match_mode.as_deref());
    let tags_json = serde_json::to_string(&input.add_tag_ids.clone().unwrap_or_default())
        .unwrap_or_else(|_| "[]".to_string());

    conn.execute(
        "INSERT INTO smart_rules (
            name, enabled, priority, match_mode,
            match_filename, match_text, match_sender, match_extension,
            target_folder_id, set_sender, add_tag_ids_json, rename_pattern,
            set_action_type, set_action_item, assign_asn
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            input.name.trim(),
            if input.enabled { 1 } else { 0 },
            input.priority.unwrap_or(100),
            mode,
            input.match_filename.as_deref().unwrap_or("").trim(),
            input.match_text.as_deref().unwrap_or("").trim(),
            input.match_sender.as_deref().unwrap_or("").trim(),
            input.match_extension.as_deref().unwrap_or("").trim().trim_start_matches('.').to_ascii_lowercase(),
            input.target_folder_id,
            clean_opt(input.set_sender.as_deref()),
            &tags_json,
            clean_opt(input.rename_pattern.as_deref()),
            clean_opt(input.set_action_type.as_deref()),
            clean_opt(input.set_action_item.as_deref()),
            if input.assign_asn.unwrap_or(false) { 1 } else { 0 }
        ],
    )?;

    let id = conn.last_insert_rowid();
    fetch_smart_rule_by_id(&conn, &storage, id)?
        .ok_or_else(|| AppError::Internal("Smart Rule konnte nicht geladen werden.".to_string()))
}

pub fn update_smart_rule_core(
    state: &AppState,
    id: i64,
    input: &SmartRuleInput,
) -> AppResult<SmartRule> {
    validate_rule_input(input)?;
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let mode = normalize_match_mode(input.match_mode.as_deref());
    let tags_json = serde_json::to_string(&input.add_tag_ids.clone().unwrap_or_default())
        .unwrap_or_else(|_| "[]".to_string());

    let updated = conn.execute(
        "UPDATE smart_rules
         SET name = ?1,
             enabled = ?2,
             priority = ?3,
             match_mode = ?4,
             match_filename = ?5,
             match_text = ?6,
             match_sender = ?7,
             match_extension = ?8,
             target_folder_id = ?9,
             set_sender = ?10,
             add_tag_ids_json = ?11,
             rename_pattern = ?12,
             set_action_type = ?13,
             set_action_item = ?14,
             assign_asn = ?15
         WHERE id = ?16",
        params![
            input.name.trim(),
            if input.enabled { 1 } else { 0 },
            input.priority.unwrap_or(100),
            mode,
            input.match_filename.as_deref().unwrap_or("").trim(),
            input.match_text.as_deref().unwrap_or("").trim(),
            input.match_sender.as_deref().unwrap_or("").trim(),
            input.match_extension.as_deref().unwrap_or("").trim().trim_start_matches('.').to_ascii_lowercase(),
            input.target_folder_id,
            clean_opt(input.set_sender.as_deref()),
            &tags_json,
            clean_opt(input.rename_pattern.as_deref()),
            clean_opt(input.set_action_type.as_deref()),
            clean_opt(input.set_action_item.as_deref()),
            if input.assign_asn.unwrap_or(false) { 1 } else { 0 },
            id
        ],
    )?;

    if updated == 0 {
        return Err(AppError::NotFound(format!("Regel #{id} nicht gefunden.")));
    }

    fetch_smart_rule_by_id(&conn, &storage, id)?
        .ok_or_else(|| AppError::NotFound(format!("Regel #{id} nicht gefunden.")))
}

pub fn preview_smart_rule_core(
    state: &AppState,
    input: &SmartRuleInput,
) -> AppResult<Vec<DocumentSummary>> {
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let temp_rule = SmartRule {
        id: 0,
        name: input.name.clone(),
        enabled: true,
        priority: input.priority.unwrap_or(100),
        match_mode: normalize_match_mode(input.match_mode.as_deref()).to_string(),
        match_filename: input.match_filename.as_deref().unwrap_or("").trim().to_string(),
        match_text: input.match_text.as_deref().unwrap_or("").trim().to_string(),
        match_sender: input.match_sender.as_deref().unwrap_or("").trim().to_string(),
        match_extension: input
            .match_extension
            .as_deref()
            .unwrap_or("")
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase(),
        target_folder_id: input.target_folder_id,
        target_folder_path: None,
        set_sender: clean_opt(input.set_sender.as_deref()),
        add_tag_ids: input.add_tag_ids.clone().unwrap_or_default(),
        rename_pattern: clean_opt(input.rename_pattern.as_deref()),
        set_action_type: clean_opt(input.set_action_type.as_deref()),
        set_action_item: clean_opt(input.set_action_item.as_deref()),
        assign_asn: input.assign_asn.unwrap_or(false),
        times_applied: 0,
        created_at: String::new(),
    };

    let mut stmt = conn.prepare(
        "SELECT id, file_name, extracted_text, COALESCE(sender, '')
         FROM documents
         WHERE deleted_at IS NULL
         ORDER BY updated_at DESC
         LIMIT 500",
    )?;
    let candidates: Vec<(i64, String, String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut matched = Vec::new();
    for (doc_id, file_name, text, sender) in candidates {
        if rule_matches_document(&temp_rule, &file_name, &text, &sender) {
            if let Some(summary) = fetch_document_summary(&conn, &storage, doc_id)? {
                matched.push(summary);
                if matched.len() >= 30 {
                    break;
                }
            }
        }
    }

    Ok(matched)
}

/// Evaluates all enabled rules in priority order on all Inbox / Suggested documents in milliseconds.
pub fn run_smart_rules_on_inbox_core(state: &AppState) -> AppResult<RuleRunReport> {
    let inbox_ids: Vec<i64> = {
        let conn = state.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id FROM documents
             WHERE deleted_at IS NULL AND (folder_id IS NULL OR status IN ('inbox', 'suggested'))
             ORDER BY id ASC",
        )?;
        let ids = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        ids
    };

    let mut hits = Vec::new();
    for doc_id in &inbox_ids {
        if let Some(hit) = apply_smart_rules_to_document_core(state, *doc_id)? {
            hits.push(hit);
        }
    }

    Ok(RuleRunReport {
        evaluated: inbox_ids.len(),
        matched: hits.len(),
        hits,
    })
}

/// Applies the first matching enabled Smart Rule (by priority) to a single document.
/// Instant deterministic execution (< 5 ms), zero LLM calls.
pub fn apply_smart_rules_to_document_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<Option<RuleAppliedHit>> {
    let storage = state.storage_snapshot();
    let (rules, file_name, extracted_text, sender, doc_date) = {
        let conn = state.db.lock()?;
        let rules: Vec<SmartRule> = fetch_all_smart_rules(&conn, &storage)?
            .into_iter()
            .filter(|r| r.enabled)
            .collect();
        if rules.is_empty() {
            return Ok(None);
        }

        let Some((fname, text, snd, ddate)): Option<(String, String, Option<String>, Option<String>)> =
            conn.query_row(
                "SELECT file_name, extracted_text, sender, doc_date
                 FROM documents
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };

        (rules, fname, text, snd, ddate)
    };

    let sender_str = sender.as_deref().unwrap_or("");
    let matched_rule = rules
        .into_iter()
        .find(|rule| rule_matches_document(rule, &file_name, &extracted_text, sender_str));

    let Some(rule) = matched_rule else {
        return Ok(None);
    };

    // 1. Metadata & Tags & Action updates inside DB
    let effective_sender = rule
        .set_sender
        .clone()
        .or_else(|| sender.clone());

    {
        let conn = state.db.lock()?;
        if let Some(ref new_sender) = rule.set_sender {
            conn.execute(
                "UPDATE documents SET sender = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
                params![new_sender, document_id],
            )?;
        }
        if rule.set_action_type.is_some() || rule.set_action_item.is_some() {
            conn.execute(
                "UPDATE documents
                 SET action_type = COALESCE(?1, action_type),
                     action_item = COALESCE(?2, action_item),
                     updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?3",
                params![&rule.set_action_type, &rule.set_action_item, document_id],
            )?;
        }
        for &tag_id in &rule.add_tag_ids {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO document_tags (document_id, tag_id) VALUES (?1, ?2)",
                params![document_id, tag_id],
            );
        }
        conn.execute(
            "UPDATE smart_rules SET times_applied = times_applied + 1 WHERE id = ?1",
            params![rule.id],
        )?;
    }

    // 2. Optional ASN auto-assignment
    if rule.assign_asn {
        let _ = assign_next_asn_core(state, document_id);
    }

    // 3. Optional template rename ({date}, {sender}, {name})
    let mut final_file_name = file_name.clone();
    if let Some(ref pattern) = rule.rename_pattern {
        let rendered = render_rename_pattern(
            pattern,
            &file_name,
            doc_date.as_deref(),
            effective_sender.as_deref(),
        );
        if !rendered.is_empty() && rendered != file_name {
            if let Ok(renamed) = rename_document_core(state, document_id, &rendered) {
                final_file_name = renamed.file_name;
            }
        }
    }

    // 4. Optional safe disk-first move to target folder
    let mut final_folder_path = rule.target_folder_path.clone();
    if let Some(target_fid) = rule.target_folder_id {
        if let Ok(moved) = move_document_internal(state, document_id, Some(target_fid), Some("filed"), None) {
            final_file_name = moved.file_name;
            final_folder_path = moved.folder_path;
        }
    }

    Ok(Some(RuleAppliedHit {
        document_id,
        file_name: final_file_name,
        rule_id: rule.id,
        rule_name: rule.name,
        target_folder_path: final_folder_path,
    }))
}

pub fn rule_matches_document(
    rule: &SmartRule,
    file_name: &str,
    extracted_text: &str,
    sender: &str,
) -> bool {
    let fname_lower = file_name.to_ascii_lowercase();
    let text_lower = extracted_text.to_ascii_lowercase();
    let sender_lower = sender.to_ascii_lowercase();
    let ext_lower = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut checks: Vec<bool> = Vec::new();

    if !rule.match_extension.trim().is_empty() {
        let wanted = rule.match_extension.trim().trim_start_matches('.').to_ascii_lowercase();
        checks.push(ext_lower == wanted);
    }

    if !rule.match_filename.trim().is_empty() {
        let terms: Vec<String> = split_terms(&rule.match_filename);
        if !terms.is_empty() {
            let ok = if rule.match_mode == "any" {
                terms.iter().any(|t| fname_lower.contains(t))
            } else {
                terms.iter().all(|t| fname_lower.contains(t))
            };
            checks.push(ok);
        }
    }

    if !rule.match_sender.trim().is_empty() {
        let terms: Vec<String> = split_terms(&rule.match_sender);
        if !terms.is_empty() {
            let ok = terms
                .iter()
                .any(|t| sender_lower.contains(t) || text_lower.contains(t));
            checks.push(ok);
        }
    }

    if !rule.match_text.trim().is_empty() {
        let terms: Vec<String> = split_terms(&rule.match_text);
        if !terms.is_empty() {
            let ok = if rule.match_mode == "any" {
                terms
                    .iter()
                    .any(|t| text_lower.contains(t) || fname_lower.contains(t))
            } else {
                terms
                    .iter()
                    .all(|t| text_lower.contains(t) || fname_lower.contains(t))
            };
            checks.push(ok);
        }
    }

    if checks.is_empty() {
        return false;
    }

    if rule.match_mode == "any" {
        checks.into_iter().any(|b| b)
    } else {
        checks.into_iter().all(|b| b)
    }
}

fn split_terms(raw: &str) -> Vec<String> {
    raw.split([',', ';'])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn render_rename_pattern(
    pattern: &str,
    original_file_name: &str,
    doc_date: Option<&str>,
    sender: Option<&str>,
) -> String {
    let orig_stem = Path::new(original_file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Dokument");
    let orig_ext = Path::new(original_file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let date_val = doc_date
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());

    let sender_val = sender
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Dokument")
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect::<String>();

    let rendered = pattern
        .trim()
        .replace("{date}", &date_val)
        .replace("{sender}", &sender_val)
        .replace("{name}", orig_stem);

    let cleaned = rendered.trim().trim_matches('_').to_string();
    if cleaned.is_empty() {
        return String::new();
    }
    if !orig_ext.is_empty() && !cleaned.to_ascii_lowercase().ends_with(&format!(".{}", orig_ext.to_ascii_lowercase())) {
        format!("{cleaned}.{orig_ext}")
    } else {
        cleaned
    }
}

fn validate_rule_input(input: &SmartRuleInput) -> AppResult<()> {
    if input.name.trim().is_empty() {
        return Err(AppError::Validation(
            "Regelname darf nicht leer sein.".to_string(),
        ));
    }
    let has_condition = !input.match_filename.as_deref().unwrap_or("").trim().is_empty()
        || !input.match_text.as_deref().unwrap_or("").trim().is_empty()
        || !input.match_sender.as_deref().unwrap_or("").trim().is_empty()
        || !input.match_extension.as_deref().unwrap_or("").trim().is_empty();
    if !has_condition {
        return Err(AppError::Validation(
            "Bitte gib mindestens eine Bedingung an (Dateiname, Text-Stichwort, Absender oder Dateiendung)."
                .to_string(),
        ));
    }
    let has_action = input.target_folder_id.is_some()
        || clean_opt(input.set_sender.as_deref()).is_some()
        || !input.add_tag_ids.as_deref().unwrap_or(&[]).is_empty()
        || clean_opt(input.rename_pattern.as_deref()).is_some()
        || clean_opt(input.set_action_type.as_deref()).is_some()
        || input.assign_asn.unwrap_or(false);
    if !has_action {
        return Err(AppError::Validation(
            "Bitte waehle mindestens eine Aktion (Zielordner, Tag, Umbenennen, Absender, Badge oder ASN)."
                .to_string(),
        ));
    }
    Ok(())
}

fn normalize_match_mode(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim) {
        Some("any") => "any",
        _ => "all",
    }
}

fn clean_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn fetch_all_smart_rules(conn: &Connection, storage: &VaultStorage) -> AppResult<Vec<SmartRule>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.name, r.enabled, r.priority, r.match_mode,
                r.match_filename, r.match_text, r.match_sender, r.match_extension,
                r.target_folder_id, f.disk_path, r.set_sender, r.add_tag_ids_json,
                r.rename_pattern, r.set_action_type, r.set_action_item, r.assign_asn,
                r.times_applied, r.created_at
         FROM smart_rules r
         LEFT JOIN folders f ON f.id = r.target_folder_id
         ORDER BY r.priority ASC, r.id ASC",
    )?;
    let rows = stmt
        .query_map([], |row| map_smart_rule_row(row, storage))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn fetch_smart_rule_by_id(
    conn: &Connection,
    storage: &VaultStorage,
    id: i64,
) -> AppResult<Option<SmartRule>> {
    let item = conn
        .query_row(
            "SELECT r.id, r.name, r.enabled, r.priority, r.match_mode,
                    r.match_filename, r.match_text, r.match_sender, r.match_extension,
                    r.target_folder_id, f.disk_path, r.set_sender, r.add_tag_ids_json,
                    r.rename_pattern, r.set_action_type, r.set_action_item, r.assign_asn,
                    r.times_applied, r.created_at
             FROM smart_rules r
             LEFT JOIN folders f ON f.id = r.target_folder_id
             WHERE r.id = ?1",
            params![id],
            |row| map_smart_rule_row(row, storage),
        )
        .optional()?;
    Ok(item)
}

fn map_smart_rule_row(
    row: &rusqlite::Row<'_>,
    storage: &VaultStorage,
) -> rusqlite::Result<SmartRule> {
    let fdisk: Option<String> = row.get(10)?;
    let target_folder_path = fdisk
        .as_deref()
        .map(|p| storage.relative_display_path(Path::new(p)));
    let tags_json: String = row.get(12)?;
    let add_tag_ids: Vec<i64> = serde_json::from_str(&tags_json).unwrap_or_default();
    let enabled_int: i64 = row.get(2)?;
    let asn_int: i64 = row.get(16)?;

    Ok(SmartRule {
        id: row.get(0)?,
        name: row.get(1)?,
        enabled: enabled_int != 0,
        priority: row.get(3)?,
        match_mode: row.get(4)?,
        match_filename: row.get(5)?,
        match_text: row.get(6)?,
        match_sender: row.get(7)?,
        match_extension: row.get(8)?,
        target_folder_id: row.get(9)?,
        target_folder_path,
        set_sender: row.get(11)?,
        add_tag_ids,
        rename_pattern: row.get(13)?,
        set_action_type: row.get(14)?,
        set_action_item: row.get(15)?,
        assign_asn: asn_int != 0,
        times_applied: row.get(17)?,
        created_at: row.get(18)?,
    })
}
