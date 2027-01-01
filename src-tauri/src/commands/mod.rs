pub mod classify;
pub mod compare;
pub mod documents;
pub mod extras;
pub mod finance;
pub mod folders;
pub mod pdf_tools;
pub mod platform;
pub mod rag;
pub mod rules;
pub mod search;
pub mod security;
pub mod tags;
pub mod vault;
pub mod viewer;
pub mod vision;

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::commands::extras::{fetch_links_for_document, fetch_notes_for_document};
use crate::commands::tags::fetch_tags_for_document;
use crate::error::AppResult;
use crate::models::{AiSuggestion, DocumentDetail, DocumentSummary};
use crate::storage::VaultStorage;

pub fn fetch_latest_suggestion(
    conn: &Connection,
    storage: &VaultStorage,
    document_id: i64,
    pending_only: bool,
) -> AppResult<Option<AiSuggestion>> {
    let sql = if pending_only {
        "SELECT s.id, s.document_id, s.suggested_folder_id, f.disk_path,
                s.suggested_file_name, s.suggested_due_date, s.suggested_due_label, s.suggested_tags,
                s.suggested_summary, s.suggested_action_item, s.suggested_action_type,
                s.confidence, s.doc_date, s.sender, s.reasoning,
                s.source, s.decision, s.created_at, s.decided_at
         FROM ai_suggestions s
         LEFT JOIN folders f ON f.id = s.suggested_folder_id
         WHERE s.document_id = ?1 AND s.decision = 'pending'
         ORDER BY s.id DESC
         LIMIT 1"
    } else {
        "SELECT s.id, s.document_id, s.suggested_folder_id, f.disk_path,
                s.suggested_file_name, s.suggested_due_date, s.suggested_due_label, s.suggested_tags,
                s.suggested_summary, s.suggested_action_item, s.suggested_action_type,
                s.confidence, s.doc_date, s.sender, s.reasoning,
                s.source, s.decision, s.created_at, s.decided_at
         FROM ai_suggestions s
         LEFT JOIN folders f ON f.id = s.suggested_folder_id
         WHERE s.document_id = ?1
         ORDER BY CASE WHEN s.decision = 'pending' THEN 0 ELSE 1 END, s.id DESC
         LIMIT 1"
    };

    let item = conn
        .query_row(sql, params![document_id], |row| {
            let folder_disk_path: Option<String> = row.get(3)?;
            let suggested_folder_path = folder_disk_path
                .as_deref()
                .map(|p| storage.relative_display_path(Path::new(p)));
            let tags_json: Option<String> = row.get(7)?;
            let suggested_tags: Vec<String> = tags_json
                .as_deref()
                .and_then(|j| serde_json::from_str(j).ok())
                .unwrap_or_default();

            Ok(AiSuggestion {
                id: row.get(0)?,
                document_id: row.get(1)?,
                suggested_folder_id: row.get(2)?,
                suggested_folder_path,
                suggested_file_name: row.get(4)?,
                suggested_due_date: row.get(5)?,
                suggested_due_label: row.get(6)?,
                suggested_tags,
                suggested_summary: row.get(8)?,
                suggested_action_item: row.get(9)?,
                suggested_action_type: row.get(10)?,
                confidence: row.get(11)?,
                doc_date: row.get(12)?,
                sender: row.get(13)?,
                reasoning: row.get(14)?,
                source: row.get(15)?,
                decision: row.get(16)?,
                created_at: row.get(17)?,
                decided_at: row.get(18)?,
            })
        })
        .optional()?;

    Ok(item)
}

pub fn fetch_document_summary(
    conn: &Connection,
    storage: &VaultStorage,
    document_id: i64,
) -> AppResult<Option<DocumentSummary>> {
    let row_opt = conn
        .query_row(
            "SELECT d.id, d.folder_id, f.disk_path, d.file_name, d.disk_path,
                    d.mime_type, d.file_size, d.sha256, d.doc_date, d.due_date, d.due_label,
                    d.sender, d.summary, d.action_item, d.action_type, d.asn, d.deleted_at,
                    d.invoice_amount, d.invoice_currency, d.invoice_vat_amount, d.invoice_iban,
                    d.invoice_bic, d.invoice_recipient, d.invoice_reference, d.invoice_number,
                    d.payment_status, d.is_contract, d.contract_start, d.contract_end,
                    d.notice_period_days, d.auto_renewal_months, d.cancel_by_date,
                    d.contract_monthly_cost, d.is_encrypted,
                    d.status, d.needs_ocr, d.created_at, d.updated_at
             FROM documents d
             LEFT JOIN folders f ON f.id = d.folder_id
             WHERE d.id = ?1",
            params![document_id],
            |row| {
                let folder_disk_path: Option<String> = row.get(2)?;
                let folder_path = folder_disk_path
                    .as_deref()
                    .map(|p| storage.relative_display_path(Path::new(p)));
                let is_contract_int: i64 = row.get(26)?;
                let is_encrypted_int: i64 = row.get(33)?;
                let needs_ocr_int: i64 = row.get(35)?;

                Ok(DocumentSummary {
                    id: row.get(0)?,
                    folder_id: row.get(1)?,
                    folder_path,
                    file_name: row.get(3)?,
                    disk_path: row.get(4)?,
                    mime_type: row.get(5)?,
                    file_size: row.get(6)?,
                    sha256: row.get(7)?,
                    doc_date: row.get(8)?,
                    due_date: row.get(9)?,
                    due_label: row.get(10)?,
                    sender: row.get(11)?,
                    summary: row.get(12)?,
                    action_item: row.get(13)?,
                    action_type: row.get(14)?,
                    asn: row.get(15)?,
                    deleted_at: row.get(16)?,
                    invoice_amount: row.get(17)?,
                    invoice_currency: row.get(18)?,
                    invoice_vat_amount: row.get(19)?,
                    invoice_iban: row.get(20)?,
                    invoice_bic: row.get(21)?,
                    invoice_recipient: row.get(22)?,
                    invoice_reference: row.get(23)?,
                    invoice_number: row.get(24)?,
                    payment_status: row.get(25)?,
                    is_contract: is_contract_int != 0,
                    contract_start: row.get(27)?,
                    contract_end: row.get(28)?,
                    notice_period_days: row.get(29)?,
                    auto_renewal_months: row.get(30)?,
                    cancel_by_date: row.get(31)?,
                    contract_monthly_cost: row.get(32)?,
                    is_encrypted: is_encrypted_int != 0,
                    status: row.get(34)?,
                    needs_ocr: needs_ocr_int != 0,
                    tags: Vec::new(),
                    created_at: row.get(36)?,
                    updated_at: row.get(37)?,
                    pending_suggestion: None,
                })
            },
        )
        .optional()?;

    match row_opt {
        Some(mut summary) => {
            summary.tags = fetch_tags_for_document(conn, summary.id)?;
            summary.pending_suggestion =
                fetch_latest_suggestion(conn, storage, summary.id, true)?;
            Ok(Some(summary))
        }
        None => Ok(None),
    }
}

