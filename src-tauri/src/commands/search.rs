use rusqlite::types::Value;
use tauri::State;

use crate::commands::fetch_document_summary;
use crate::error::AppResult;
use crate::models::SearchResultItem;
use crate::state::AppState;

#[tauri::command]
pub fn search_documents(
    state: State<'_, AppState>,
    query: String,
    folder_id: Option<i64>,
    inbox_only: Option<bool>,
    due_only: Option<bool>,
    tag_id: Option<i64>,
    status_filter: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    sender_filter: Option<String>,
) -> AppResult<Vec<SearchResultItem>> {
    search_documents_filtered_core(
        &state,
        &query,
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

pub fn search_documents_core(
    state: &AppState,
    raw_query: &str,
    folder_id: Option<i64>,
    inbox_only: bool,
    status_filter: Option<&str>,
) -> AppResult<Vec<SearchResultItem>> {
    search_documents_filtered_core(
        state,
        raw_query,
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
pub fn search_documents_filtered_core(
    state: &AppState,
    raw_query: &str,
    folder_id: Option<i64>,
    inbox_only: bool,
    due_only: bool,
    tag_id: Option<i64>,
    status_filter: Option<&str>,
    date_from: Option<&str>,
    date_to: Option<&str>,
    sender_filter: Option<&str>,
) -> AppResult<Vec<SearchResultItem>> {
    let fts_query = match build_safe_fts5_query(raw_query) {
        Some(q) => q,
        None => return Ok(Vec::new()),
    };

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    // Direct ASN lookup support (e.g. "ASN-0001", "asn-1", "asn:12")
    let trimmed = raw_query.trim();
    if let Some(asn_num) = parse_asn_query(trimmed) {
        let secret_cond = if state.is_secret_unlocked() {
            ""
        } else {
            " AND is_encrypted = 0"
        };
        let doc_id_opt: Option<i64> = conn
            .query_row(
                &format!("SELECT id FROM documents WHERE asn = ?1 AND deleted_at IS NULL{secret_cond}"),
                rusqlite::params![asn_num],
                |r| r.get(0),
            )
            .ok();
        if let Some(doc_id) = doc_id_opt {
            if let Some(document) = fetch_document_summary(&conn, &storage, doc_id)? {
                return Ok(vec![SearchResultItem {
                    document,
                    snippet: format!("[[ASN-{asn_num:04}]] Archiv-Seriennummer Treffer"),
                    rank: -100.0,
                }]);
            }
        }
    }

    let mut sql = String::from(
        "SELECT d.id,
                bm25(documents_fts, 4.0, 2.5, 1.0) AS rank,
                snippet(documents_fts, -1, '[[', ']]', ' ... ', 20) AS snippet
         FROM documents_fts
         INNER JOIN documents d ON d.id = documents_fts.rowid
         WHERE documents_fts MATCH ? AND d.deleted_at IS NULL",
    );
    if !state.is_secret_unlocked() {
        sql.push_str(" AND d.is_encrypted = 0");
    }
    let mut param_values: Vec<Value> = vec![Value::Text(fts_query)];

    if inbox_only {
        sql.push_str(" AND (d.folder_id IS NULL OR d.status IN ('inbox', 'suggested'))");
    } else if due_only {
        sql.push_str(" AND d.due_date IS NOT NULL");
    } else if let Some(tid) = tag_id {
        sql.push_str(
            " AND EXISTS(SELECT 1 FROM document_tags dt WHERE dt.document_id = d.id AND dt.tag_id = ?)",
        );
        param_values.push(Value::Integer(tid));
    } else if let Some(fid) = folder_id {
        sql.push_str(
            " AND d.folder_id IN (
                WITH RECURSIVE sub(id) AS (
                    SELECT id FROM folders WHERE id = ?
                    UNION ALL
                    SELECT f.id FROM folders f INNER JOIN sub s ON f.parent_id = s.id
                )
                SELECT id FROM sub
              )",
        );
        param_values.push(Value::Integer(fid));
    }

    if let Some(status) = status_filter {
        if matches!(status, "inbox" | "suggested" | "filed") {
            sql.push_str(" AND d.status = ?");
            param_values.push(Value::Text(status.to_string()));
        }
    }

    if let Some(df) = date_from.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND COALESCE(d.doc_date, substr(d.created_at, 1, 10)) >= ?");
        param_values.push(Value::Text(df.to_string()));
    }
    if let Some(dt) = date_to.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND COALESCE(d.doc_date, substr(d.created_at, 1, 10)) <= ?");
        param_values.push(Value::Text(dt.to_string()));
    }
    if let Some(sf) = sender_filter.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND lower(COALESCE(d.sender, '')) LIKE ?");
        param_values.push(Value::Text(format!("%{}%", sf.to_lowercase())));
    }

    sql.push_str(" ORDER BY rank ASC, d.updated_at DESC LIMIT 100");

    let mut stmt = conn.prepare(&sql)?;
    let matches: Vec<(i64, f64, String)> = stmt
        .query_map(rusqlite::params_from_iter(param_values), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut results = Vec::with_capacity(matches.len());
    for (doc_id, rank, snippet) in matches {
        if let Some(document) = fetch_document_summary(&conn, &storage, doc_id)? {
            results.push(SearchResultItem {
                document,
                snippet,
                rank,
            });
        }
    }

    Ok(results)
}

/// Converts free-form user input into a safe FTS5 prefix MATCH expression.
/// Prevents FTS5 operator syntax errors from hyphens, colons, dots, or quotes.
pub fn build_safe_fts5_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .map(str::trim)
        .filter(|tok| !tok.is_empty())
        .take(12)
        .map(|tok| format!("\"{}\"*", tok.replace('"', "")))
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

fn parse_asn_query(raw: &str) -> Option<i64> {
    let lower = raw.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("asn-")
        .or_else(|| lower.strip_prefix("asn:"))
        .or_else(|| lower.strip_prefix("asn "))
        .or_else(|| lower.strip_prefix("asn"))?;
    let digits = rest.trim();
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        digits.parse::<i64>().ok().filter(|&n| n >= 1)
    } else {
        None
    }
}
