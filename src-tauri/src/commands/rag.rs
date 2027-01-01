use std::collections::HashMap;
use std::time::Duration;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::classifier::{check_ollama_status, validate_local_ollama_url};
use crate::commands::fetch_document_summary;
use crate::commands::search::search_documents_filtered_core;
use crate::error::{AppError, AppResult};
use crate::models::{
    ArchiveChatResponse, ArchiveChatTurn, ChatSourceDoc, HybridSearchResultItem,
    SemanticIndexReport, SimilarDocumentHit,
};
use crate::state::AppState;
use crate::storage::sha256_bytes;

const LOCAL_FALLBACK_MODEL: &str = "local-semantic-v1";
const LOCAL_FALLBACK_DIMS: usize = 256;

#[derive(Debug, Serialize)]
struct OllamaEmbedRequest {
    model: String,
    input: String,
    keep_alive: String,
}

#[derive(Debug, Deserialize)]
struct OllamaEmbedResponse {
    #[serde(default)]
    embeddings: Vec<Vec<f32>>,
}

#[derive(Debug, Serialize)]
struct OllamaRagChatRequest {
    model: String,
    stream: bool,
    keep_alive: String,
    messages: Vec<OllamaRagMessage>,
    options: OllamaRagOptions,
}

#[derive(Debug, Serialize, Deserialize)]
struct OllamaRagMessage {
    role: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct OllamaRagOptions {
    temperature: f32,
}

#[derive(Debug, Deserialize)]
struct OllamaRagChatResponse {
    message: OllamaRagMessage,
}

// =========================================================================
// Tauri Commands
// =========================================================================

#[tauri::command]
pub async fn rebuild_semantic_index(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> AppResult<SemanticIndexReport> {
    rebuild_semantic_index_core(&state, force.unwrap_or(false)).await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn hybrid_search_documents(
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
) -> AppResult<Vec<HybridSearchResultItem>> {
    hybrid_search_documents_core(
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
    .await
}

#[tauri::command]
pub async fn find_similar_documents(
    state: State<'_, AppState>,
    document_id: i64,
    limit: Option<usize>,
) -> AppResult<Vec<SimilarDocumentHit>> {
    find_similar_documents_core(&state, document_id, limit.unwrap_or(5)).await
}

#[tauri::command]
pub async fn chat_with_archive(
    state: State<'_, AppState>,
    question: String,
    history: Option<Vec<ArchiveChatTurn>>,
    folder_id: Option<i64>,
    tag_id: Option<i64>,
    year: Option<String>,
) -> AppResult<ArchiveChatResponse> {
    chat_with_archive_core(
        &state,
        &question,
        history.as_deref().unwrap_or(&[]),
        folder_id,
        tag_id,
        year.as_deref(),
    )
    .await
}

// =========================================================================
// Embedding Generation (Local Ollama qwen3-embedding:0.6b + Offline Fallback)
// =========================================================================

async fn detect_embedding_model(state: &AppState) -> (String, bool) {
    let configured = state
        .db
        .get_setting_value("embedding_model")
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "qwen3-embedding:0.6b".to_string());

    let settings = match state.db.load_ai_settings() {
        Ok(s) => s,
        Err(_) => return (LOCAL_FALLBACK_MODEL.to_string(), false),
    };
    let status = check_ollama_status(&state.http_client, &settings).await;
    if !status.ollama_reachable {
        return (LOCAL_FALLBACK_MODEL.to_string(), false);
    }

    // Prefer configured embedding model, or auto-pick any installed embedding model
    let preferred_candidates = [
        configured.as_str(),
        "qwen3-embedding:0.6b",
        "qwen3-embedding",
        "nomic-embed-text",
        "mxbai-embed-large",
        "bge-m3",
        "all-minilm",
    ];
    for cand in preferred_candidates {
        let lower_cand = cand.to_ascii_lowercase();
        if let Some(found) = status.available_models.iter().find(|m| {
            let lm = m.to_ascii_lowercase();
            lm == lower_cand || lm.starts_with(&format!("{lower_cand}:"))
        }) {
            return (found.clone(), true);
        }
    }

    (LOCAL_FALLBACK_MODEL.to_string(), false)
}

async fn embed_text_local(
    state: &AppState,
    text: &str,
    embedding_model: &str,
    use_ollama: bool,
) -> (Vec<f32>, String) {
    if use_ollama {
        if let Ok(settings) = state.db.load_ai_settings() {
            if let Ok(base_url) = validate_local_ollama_url(&settings.ollama_url) {
                let url = format!("{}/api/embed", base_url.as_str().trim_end_matches('/'));
                let clipped: String = text.chars().take(4000).collect();
                let req = OllamaEmbedRequest {
                    model: embedding_model.to_string(),
                    input: clipped,
                    keep_alive: "3m".to_string(),
                };
                if let Ok(resp) = state
                    .http_client
                    .post(&url)
                    .timeout(Duration::from_secs(20))
                    .json(&req)
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        if let Ok(parsed) = resp.json::<OllamaEmbedResponse>().await {
                            if let Some(mut vec) = parsed.embeddings.into_iter().next() {
                                if !vec.is_empty() {
                                    l2_normalize(&mut vec);
                                    return (vec, embedding_model.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    (compute_local_hash_vector(text), LOCAL_FALLBACK_MODEL.to_string())
}

/// Deterministic, zero-dependency 256-dim L2-normalized semantic vector using word stems & char trigrams.
/// Provides fast semantic matching & near-duplicate detection even when Ollama is completely offline.
pub fn compute_local_hash_vector(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; LOCAL_FALLBACK_DIMS];
    let normalized = text
        .to_lowercase()
        .replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss");

    for word in normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
    {
        // Whole token with stronger weight
        let h_word = fnv1a_hash(word.as_bytes());
        let idx = (h_word as usize) % LOCAL_FALLBACK_DIMS;
        let sign = if (h_word >> 63) == 0 { 1.0 } else { -1.0 };
        vec[idx] += 2.0 * sign;

        // Character 3-grams capture German compounds (e.g. "Stromrechnung" ~ "Strom" + "Rechnung")
        let bytes = word.as_bytes();
        if bytes.len() >= 3 {
            for win in bytes.windows(3) {
                let h = fnv1a_hash(win);
                let i = (h as usize) % LOCAL_FALLBACK_DIMS;
                let s = if (h >> 63) == 0 { 1.0 } else { -1.0 };
                vec[i] += 0.55 * s;
            }
        }
    }

    l2_normalize(&mut vec);
    vec
}

fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn l2_normalize(v: &mut [f32]) {
    let norm_sq: f32 = v.iter().map(|x| x * x).sum();
    if norm_sq > 1e-12 {
        let inv = norm_sq.sqrt().recip();
        for x in v.iter_mut() {
            *x *= inv;
        }
    }
}

fn encode_f32_le(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for &x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn decode_f32_le(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    (dot as f64).clamp(-1.0, 1.0)
}

fn build_doc_embedding_text(
    file_name: &str,
    sender: Option<&str>,
    doc_date: Option<&str>,
    summary: Option<&str>,
    extracted_text: &str,
) -> String {
    let mut parts = vec![file_name.to_string()];
    if let Some(s) = sender {
        parts.push(format!("Absender: {s}"));
    }
    if let Some(d) = doc_date {
        parts.push(format!("Datum: {d}"));
    }
    if let Some(sum) = summary {
        parts.push(sum.to_string());
    }
    let body: String = extracted_text.chars().take(3200).collect();
    if !body.trim().is_empty() {
        parts.push(body);
    }
    parts.join("\n")
}

// =========================================================================
// Index Builder
// =========================================================================

pub async fn rebuild_semantic_index_core(
    state: &AppState,
    force: bool,
) -> AppResult<SemanticIndexReport> {
    let (model_name, use_ollama) = detect_embedding_model(state).await;

    let docs: Vec<(i64, String, Option<String>, Option<String>, Option<String>, String)> = {
        let conn = state.db.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, file_name, sender, doc_date, summary, extracted_text
             FROM documents
             WHERE deleted_at IS NULL
             ORDER BY id ASC",
        )?;
        let rows = stmt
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
        rows
    };

    let existing_meta: HashMap<i64, (String, String)> = {
        let conn = state.db.lock()?;
        let mut stmt =
            conn.prepare("SELECT document_id, model, content_hash FROM document_embeddings")?;
        let map = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    (r.get::<_, String>(1)?, r.get::<_, String>(2)?),
                ))
            })?
            .filter_map(Result::ok)
            .collect();
        map
    };

    let mut indexed = 0usize;
    let mut skipped = 0usize;
    let mut active_model = model_name.clone();

    for (doc_id, file_name, sender, doc_date, summary, text) in &docs {
        let combined = build_doc_embedding_text(
            file_name,
            sender.as_deref(),
            doc_date.as_deref(),
            summary.as_deref(),
            text,
        );
        let content_hash = sha256_bytes(combined.as_bytes());

        if !force {
            if let Some((existing_model, existing_hash)) = existing_meta.get(doc_id) {
                if existing_model == &model_name && existing_hash == &content_hash {
                    skipped += 1;
                    continue;
                }
            }
        }

        let (vec, used_model) = embed_text_local(state, &combined, &model_name, use_ollama).await;
        active_model = used_model.clone();
        let blob = encode_f32_le(&vec);
        let dims = vec.len() as i64;

        let conn = state.db.lock()?;
        conn.execute(
            "INSERT INTO document_embeddings (document_id, model, content_hash, dims, vector_blob, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
             ON CONFLICT(document_id) DO UPDATE SET
               model = excluded.model,
               content_hash = excluded.content_hash,
               dims = excluded.dims,
               vector_blob = excluded.vector_blob,
               updated_at = excluded.updated_at",
            params![doc_id, &used_model, &content_hash, dims, &blob],
        )?;
        indexed += 1;
    }

    Ok(SemanticIndexReport {
        indexed,
        skipped,
        total_documents: docs.len(),
        model: active_model,
        used_ollama: use_ollama,
    })
}

async fn ensure_embeddings_ready(state: &AppState) -> AppResult<(String, bool)> {
    let (model_name, use_ollama) = detect_embedding_model(state).await;
    let missing_count: i64 = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT COUNT(*) FROM documents d
             WHERE d.deleted_at IS NULL
               AND NOT EXISTS (
                 SELECT 1 FROM document_embeddings e
                 WHERE e.document_id = d.id AND e.model = ?1
               )",
            params![&model_name],
            |r| r.get(0),
        )?
    };
    if missing_count > 0 {
        let _ = rebuild_semantic_index_core(state, false).await?;
    }
    Ok((model_name, use_ollama))
}

// =========================================================================
// Hybrid Search (FTS5 + Local Cosine Embeddings via Reciprocal Rank Fusion)
// =========================================================================

#[allow(clippy::too_many_arguments)]
pub async fn hybrid_search_documents_core(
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
) -> AppResult<Vec<HybridSearchResultItem>> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    // 1. Run exact FTS5 search
    let fts_hits = search_documents_filtered_core(
        state,
        trimmed,
        folder_id,
        inbox_only,
        due_only,
        tag_id,
        status_filter,
        date_from,
        date_to,
        sender_filter,
    )?;

    // 2. Ensure embeddings exist & embed user query
    let (model_name, use_ollama) = ensure_embeddings_ready(state).await?;
    let (query_vec, actual_model) = embed_text_local(state, trimmed, &model_name, use_ollama).await;

    // 3. Score candidate documents via Cosine Similarity
    let storage = state.storage_snapshot();
    let vec_candidates: Vec<(i64, f64, String)> = {
        let conn = state.db.lock()?;
        let mut sql = String::from(
            "SELECT d.id, e.vector_blob, COALESCE(d.summary, substr(d.extracted_text, 1, 180))
             FROM documents d
             INNER JOIN document_embeddings e ON e.document_id = d.id
             WHERE d.deleted_at IS NULL AND e.model = ?",
        );
        if !state.is_secret_unlocked() {
            sql.push_str(" AND d.is_encrypted = 0");
        }
        let mut values: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Text(actual_model.clone())];

        if inbox_only {
            sql.push_str(" AND (d.folder_id IS NULL OR d.status IN ('inbox', 'suggested'))");
        } else if due_only {
            sql.push_str(" AND d.due_date IS NOT NULL");
        } else if let Some(tid) = tag_id {
            sql.push_str(
                " AND EXISTS(SELECT 1 FROM document_tags dt WHERE dt.document_id = d.id AND dt.tag_id = ?)",
            );
            values.push(rusqlite::types::Value::Integer(tid));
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
            values.push(rusqlite::types::Value::Integer(fid));
        }
        if let Some(st) = status_filter {
            if matches!(st, "inbox" | "suggested" | "filed") {
                sql.push_str(" AND d.status = ?");
                values.push(rusqlite::types::Value::Text(st.to_string()));
            }
        }
        if let Some(df) = date_from.map(str::trim).filter(|s| !s.is_empty()) {
            sql.push_str(" AND COALESCE(d.doc_date, substr(d.created_at, 1, 10)) >= ?");
            values.push(rusqlite::types::Value::Text(df.to_string()));
        }
        if let Some(dt) = date_to.map(str::trim).filter(|s| !s.is_empty()) {
            sql.push_str(" AND COALESCE(d.doc_date, substr(d.created_at, 1, 10)) <= ?");
            values.push(rusqlite::types::Value::Text(dt.to_string()));
        }
        if let Some(sf) = sender_filter.map(str::trim).filter(|s| !s.is_empty()) {
            sql.push_str(" AND lower(COALESCE(d.sender, '')) LIKE ?");
            values.push(rusqlite::types::Value::Text(format!("%{}%", sf.to_lowercase())));
        }

        let mut stmt = conn.prepare(&sql)?;
        let rows: Vec<(i64, Vec<u8>, String)> = stmt
            .query_map(rusqlite::params_from_iter(values), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let min_sim = if use_ollama { 0.34 } else { 0.16 };
        let mut scored: Vec<(i64, f64, String)> = rows
            .into_iter()
            .filter_map(|(id, blob, preview)| {
                let doc_vec = decode_f32_le(&blob);
                let sim = cosine_similarity(&query_vec, &doc_vec);
                if sim >= min_sim {
                    Some((id, sim, preview))
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(40);
        scored
    };

    // 4. Reciprocal Rank Fusion (RRF) merging FTS5 & Semantic ranks
    struct FusionAcc {
        fts_rank: Option<usize>,
        vec_rank: Option<usize>,
        similarity: f64,
        snippet: String,
    }
    let mut fusion: HashMap<i64, FusionAcc> = HashMap::new();

    for (idx, hit) in fts_hits.iter().enumerate() {
        fusion.insert(
            hit.document.id,
            FusionAcc {
                fts_rank: Some(idx + 1),
                vec_rank: None,
                similarity: 0.0,
                snippet: hit.snippet.clone(),
            },
        );
    }

    for (idx, (doc_id, sim, preview)) in vec_candidates.iter().enumerate() {
        fusion
            .entry(*doc_id)
            .and_modify(|e| {
                e.vec_rank = Some(idx + 1);
                e.similarity = *sim;
            })
            .or_insert_with(|| FusionAcc {
                fts_rank: None,
                vec_rank: Some(idx + 1),
                similarity: *sim,
                snippet: preview.replace('\n', " ").trim().to_string(),
            });
    }

    let mut ranked: Vec<(i64, f64, f64, String, &'static str)> = fusion
        .into_iter()
        .map(|(doc_id, acc)| {
            let fts_rrf = acc.fts_rank.map(|r| 1.0 / (40.0 + r as f64)).unwrap_or(0.0);
            let vec_rrf = acc.vec_rank.map(|r| 1.0 / (45.0 + r as f64)).unwrap_or(0.0);
            let mode = match (acc.fts_rank, acc.vec_rank) {
                (Some(_), Some(_)) => "hybrid",
                (Some(_), None) => "fts5",
                _ => "semantic",
            };
            (
                doc_id,
                fts_rrf + vec_rrf + acc.similarity * 0.01,
                acc.similarity,
                acc.snippet,
                mode,
            )
        })
        .collect();

    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked.truncate(50);

    let conn = state.db.lock()?;
    let mut results = Vec::with_capacity(ranked.len());
    for (doc_id, score, similarity, snippet, mode) in ranked {
        if let Some(document) = fetch_document_summary(&conn, &storage, doc_id)? {
            results.push(HybridSearchResultItem {
                document,
                snippet,
                score,
                similarity: (similarity * 100.0).round() / 100.0,
                match_mode: mode.to_string(),
            });
        }
    }

    Ok(results)
}

// =========================================================================
// Semantic Duplicates & Related Documents
// =========================================================================

pub async fn find_similar_documents_core(
    state: &AppState,
    document_id: i64,
    limit: usize,
) -> AppResult<Vec<SimilarDocumentHit>> {
    let (model_name, use_ollama) = ensure_embeddings_ready(state).await?;
    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;

    let Some(target_blob): Option<Vec<u8>> = conn
        .query_row(
            "SELECT vector_blob FROM document_embeddings WHERE document_id = ?1 AND model = ?2",
            params![document_id, &model_name],
            |r| r.get(0),
        )
        .optional()?
    else {
        return Ok(Vec::new());
    };

    let target_vec = decode_f32_le(&target_blob);
    let secret_clause = if state.is_secret_unlocked() {
        ""
    } else {
        " AND d.is_encrypted = 0"
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT e.document_id, e.vector_blob
         FROM document_embeddings e
         INNER JOIN documents d ON d.id = e.document_id
         WHERE d.deleted_at IS NULL{secret_clause} AND e.model = ?1 AND e.document_id != ?2"
    ))?;
    let others: Vec<(i64, Vec<u8>)> = stmt
        .query_map(params![&model_name, document_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;

    let min_sim = if use_ollama { 0.52 } else { 0.28 };
    let mut scored: Vec<(i64, f64)> = others
        .into_iter()
        .filter_map(|(id, blob)| {
            let v = decode_f32_le(&blob);
            let sim = cosine_similarity(&target_vec, &v);
            if sim >= min_sim {
                Some((id, sim))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(limit.clamp(1, 12));

    let mut out = Vec::with_capacity(scored.len());
    for (id, sim) in scored {
        if let Some(doc) = fetch_document_summary(&conn, &storage, id)? {
            let hint = if sim >= 0.84 {
                "Mögliches Duplikat / Folgeversion"
            } else if sim >= 0.68 {
                "Sehr ähnlich"
            } else {
                "Verwandtes Dokument"
            };
            out.push(SimilarDocumentHit {
                document: doc,
                similarity: (sim * 100.0).round() / 100.0,
                relation_hint: hint.to_string(),
            });
        }
    }

    Ok(out)
}

// =========================================================================
// „Chat mit meinen Dokumenten“ (Local Archive RAG with Clickable Sources)
// =========================================================================

pub async fn chat_with_archive_core(
    state: &AppState,
    raw_question: &str,
    history: &[ArchiveChatTurn],
    folder_id: Option<i64>,
    tag_id: Option<i64>,
    year: Option<&str>,
) -> AppResult<ArchiveChatResponse> {
    let question = raw_question.trim();
    if question.is_empty() {
        return Err(AppError::Validation("Bitte gib eine Frage an dein Archiv ein.".to_string()));
    }

    let clean_year = year
        .map(str::trim)
        .filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()));
    let date_from = clean_year.map(|y| format!("{y}-01-01"));
    let date_to = clean_year.map(|y| format!("{y}-12-31"));

    // 1. Retrieve relevant documents using Hybrid Search (FTS5 + Embeddings)
    let mut hits = hybrid_search_documents_core(
        state,
        question,
        folder_id,
        false,
        false,
        tag_id,
        None,
        date_from.as_deref(),
        date_to.as_deref(),
        None,
    )
    .await?;

    // If question is broad (e.g. "Welche Rechnungen sind offen?" or "Welche Verträge laufen aus?"),
    // enrich retrieval with structured SQL lookups for invoices & contracts!
    let lower_q = question.to_ascii_lowercase();
    let total_scanned: usize = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT COUNT(*) FROM documents WHERE deleted_at IS NULL",
            [],
            |r| r.get::<_, i64>(0),
        )? as usize
    };

    if hits.len() < 4 {
        let storage = state.storage_snapshot();
        let conn = state.db.lock()?;
        let secret_cond = if state.is_secret_unlocked() {
            ""
        } else {
            " AND is_encrypted = 0"
        };
        let extra_sql = if lower_q.contains("vertrag") || lower_q.contains("kündig") || lower_q.contains("kuendig") {
            format!("SELECT id FROM documents WHERE deleted_at IS NULL{secret_cond} AND is_contract = 1 ORDER BY cancel_by_date ASC LIMIT 8")
        } else if lower_q.contains("unbezahlt") || lower_q.contains("offen") || lower_q.contains("rechnung") || lower_q.contains("gezahlt") || lower_q.contains("ausgegeben") {
            format!("SELECT id FROM documents WHERE deleted_at IS NULL{secret_cond} AND (invoice_amount IS NOT NULL OR payment_status = 'unpaid') ORDER BY doc_date DESC, id DESC LIMIT 8")
        } else {
            format!("SELECT id FROM documents WHERE deleted_at IS NULL{secret_cond} ORDER BY updated_at DESC LIMIT 6")
        };
        let mut stmt = conn.prepare(&extra_sql)?;
        let extra_ids: Vec<i64> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let existing_ids: std::collections::HashSet<i64> =
            hits.iter().map(|h| h.document.id).collect();
        for id in extra_ids {
            if !existing_ids.contains(&id) {
                if let Some(doc) = fetch_document_summary(&conn, &storage, id)? {
                    if let Some(y) = clean_year {
                        let d_year = doc.doc_date.as_deref().unwrap_or(&doc.created_at);
                        if !d_year.starts_with(y) {
                            continue;
                        }
                    }
                    hits.push(HybridSearchResultItem {
                        document: doc,
                        snippet: String::new(),
                        score: 0.01,
                        similarity: 0.0,
                        match_mode: "structured".to_string(),
                    });
                }
            }
        }
    }

    hits.truncate(8);

    // 2. Load full excerpts for top sources & compute exact arithmetic sum if amounts exist
    let mut sources: Vec<ChatSourceDoc> = Vec::with_capacity(hits.len());
    let mut context_blocks: Vec<String> = Vec::with_capacity(hits.len());
    let mut amount_sum = 0.0f64;
    let mut amount_count = 0usize;

    {
        let conn = state.db.lock()?;
        for (idx, hit) in hits.iter().enumerate() {
            let doc = &hit.document;
            let raw_text: String = conn
                .query_row(
                    "SELECT extracted_text FROM documents WHERE id = ?1",
                    params![doc.id],
                    |r| r.get(0),
                )
                .unwrap_or_default();

            if let Some(amt) = doc.invoice_amount {
                amount_sum += amt;
                amount_count += 1;
            }

            let excerpt: String = if !hit.snippet.trim().is_empty() {
                hit.snippet.replace("[[", "").replace("]]", "")
            } else if let Some(ref sum) = doc.summary {
                sum.clone()
            } else {
                raw_text.chars().take(240).collect()
            };

            let prompt_excerpt: String = raw_text.chars().take(1500).collect();
            let amt_label = doc
                .invoice_amount
                .map(|a| format!("{a:.2} EUR ({})", doc.payment_status))
                .unwrap_or_else(|| "-".to_string());
            let contract_label = if doc.is_contract {
                format!(
                    "Vertrag | Ende: {} | Kündigen bis: {} | Mtl.: {}",
                    doc.contract_end.as_deref().unwrap_or("-"),
                    doc.cancel_by_date.as_deref().unwrap_or("-"),
                    doc.contract_monthly_cost
                        .map(|c| format!("{c:.2} EUR"))
                        .unwrap_or_else(|| "-".to_string())
                )
            } else {
                String::new()
            };

            context_blocks.push(format!(
                "[{}] Datei: {}\nOrdner: {} | Datum: {} | Absender: {} | Betrag: {} | Frist: {}\n{}{}\nAuszug:\n{}",
                idx + 1,
                doc.file_name,
                doc.folder_path.as_deref().unwrap_or("Posteingang"),
                doc.doc_date.as_deref().unwrap_or("unbekannt"),
                doc.sender.as_deref().unwrap_or("unbekannt"),
                amt_label,
                doc.due_date.as_deref().unwrap_or("-"),
                if contract_label.is_empty() { String::new() } else { format!("{contract_label}\n") },
                doc.summary.as_deref().map(|s| format!("Zusammenfassung: {s}")).unwrap_or_default(),
                prompt_excerpt
            ));

            sources.push(ChatSourceDoc {
                document_id: doc.id,
                file_name: doc.file_name.clone(),
                folder_path: doc.folder_path.clone(),
                doc_date: doc.doc_date.clone(),
                sender: doc.sender.clone(),
                invoice_amount: doc.invoice_amount,
                asn: doc.asn,
                similarity: hit.similarity,
                excerpt,
            });
        }
    }

    let computed_sum = if amount_count > 0 {
        Some((amount_sum * 100.0).round() / 100.0)
    } else {
        None
    };

    if sources.is_empty() {
        return Ok(ArchiveChatResponse {
            answer: "Ich habe im gewählten Suchbereich leider keine passenden Dokumente gefunden. Versuche allgemeinere Stichwörter oder entferne den Ordner-/Jahresfilter.".to_string(),
            sources: Vec::new(),
            source_mode: "fallback".to_string(),
            model: "local".to_string(),
            total_scanned,
            computed_sum: None,
        });
    }

    // 3. Query local Ollama (gemma3:4b) if available, otherwise return structured offline summary
    let settings = state.db.load_ai_settings()?;
    let status = check_ollama_status(&state.http_client, &settings).await;
    let resolved_model = status
        .available_models
        .iter()
        .find(|m| m.eq_ignore_ascii_case(&settings.ollama_model))
        .or_else(|| {
            status
                .available_models
                .iter()
                .find(|m| m.to_ascii_lowercase().starts_with(&format!("{}:", settings.ollama_model.to_ascii_lowercase())))
        })
        .cloned();

    let Some(model) = (if status.ollama_reachable { resolved_model } else { None }) else {
        let mut lines = vec![
            format!("Lokale Auswertung (Ollama offline — {} passende Dokumente gefunden):", sources.len()),
        ];
        if let Some(sum) = computed_sum {
            lines.push(format!("• Erkannte Gesamtsumme der Treffer: {:.2} €", sum).replace('.', ","));
        }
        for (i, s) in sources.iter().enumerate() {
            let amt = s
                .invoice_amount
                .map(|a| format!(" · {:.2} €", a).replace('.', ","))
                .unwrap_or_default();
            lines.push(format!(
                "• [{}] {} ({}{}{})",
                i + 1,
                s.file_name,
                s.sender.as_deref().unwrap_or("Unbekannt"),
                s.doc_date.as_deref().map(|d| format!(", {d}")).unwrap_or_default(),
                amt
            ));
        }
        lines.push(String::new());
        lines.push("Tipp: Starte Ollama oben rechts, um frei formulierte KI-Antworten mit gemma3:4b zu erhalten.".to_string());
        return Ok(ArchiveChatResponse {
            answer: lines.join("\n"),
            sources,
            source_mode: "fallback".to_string(),
            model: "offline".to_string(),
            total_scanned,
            computed_sum,
        });
    };

    let base_url = validate_local_ollama_url(&settings.ollama_url)?;
    let chat_url = format!("{}/api/chat", base_url.as_str().trim_end_matches('/'));

    let sum_hint = computed_sum
        .map(|s| format!("\nAutomatisch berechnete Summe der erkannten Rechnungsbetraege in den Quellen: {s:.2} EUR."))
        .unwrap_or_default();

    let system_prompt = "Du bist der rein lokale Archiv-Assistent von DocVault. \
Beantworte die Frage des Nutzers präzise, freundlich und übersichtlich auf Deutsch. \
Nutze AUSSCHLIESSLICH die unten gelieferten Dokumente aus dem lokalen Archiv. \
Verweise bei Fakten und Beträgen immer auf die Quelle mit [1], [2], usw. \
Erfinde niemals Dokumente, Beträge oder Daten. Wenn etwas nicht in den Quellen steht, sag es offen.";

    let mut messages = vec![OllamaRagMessage {
        role: "system".to_string(),
        content: system_prompt.to_string(),
    }];

    // Include up to last 4 conversation turns for natural follow-up questions
    for turn in history.iter().rev().take(4).rev() {
        if matches!(turn.role.as_str(), "user" | "assistant") && !turn.content.trim().is_empty() {
            messages.push(OllamaRagMessage {
                role: turn.role.clone(),
                content: turn.content.chars().take(1200).collect(),
            });
        }
    }

    messages.push(OllamaRagMessage {
        role: "user".to_string(),
        content: format!(
            "Gefundene Quellen aus dem lokalen Archiv ({} von {} Dokumenten):{}\n\n{}\n\nFrage:\n{}",
            sources.len(),
            total_scanned,
            sum_hint,
            context_blocks.join("\n\n---\n\n"),
            question
        ),
    });

    let payload = OllamaRagChatRequest {
        model: model.clone(),
        stream: false,
        keep_alive: "3m".to_string(),
        messages,
        options: OllamaRagOptions { temperature: 0.15 },
    };

    let resp = state
        .http_client
        .post(&chat_url)
        .timeout(Duration::from_secs(75))
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Ai(format!("Lokale Ollama-Anfrage fehlgeschlagen: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Ai(format!(
            "Ollama HTTP-Status {}",
            resp.status()
        )));
    }

    let parsed: OllamaRagChatResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Ai(format!("Ollama-Antwort unlesbar: {e}")))?;

    Ok(ArchiveChatResponse {
        answer: parsed.message.content.trim().to_string(),
        sources,
        source_mode: "ollama".to_string(),
        model,
        total_scanned,
        computed_sum,
    })
}