pub fn fetch_document_detail(
    conn: &Connection,
    storage: &VaultStorage,
    document_id: i64,
) -> AppResult<Option<DocumentDetail>> {
    let row_opt = conn
        .query_row(
            "SELECT d.id, d.folder_id, f.disk_path, d.file_name, d.disk_path,
                    d.mime_type, d.file_size, d.sha256, d.extracted_text, d.doc_date,
                    d.due_date, d.due_label, d.sender, d.summary, d.action_item,
                    d.action_type, d.asn, d.deleted_at,
                    d.invoice_amount, d.invoice_currency, d.invoice_vat_amount, d.invoice_iban,
                    d.invoice_bic, d.invoice_recipient, d.invoice_reference, d.invoice_number,
                    d.payment_status, d.is_contract, d.contract_start, d.contract_end,
                    d.notice_period_days, d.auto_renewal_months, d.cancel_by_date,
                    d.contract_monthly_cost, d.is_encrypted,
                    d.status, d.needs_ocr,
                    d.created_at, d.updated_at
             FROM documents d
             LEFT JOIN folders f ON f.id = d.folder_id
             WHERE d.id = ?1",
            params![document_id],
            |row| {
                let folder_disk_path: Option<String> = row.get(2)?;
                let folder_path = folder_disk_path
                    .as_deref()
                    .map(|p| storage.relative_display_path(Path::new(p)));
                let is_contract_int: i64 = row.get(27)?;
                let is_encrypted_int: i64 = row.get(34)?;
                let needs_ocr_int: i64 = row.get(36)?;

                Ok(DocumentDetail {
                    id: row.get(0)?,
                    folder_id: row.get(1)?,
                    folder_path,
                    file_name: row.get(3)?,
                    disk_path: row.get(4)?,
                    mime_type: row.get(5)?,
                    file_size: row.get(6)?,
                    sha256: row.get(7)?,
                    extracted_text: row.get(8)?,
                    doc_date: row.get(9)?,
                    due_date: row.get(10)?,
                    due_label: row.get(11)?,
                    sender: row.get(12)?,
                    summary: row.get(13)?,
                    action_item: row.get(14)?,
                    action_type: row.get(15)?,
                    asn: row.get(16)?,
                    deleted_at: row.get(17)?,
                    invoice_amount: row.get(18)?,
                    invoice_currency: row.get(19)?,
                    invoice_vat_amount: row.get(20)?,
                    invoice_iban: row.get(21)?,
                    invoice_bic: row.get(22)?,
                    invoice_recipient: row.get(23)?,
                    invoice_reference: row.get(24)?,
                    invoice_number: row.get(25)?,
                    payment_status: row.get(26)?,
                    is_contract: is_contract_int != 0,
                    contract_start: row.get(28)?,
                    contract_end: row.get(29)?,
                    notice_period_days: row.get(30)?,
                    auto_renewal_months: row.get(31)?,
                    cancel_by_date: row.get(32)?,
                    contract_monthly_cost: row.get(33)?,
                    is_encrypted: is_encrypted_int != 0,
                    status: row.get(35)?,
                    needs_ocr: needs_ocr_int != 0,
                    tags: Vec::new(),
                    notes: Vec::new(),
                    linked_documents: Vec::new(),
                    created_at: row.get(37)?,
                    updated_at: row.get(38)?,
                    latest_suggestion: None,
                })
            },
        )
        .optional()?;

    match row_opt {
        Some(mut detail) => {
            detail.tags = fetch_tags_for_document(conn, detail.id)?;
            detail.notes = fetch_notes_for_document(conn, detail.id)?;
            detail.linked_documents = fetch_links_for_document(conn, storage, detail.id)?;
            detail.latest_suggestion =
                fetch_latest_suggestion(conn, storage, detail.id, false)?;
            Ok(Some(detail))
        }
        None => Ok(None),
    }
}
