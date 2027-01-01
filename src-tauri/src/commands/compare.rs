use rusqlite::{params, OptionalExtension};
use tauri::State;

use crate::commands::fetch_document_summary;
use crate::commands::security::ensure_document_accessible;
use crate::error::{AppError, AppResult};
use crate::models::{DiffLine, DocumentDiffResult};
use crate::state::AppState;

const MAX_DIFF_LINES: usize = 450;

/// Computes a structured line-by-line text diff & financial delta between two local documents
/// (ideal for Split-View comparison of old vs. new contracts or invoices).
#[tauri::command]
pub fn compare_documents_diff(
    state: State<'_, AppState>,
    left_document_id: i64,
    right_document_id: i64,
) -> AppResult<DocumentDiffResult> {
    compare_documents_diff_core(&state, left_document_id, right_document_id)
}

pub fn compare_documents_diff_core(
    state: &AppState,
    left_id: i64,
    right_id: i64,
) -> AppResult<DocumentDiffResult> {
    ensure_document_accessible(state, left_id)?;
    ensure_document_accessible(state, right_id)?;

    let storage = state.storage_snapshot();
    let (left_doc, left_text, right_doc, right_text) = {
        let conn = state.db.lock()?;
        let left_doc = fetch_document_summary(&conn, &storage, left_id)?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{left_id} nicht gefunden.")))?;
        let right_doc = fetch_document_summary(&conn, &storage, right_id)?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{right_id} nicht gefunden.")))?;

        let lt: String = conn
            .query_row(
                "SELECT extracted_text FROM documents WHERE id = ?1",
                params![left_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();
        let rt: String = conn
            .query_row(
                "SELECT extracted_text FROM documents WHERE id = ?1",
                params![right_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();

        (left_doc, lt, right_doc, rt)
    };

    let left_lines: Vec<String> = left_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(MAX_DIFF_LINES)
        .map(str::to_string)
        .collect();
    let right_lines: Vec<String> = right_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(MAX_DIFF_LINES)
        .map(str::to_string)
        .collect();

    let diff_lines = compute_lcs_diff(&left_lines, &right_lines);

    let mut added = 0usize;
    let mut removed = 0usize;
    let mut unchanged = 0usize;
    for l in &diff_lines {
        match l.kind.as_str() {
            "added" => added += 1,
            "removed" => removed += 1,
            _ => unchanged += 1,
        }
    }

    let denom = left_lines.len().max(right_lines.len()).max(1) as f64;
    let similarity_percent = ((unchanged as f64 / denom) * 100.0).clamp(0.0, 100.0);
    let similarity_percent = (similarity_percent * 10.0).round() / 10.0;

    let amount_delta = match (left_doc.invoice_amount, right_doc.invoice_amount) {
        (Some(a), Some(b)) => Some(((b - a) * 100.0).round() / 100.0),
        _ => None,
    };
    let monthly_cost_delta = match (
        left_doc.contract_monthly_cost,
        right_doc.contract_monthly_cost,
    ) {
        (Some(a), Some(b)) => Some(((b - a) * 100.0).round() / 100.0),
        _ => None,
    };

    Ok(DocumentDiffResult {
        left_document: left_doc,
        right_document: right_doc,
        added_lines: added,
        removed_lines: removed,
        unchanged_lines: unchanged,
        similarity_percent,
        amount_delta,
        monthly_cost_delta,
        lines: diff_lines,
    })
}

fn compute_lcs_diff(a: &[String], b: &[String]) -> Vec<DiffLine> {
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];

    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if a[i] == b[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let mut out = Vec::with_capacity(n + m);
    let mut i = 0;
    let mut j = 0;
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: "same".to_string(),
                left_line: Some(i + 1),
                right_line: Some(j + 1),
                text: a[i].clone(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                kind: "removed".to_string(),
                left_line: Some(i + 1),
                right_line: None,
                text: a[i].clone(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: "added".to_string(),
                left_line: None,
                right_line: Some(j + 1),
                text: b[j].clone(),
            });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine {
            kind: "removed".to_string(),
            left_line: Some(i + 1),
            right_line: None,
            text: a[i].clone(),
        });
        i += 1;
    }
    while j < m {
        out.push(DiffLine {
            kind: "added".to_string(),
            left_line: None,
            right_line: Some(j + 1),
            text: b[j].clone(),
        });
        j += 1;
    }
    out
}
