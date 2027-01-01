use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use chrono::{Duration, Local, NaiveDate};
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use regex::Regex;
use rusqlite::{params, OptionalExtension};
use tauri::State;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::classifier::validate_iso_date;
use crate::commands::tags::fetch_tags_for_document;
use crate::commands::{fetch_document_detail, fetch_document_summary};
use crate::error::{AppError, AppResult};
use crate::models::{
    ContractOverview, DeadlineAlertItem, DeadlineCheckReport, DocumentDetail, DocumentSummary,
    GiroCodePayload, TaxExportReport,
};
use crate::state::AppState;

#[derive(Debug, Clone, Default)]
pub struct ExtractedFinanceContract {
    pub invoice_amount: Option<f64>,
    pub invoice_vat_amount: Option<f64>,
    pub invoice_iban: Option<String>,
    pub invoice_bic: Option<String>,
    pub invoice_recipient: Option<String>,
    pub invoice_reference: Option<String>,
    pub invoice_number: Option<String>,
    pub payment_status: String,
    pub is_contract: bool,
    pub contract_start: Option<String>,
    pub contract_end: Option<String>,
    pub notice_period_days: Option<i64>,
    pub auto_renewal_months: Option<i64>,
    pub cancel_by_date: Option<String>,
    pub contract_monthly_cost: Option<f64>,
}

// =========================================================================
// Tauri Commands
// =========================================================================

#[tauri::command]
pub fn generate_girocode(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<GiroCodePayload> {
    generate_girocode_core(&state, document_id)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn update_document_finance(
    state: State<'_, AppState>,
    document_id: i64,
    invoice_amount: Option<f64>,
    invoice_currency: Option<String>,
    invoice_vat_amount: Option<f64>,
    invoice_iban: Option<String>,
    invoice_bic: Option<String>,
    invoice_recipient: Option<String>,
    invoice_reference: Option<String>,
    invoice_number: Option<String>,
    payment_status: Option<String>,
) -> AppResult<DocumentDetail> {
    update_document_finance_core(
        &state,
        document_id,
        invoice_amount,
        invoice_currency.as_deref(),
        invoice_vat_amount,
        invoice_iban.as_deref(),
        invoice_bic.as_deref(),
        invoice_recipient.as_deref(),
        invoice_reference.as_deref(),
        invoice_number.as_deref(),
        payment_status.as_deref(),
    )
}

#[tauri::command]
pub fn set_payment_status(
    state: State<'_, AppState>,
    document_id: i64,
    payment_status: String,
) -> AppResult<DocumentDetail> {
    set_payment_status_core(&state, document_id, &payment_status)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn update_document_contract(
    state: State<'_, AppState>,
    document_id: i64,
    is_contract: bool,
    contract_start: Option<String>,
    contract_end: Option<String>,
    notice_period_days: Option<i64>,
    auto_renewal_months: Option<i64>,
    cancel_by_date: Option<String>,
    contract_monthly_cost: Option<f64>,
) -> AppResult<DocumentDetail> {
    update_document_contract_core(
        &state,
        document_id,
        is_contract,
        contract_start.as_deref(),
        contract_end.as_deref(),
        notice_period_days,
        auto_renewal_months,
        cancel_by_date.as_deref(),
        contract_monthly_cost,
    )
}

#[tauri::command]
pub fn list_contracts(state: State<'_, AppState>) -> AppResult<ContractOverview> {
    list_contracts_core(&state)
}

#[tauri::command]
pub fn check_and_notify_deadlines(
    state: State<'_, AppState>,
    send_notification: Option<bool>,
) -> AppResult<DeadlineCheckReport> {
    check_and_notify_deadlines_core(&state, send_notification.unwrap_or(false))
}

#[tauri::command]
pub fn export_tax_bundle_zip(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
    destination_zip_path: String,
) -> AppResult<TaxExportReport> {
    export_tax_bundle_zip_core(&state, &document_ids, &destination_zip_path)
}

// =========================================================================
// ISO 13616 IBAN MOD-97 Validation & Formatting
// =========================================================================

pub fn normalize_iban(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

pub fn format_iban_groups(iban: &str) -> String {
    let norm = normalize_iban(iban);
    norm.as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Validates an IBAN strictly according to ISO 13616 MOD-97-10.
pub fn validate_iban_mod97(raw: &str) -> Result<String, String> {
    let norm = normalize_iban(raw);
    if norm.len() < 15 || norm.len() > 34 {
        return Err(format!(
            "IBAN-Laenge ungueltig ({} Zeichen, erwartet 15-34).",
            norm.len()
        ));
    }
    let bytes = norm.as_bytes();
    if !bytes[0].is_ascii_uppercase()
        || !bytes[1].is_ascii_uppercase()
        || !bytes[2].is_ascii_digit()
        || !bytes[3].is_ascii_digit()
    {
        return Err("IBAN muss mit 2 Laenderbuchstaben + 2 Pruefziffern beginnen.".to_string());
    }
    if norm.starts_with("DE") && norm.len() != 22 {
        return Err(format!(
            "Deutsche IBAN muss exakt 22 Zeichen haben (gefunden: {}).",
            norm.len()
        ));
    }

    let rearranged = format!("{}{}", &norm[4..], &norm[..4]);
    let mut rem: u32 = 0;
    for ch in rearranged.chars() {
        if let Some(d) = ch.to_digit(10) {
            rem = (rem * 10 + d) % 97;
        } else if ch.is_ascii_uppercase() {
            let val = (ch as u32) - ('A' as u32) + 10;
            rem = (rem * 10 + (val / 10)) % 97;
            rem = (rem * 10 + (val % 10)) % 97;
        } else {
            return Err("IBAN enthaelt ungueltige Zeichen.".to_string());
        }
    }

    if rem == 1 {
        Ok(norm)
    } else {
        Err("IBAN-Pruefziffer (MOD-97) ist ungueltig.".to_string())
    }
}

pub fn compute_cancel_by_date(
    contract_end: Option<&str>,
    notice_period_days: Option<i64>,
) -> Option<String> {
    let end_str = contract_end?.trim();
    let end_date = NaiveDate::parse_from_str(end_str, "%Y-%m-%d").ok()?;
    let days = notice_period_days.unwrap_or(90).max(0);
    let cancel_date = end_date - Duration::days(days);
    Some(cancel_date.format("%Y-%m-%d").to_string())
}

// =========================================================================
// GiroCode (EPC069-12 v002 SEPA Credit Transfer QR)
// =========================================================================

pub fn generate_girocode_core(state: &AppState, document_id: i64) -> AppResult<GiroCodePayload> {
    let (file_name, sender, amount, currency, iban_opt, bic_opt, recipient_opt, ref_opt, inv_no): (
        String,
        Option<String>,
        Option<f64>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT file_name, sender, invoice_amount, invoice_currency, invoice_iban,
                    invoice_bic, invoice_recipient, invoice_reference, invoice_number
             FROM documents
             WHERE id = ?1",
            params![document_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?
    };

    let raw_iban = iban_opt.ok_or_else(|| {
        AppError::Validation(
            "Keine IBAN hinterlegt. Erfasse zuerst eine gueltige IBAN fuer den GiroCode."
                .to_string(),
        )
    })?;

    let valid_iban = validate_iban_mod97(&raw_iban).map_err(AppError::Validation)?;
    let curr = currency
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("EUR")
        .to_ascii_uppercase();

    let recipient: String = recipient_opt
        .or(sender)
        .unwrap_or_else(|| "Empfaenger".to_string())
        .replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(70)
        .collect();

    let bic = bic_opt
        .map(|s| normalize_iban(&s))
        .filter(|s| s.len() == 8 || s.len() == 11);

    let reference: String = ref_opt
        .or_else(|| inv_no.map(|n| format!("Rechnung {n}")))
        .unwrap_or_else(|| {
            file_name
                .trim_end_matches(".pdf")
                .trim_end_matches(".PDF")
                .to_string()
        })
        .replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(140)
        .collect();

    let amount_line = match amount {
        Some(a) if a > 0.0 && a <= 999_999_999.99 => format!("{curr}{a:.2}"),
        _ => String::new(),
    };

    // Official EPC069-12 v002 (GiroCode / SEPA Credit Transfer) payload
    let payload = format!(
        "BCD\n002\n1\nSCT\n{}\n{}\n{}\n{}\n\n\n{}",
        bic.as_deref().unwrap_or(""),
        recipient,
        valid_iban,
        amount_line,
        reference
    );

    let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M)
        .map_err(|e| AppError::Internal(format!("QR-Code Erzeugung fehlgeschlagen: {e}")))?;

    let svg_markup = code
        .render::<svg::Color>()
        .min_dimensions(210, 210)
        .quiet_zone(true)
        .dark_color(svg::Color("#111827"))
        .light_color(svg::Color("#ffffff"))
        .build();

    Ok(GiroCodePayload {
        svg: svg_markup,
        payload,
        iban: valid_iban.clone(),
        iban_formatted: format_iban_groups(&valid_iban),
        iban_valid: true,
        bic,
        recipient,
        amount,
        currency: curr,
        reference,
    })
}

// =========================================================================
// Finance & Contract Updates + Contract Overview + macOS Notifications
// =========================================================================

#[allow(clippy::too_many_arguments)]
pub fn update_document_finance_core(
    state: &AppState,
    document_id: i64,
    invoice_amount: Option<f64>,
    invoice_currency: Option<&str>,
    invoice_vat_amount: Option<f64>,
    invoice_iban: Option<&str>,
    invoice_bic: Option<&str>,
    invoice_recipient: Option<&str>,
    invoice_reference: Option<&str>,
    invoice_number: Option<&str>,
    payment_status: Option<&str>,
) -> AppResult<DocumentDetail> {
    let validated_iban = match invoice_iban.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(validate_iban_mod97(raw).map_err(AppError::Validation)?),
        None => None,
    };

    let clean_bic = invoice_bic
        .map(normalize_iban)
        .filter(|s| !s.is_empty());
    if let Some(ref b) = clean_bic {
        if b.len() != 8 && b.len() != 11 {
            return Err(AppError::Validation(
                "BIC muss 8 oder 11 Zeichen lang sein.".to_string(),
            ));
        }
    }

    let clean_currency = invoice_currency
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("EUR")
        .to_ascii_uppercase();
    let clean_recipient = invoice_recipient
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_ref = invoice_reference
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_inv_no = invoice_number
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let status = match payment_status.map(str::trim) {
        Some("paid") => "paid",
        Some("unpaid") => "unpaid",
        Some("none") => "none",
        _ => {
            if invoice_amount.is_some() || validated_iban.is_some() {
                "unpaid"
            } else {
                "none"
            }
        }
    };

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    conn.execute(
        "UPDATE documents
         SET invoice_amount = ?1,
             invoice_currency = ?2,
             invoice_vat_amount = ?3,
             invoice_iban = ?4,
             invoice_bic = ?5,
             invoice_recipient = ?6,
             invoice_reference = ?7,
             invoice_number = ?8,
             payment_status = ?9,
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?10",
        params![
            invoice_amount,
            &clean_currency,
            invoice_vat_amount,
            &validated_iban,
            &clean_bic,
            &clean_recipient,
            &clean_ref,
            &clean_inv_no,
            status,
            document_id
        ],
    )?;

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

pub fn set_payment_status_core(
    state: &AppState,
    document_id: i64,
    payment_status: &str,
) -> AppResult<DocumentDetail> {
    if !matches!(payment_status, "none" | "unpaid" | "paid") {
        return Err(AppError::Validation(
            "Zahlstatus muss 'none', 'unpaid' oder 'paid' sein.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    if payment_status == "paid" {
        conn.execute(
            "UPDATE documents
             SET payment_status = 'paid',
                 action_item = CASE WHEN action_type = 'pay' THEN 'Bezahlt' ELSE action_item END,
                 action_type = CASE WHEN action_type = 'pay' THEN 'archive' ELSE action_type END,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?1",
            params![document_id],
        )?;
    } else {
        conn.execute(
            "UPDATE documents
             SET payment_status = ?1,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2",
            params![payment_status, document_id],
        )?;
    }

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

#[allow(clippy::too_many_arguments)]
pub fn update_document_contract_core(
    state: &AppState,
    document_id: i64,
    is_contract: bool,
    contract_start: Option<&str>,
    contract_end: Option<&str>,
    notice_period_days: Option<i64>,
    auto_renewal_months: Option<i64>,
    cancel_by_date: Option<&str>,
    contract_monthly_cost: Option<f64>,
) -> AppResult<DocumentDetail> {
    let clean_start = contract_start.and_then(validate_iso_date);
    let clean_end = contract_end.and_then(validate_iso_date);
    let clean_cancel = cancel_by_date
        .and_then(validate_iso_date)
        .or_else(|| compute_cancel_by_date(clean_end.as_deref(), notice_period_days));

    let storage = state.storage_snapshot();
    let conn = state.db.lock()?;
    conn.execute(
        "UPDATE documents
         SET is_contract = ?1,
             contract_start = ?2,
             contract_end = ?3,
             notice_period_days = ?4,
             auto_renewal_months = ?5,
             cancel_by_date = ?6,
             contract_monthly_cost = ?7,
             due_date = CASE WHEN ?1 = 1 AND ?6 IS NOT NULL AND due_date IS NULL THEN ?6 ELSE due_date END,
             due_label = CASE WHEN ?1 = 1 AND ?6 IS NOT NULL AND due_date IS NULL THEN 'Kuendigungsfrist' ELSE due_label END,
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?8",
        params![
            if is_contract { 1 } else { 0 },
            &clean_start,
            &clean_end,
            notice_period_days,
            auto_renewal_months,
            &clean_cancel,
            contract_monthly_cost,
            document_id
        ],
    )?;

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

pub fn list_contracts_core(state: &AppState) -> AppResult<ContractOverview> {
    let storage = state.storage_snapshot();
    let unlocked = state.is_secret_unlocked();
    let conn = state.db.lock()?;

    let mut stmt = conn.prepare(if unlocked {
        "SELECT id FROM documents
         WHERE deleted_at IS NULL AND is_contract = 1
         ORDER BY CASE WHEN cancel_by_date IS NULL THEN 1 ELSE 0 END,
                  cancel_by_date ASC,
                  updated_at DESC"
    } else {
        "SELECT id FROM documents
         WHERE deleted_at IS NULL AND is_contract = 1 AND is_encrypted = 0
         ORDER BY CASE WHEN cancel_by_date IS NULL THEN 1 ELSE 0 END,
                  cancel_by_date ASC,
                  updated_at DESC"
    })?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let today = Local::now().date_naive();
    let urgent_cutoff = (today + Duration::days(60)).format("%Y-%m-%d").to_string();

    let mut contracts: Vec<DocumentSummary> = Vec::with_capacity(ids.len());
    let mut total_monthly = 0.0f64;
    let mut urgent_count = 0usize;

    for id in ids {
        if let Some(doc) = fetch_document_summary(&conn, &storage, id)? {
            if let Some(cost) = doc.contract_monthly_cost {
                if cost > 0.0 {
                    total_monthly += cost;
                }
            }
            if let Some(ref cbd) = doc.cancel_by_date {
                if cbd.as_str() <= urgent_cutoff.as_str() {
                    urgent_count += 1;
                }
            }
            contracts.push(doc);
        }
    }

    let total_monthly_cost = (total_monthly * 100.0).round() / 100.0;
    let total_yearly_cost = (total_monthly_cost * 12.0 * 100.0).round() / 100.0;

    Ok(ContractOverview {
        contracts,
        total_monthly_cost,
        total_yearly_cost,
        urgent_count,
    })
}

pub fn check_and_notify_deadlines_core(
    state: &AppState,
    send_notification: bool,
) -> AppResult<DeadlineCheckReport> {
    let today = Local::now().date_naive();
    let contract_limit = (today + Duration::days(45)).format("%Y-%m-%d").to_string();
    let invoice_limit = (today + Duration::days(14)).format("%Y-%m-%d").to_string();

    let mut alerts: Vec<DeadlineAlertItem> = Vec::new();
    {
        let conn = state.db.lock()?;

        // 1. Upcoming contract cancellation deadlines (<= 45 days)
        let mut cstmt = conn.prepare(
            "SELECT id, file_name, cancel_by_date, COALESCE(sender, file_name)
             FROM documents
             WHERE deleted_at IS NULL AND is_contract = 1
               AND cancel_by_date IS NOT NULL AND cancel_by_date <= ?1
             ORDER BY cancel_by_date ASC
             LIMIT 10",
        )?;
        let crows = cstmt
            .query_map(params![&contract_limit], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        for (id, file_name, date_str, who) in crows {
            let days = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")
                .map(|d| (d - today).num_days())
                .unwrap_or(0);
            alerts.push(DeadlineAlertItem {
                document_id: id,
                file_name,
                kind: "contract".to_string(),
                date: date_str,
                days_remaining: days,
                label: format!("Kündigungsfrist: {who}"),
            });
        }

        // 2. Upcoming unpaid invoice deadlines (<= 14 days)
        let mut istmt = conn.prepare(
            "SELECT id, file_name, due_date, COALESCE(sender, file_name), invoice_amount
             FROM documents
             WHERE deleted_at IS NULL AND payment_status = 'unpaid'
               AND due_date IS NOT NULL AND due_date <= ?1
             ORDER BY due_date ASC
             LIMIT 10",
        )?;
        let irows = istmt
            .query_map(params![&invoice_limit], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<f64>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        for (id, file_name, date_str, who, amount) in irows {
            let days = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")
                .map(|d| (d - today).num_days())
                .unwrap_or(0);
            let amt_str = amount
                .map(|a| format!(" ({a:.2} €)"))
                .unwrap_or_default();
            alerts.push(DeadlineAlertItem {
                document_id: id,
                file_name,
                kind: "invoice".to_string(),
                date: date_str,
                days_remaining: days,
                label: format!("Offene Rechnung: {who}{amt_str}"),
            });
        }
    }

    alerts.sort_by_key(|a| a.days_remaining);

    let mut notification_sent = false;
    if send_notification && !alerts.is_empty() {
        let top = &alerts[0];
        let subtitle = if alerts.len() == 1 {
            "1 anstehende Frist".to_string()
        } else {
            format!("{} anstehende Fristen", alerts.len())
        };
        let timing = if top.days_remaining < 0 {
            format!("überfällig seit {} Tagen", -top.days_remaining)
        } else if top.days_remaining == 0 {
            "heute fällig".to_string()
        } else {
            format!("in {} Tagen ({})", top.days_remaining, top.date)
        };
        let body = format!("{} — {}", top.label, timing);
        notification_sent = send_local_macos_notification("DocVault Erinnerung", &subtitle, &body);
    }

    Ok(DeadlineCheckReport {
        alerts,
        notification_sent,
    })
}

fn send_local_macos_notification(title: &str, subtitle: &str, body: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        // Safe argument passing via AppleScript `on run argv` — zero shell interpolation!
        let script = r#"on run argv
            display notification (item 3 of argv) with title (item 1 of argv) subtitle (item 2 of argv)
        end run"#;
        Command::new("/usr/bin/osascript")
            .args(["-e", script, title, subtitle, body])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(target_os = "linux")]
    {
        let full = if subtitle.trim().is_empty() {
            body.to_string()
        } else {
            format!("{subtitle}\n{body}")
        };
        Command::new("notify-send")
            .args([title, &full])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let safe_title = title.replace('\'', "''");
        let safe_body = format!("{subtitle} — {body}").replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $n = New-Object System.Windows.Forms.NotifyIcon; \
             $n.Icon = [System.Drawing.SystemIcons]::Information; \
             $n.Visible = $true; \
             $n.ShowBalloonTip(6000, '{safe_title}', '{safe_body}', [System.Windows.Forms.ToolTipIcon]::Info); \
             Start-Sleep -Milliseconds 300; \
             $n.Dispose()"
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, subtitle, body);
        false
    }
}

// =========================================================================
// Steuer-Export: ZIP with all documents + UTF-8 BOM Excel/DATEV CSV Summary
// =========================================================================

pub fn export_tax_bundle_zip_core(
    state: &AppState,
    document_ids: &[i64],
    destination_zip_path: &str,
) -> AppResult<TaxExportReport> {
    if document_ids.is_empty() {
        return Err(AppError::Validation(
            "Keine Dokumente fuer den Steuer-Export ausgewaehlt.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();

    struct TaxRow {
        entry_name: String,
        disk_path: PathBuf,
        is_encrypted: bool,
        doc_date: String,
        invoice_number: String,
        sender: String,
        recipient: String,
        amount: Option<f64>,
        vat: Option<f64>,
        payment_status: String,
        due_date: String,
        iban: String,
        reference: String,
        asn: String,
        folder_rel: String,
        tags: String,
        file_name: String,
    }

    let unlocked = state.is_secret_unlocked();
    let rows: Vec<TaxRow> = {
        let conn = state.db.lock()?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();

        for &doc_id in document_ids {
            if !seen.insert(doc_id) {
                continue;
            }
            let fetched = conn
                .query_row(
                    "SELECT d.file_name, d.disk_path, f.disk_path,
                            COALESCE(d.doc_date, substr(d.created_at, 1, 10)),
                            COALESCE(d.invoice_number, ''),
                            COALESCE(d.sender, ''),
                            COALESCE(d.invoice_recipient, ''),
                            d.invoice_amount,
                            d.invoice_vat_amount,
                            d.payment_status,
                            COALESCE(d.due_date, ''),
                            COALESCE(d.invoice_iban, ''),
                            COALESCE(d.invoice_reference, ''),
                            d.asn,
                            d.is_encrypted
                     FROM documents d
                     LEFT JOIN folders f ON f.id = d.folder_id
                     WHERE d.id = ?1 AND d.deleted_at IS NULL",
                    params![doc_id],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, String>(5)?,
                            r.get::<_, String>(6)?,
                            r.get::<_, Option<f64>>(7)?,
                            r.get::<_, Option<f64>>(8)?,
                            r.get::<_, String>(9)?,
                            r.get::<_, String>(10)?,
                            r.get::<_, String>(11)?,
                            r.get::<_, String>(12)?,
                            r.get::<_, Option<i64>>(13)?,
                            r.get::<_, i64>(14)? != 0,
                        ))
                    },
                )
                .optional()?;

            if let Some((
                file_name,
                disk_path_str,
                folder_disk_path,
                doc_date,
                invoice_number,
                sender,
                recipient,
                amount,
                vat,
                payment_status,
                due_date,
                iban,
                reference,
                asn,
                is_encrypted,
            )) = fetched
            {
                if is_encrypted && !unlocked {
                    continue;
                }
                let path = PathBuf::from(disk_path_str);
                if storage.ensure_within_vault(&path).is_ok() && path.exists() {
                    let folder_rel = match folder_disk_path {
                        Some(fp) => storage.relative_display_path(std::path::Path::new(&fp)),
                        None => "Posteingang".to_string(),
                    };
                    let tags = fetch_tags_for_document(&conn, doc_id)?
                        .into_iter()
                        .map(|t| t.name)
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push(TaxRow {
                        entry_name: format!("Belege/{folder_rel}/{file_name}"),
                        disk_path: path,
                        is_encrypted,
                        doc_date,
                        invoice_number,
                        sender,
                        recipient,
                        amount,
                        vat,
                        payment_status,
                        due_date,
                        iban: if iban.is_empty() {
                            String::new()
                        } else {
                            format_iban_groups(&iban)
                        },
                        reference,
                        asn: asn.map(|n| format!("ASN-{n:04}")).unwrap_or_default(),
                        folder_rel,
                        tags,
                        file_name,
                    });
                }
            }
        }
        out
    };

    if rows.is_empty() {
        return Err(AppError::NotFound(
            "Keine exportierbaren Dokumente fuer das Steuer-Paket gefunden.".to_string(),
        ));
    }

    let dest = PathBuf::from(destination_zip_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let file = File::create(&dest)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut total_amount = 0.0f64;
    let mut total_vat = 0.0f64;
    let mut total_net = 0.0f64;
    let mut unpaid_count = 0usize;

    // Build UTF-8 BOM semicolon CSV (opens cleanly in German Excel / Numbers / DATEV)
    let mut csv = String::from("\u{FEFF}Datum;Rechnungsnr;Absender;Empfaenger;Brutto (EUR);MwSt (EUR);Netto (EUR);Zahlstatus;Faellig bis;IBAN;Verwendungszweck;ASN;Ordner;Tags;Dateiname\r\n");

    let mut used_names = HashSet::new();
    let mut files_exported = 0usize;

    for row in &rows {
        let mut unique_name = row.entry_name.clone();
        let mut idx = 1usize;
        while !used_names.insert(unique_name.clone()) {
            unique_name = format!("Belege/{idx}_{}", row.file_name);
            idx += 1;
        }
        let bytes = crate::commands::security::read_document_bytes_decrypted(
            state,
            &row.disk_path,
            row.is_encrypted,
        )?;
        zip.start_file(&unique_name, options)
            .map_err(|e| AppError::Internal(format!("ZIP-Fehler: {e}")))?;
        zip.write_all(&bytes)?;
        files_exported += 1;

        if let Some(a) = row.amount {
            total_amount += a;
        }
        if let Some(v) = row.vat {
            total_vat += v;
        }
        let net = match (row.amount, row.vat) {
            (Some(a), Some(v)) if a >= v => {
                let n = a - v;
                total_net += n;
                Some(n)
            }
            _ => None,
        };
        if row.payment_status == "unpaid" {
            unpaid_count += 1;
        }

        let status_de = match row.payment_status.as_str() {
            "paid" => "Bezahlt",
            "unpaid" => "Offen",
            _ => "",
        };

        csv.push_str(&format!(
            "{};{};{};{};{};{};{};{};{};{};{};{};{};{};{}\r\n",
            csv_cell(&row.doc_date),
            csv_cell(&row.invoice_number),
            csv_cell(&row.sender),
            csv_cell(&row.recipient),
            format_de_opt(row.amount),
            format_de_opt(row.vat),
            format_de_opt(net),
            csv_cell(status_de),
            csv_cell(&row.due_date),
            csv_cell(&row.iban),
            csv_cell(&row.reference),
            csv_cell(&row.asn),
            csv_cell(&row.folder_rel),
            csv_cell(&row.tags),
            csv_cell(&row.file_name),
        ));
    }

    csv.push_str(&format!(
        "SUMME;;;;{};{};{};;;;;;;;{} Belege\r\n",
        format_de_amount(total_amount),
        format_de_amount(total_vat),
        format_de_amount(total_net),
        files_exported
    ));

    zip.start_file("Steuer_Summenliste.csv", options)
        .map_err(|e| AppError::Internal(format!("CSV-Fehler im ZIP: {e}")))?;
    zip.write_all(csv.as_bytes())?;

    zip.finish()
        .map_err(|e| AppError::Internal(format!("ZIP konnte nicht abgeschlossen werden: {e}")))?;

    Ok(TaxExportReport {
        files_exported,
        total_amount: (total_amount * 100.0).round() / 100.0,
        total_vat: (total_vat * 100.0).round() / 100.0,
        unpaid_count,
        csv_included: true,
        zip_path: dest.to_string_lossy().to_string(),
    })
}

fn csv_cell(val: &str) -> String {
    let cleaned = val.replace(['\r', '\n'], " ");
    if cleaned.contains(';') || cleaned.contains('"') {
        format!("\"{}\"", cleaned.replace('"', "\"\""))
    } else {
        cleaned
    }
}

fn format_de_amount(val: f64) -> String {
    format!("{:.2}", val).replace('.', ",")
}

fn format_de_opt(val: Option<f64>) -> String {
    val.map(format_de_amount).unwrap_or_default()
}

// =========================================================================
// Deterministic German Invoice & Contract Regex Extractor (Offline Fallback)
// =========================================================================

pub fn extract_finance_and_contract_from_text(
    text: &str,
    file_name: &str,
    sender: Option<&str>,
    _doc_date: Option<&str>,
) -> ExtractedFinanceContract {
    let mut out = ExtractedFinanceContract {
        payment_status: "none".to_string(),
        ..Default::default()
    };

    let lower = format!("{} {}", file_name, text).to_ascii_lowercase();

    // 1. IBAN with strict ISO 13616 MOD-97 verification (horizontal spaces only, never crossing newlines!)
    if let Ok(iban_re) = Regex::new(r"(?i)\b([A-Z]{2}\d{2}(?:[ \t-]?[A-Z0-9]){11,30})\b") {
        for cap in iban_re.captures_iter(text) {
            if let Some(m) = cap.get(1) {
                let raw_match = m.as_str();
                if let Ok(valid) = validate_iban_mod97(raw_match) {
                    out.invoice_iban = Some(valid);
                    break;
                }
                // Handle same-line text immediately after a 22-char German IBAN (e.g. "DE89... BIC: ...")
                let norm = normalize_iban(raw_match);
                if norm.starts_with("DE") && norm.len() > 22 {
                    if let Ok(valid) = validate_iban_mod97(&norm[..22]) {
                        out.invoice_iban = Some(valid);
                        break;
                    }
                }
            }
        }
    }

    // 2. BIC
    if let Ok(bic_re) = Regex::new(r"(?i)\bBIC[:\s]+([A-Z]{6}[A-Z0-9]{2}(?:[A-Z0-9]{3})?)\b") {
        if let Some(cap) = bic_re.captures(text) {
            out.invoice_bic = Some(cap[1].to_ascii_uppercase());
        }
    }

    // 3. Invoice Total Amount
    let amount_patterns = [
        r"(?i)(?:Gesamtbetrag|Rechnungsbetrag|Endbetrag|Zu zahlender Betrag|Zahlbetrag|Bruttobetrag|Gesamtsumme|Summe brutto|Rechnungssumme|Total)[^\d\n]{0,24}(?:EUR|€)?\s*(\d{1,3}(?:\.\d{3})*,\d{2}|\d+[.,]\d{2})\s*(?:EUR|€)?",
        r"(?i)(?:Betrag|Summe|Offener Betrag)[^\d\n]{0,18}(?:EUR|€)?\s*(\d{1,3}(?:\.\d{3})*,\d{2}|\d+[.,]\d{2})\s*(?:EUR|€)",
    ];
    for pat in amount_patterns {
        if let Ok(re) = Regex::new(pat) {
            if let Some(cap) = re.captures(text) {
                if let Some(val) = parse_german_amount(&cap[1]) {
                    out.invoice_amount = Some(val);
                    break;
                }
            }
        }
    }

    // 4. VAT Amount (MwSt. / USt.)
    if let Ok(vat_re) = Regex::new(
        r"(?i)(?:MwSt\.?|USt\.?|Mehrwertsteuer|Umsatzsteuer)(?:\s*\d{1,2}\s*%)?[^\d\n]{0,20}(?:EUR|€)?\s*(\d{1,3}(?:\.\d{3})*,\d{2}|\d+[.,]\d{2})",
    ) {
        if let Some(cap) = vat_re.captures(text) {
            if let Some(val) = parse_german_amount(&cap[1]) {
                if out.invoice_amount.map(|a| val < a).unwrap_or(true) {
                    out.invoice_vat_amount = Some(val);
                }
            }
        }
    }

    // 5. Invoice number & payment reference
    if let Ok(inv_re) = Regex::new(
        r"(?i)(?:Rechnungsnummer|Rechnungs-Nr\.?|Rechnung Nr\.?|Beleg-Nr\.?|Invoice\s*No\.?)[:\s#]+([A-Z0-9][A-Z0-9/_-]{2,30})",
    ) {
        if let Some(cap) = inv_re.captures(text) {
            out.invoice_number = Some(cap[1].trim().to_string());
        }
    }

    if let Ok(ref_re) = Regex::new(
        r"(?i)(?:Verwendungszweck|Zahlungsreferenz|Referenz)[:\s]+([^\n]{3,80})",
    ) {
        if let Some(cap) = ref_re.captures(text) {
            out.invoice_reference = Some(cap[1].trim().to_string());
        }
    } else if let Some(ref inv_no) = out.invoice_number {
        out.invoice_reference = Some(format!("Rechnung {inv_no}"));
    }

    if out.invoice_reference.is_none() {
        if let Some(ref inv_no) = out.invoice_number {
            out.invoice_reference = Some(format!("Rechnung {inv_no}"));
        }
    }

    if out.invoice_iban.is_some() || out.invoice_amount.is_some() {
        out.invoice_recipient = sender.map(str::to_string);
        let looks_paid = lower.contains("bereits bezahlt")
            || lower.contains("vielen dank für ihre zahlung")
            || lower.contains("wird per lastschrift eingezogen")
            || lower.contains("bar bezahlt")
            || lower.contains("quittung");
        let looks_invoice = lower.contains("rechnung")
            || lower.contains("mahnung")
            || lower.contains("zahlbar bis")
            || lower.contains("überweisen")
            || lower.contains("ueberweisen")
            || out.invoice_iban.is_some();
        if looks_paid {
            out.payment_status = "paid".to_string();
        } else if looks_invoice {
            out.payment_status = "unpaid".to_string();
        }
    }

    // 6. Contract & Cancellation Period Detection
    let contract_signals = [
        "kündigungsfrist",
        "kuendigungsfrist",
        "mindestvertragslaufzeit",
        "mindestlaufzeit",
        "vertragsende",
        "vertragsbeginn",
        "mietvertrag",
        "arbeitsvertrag",
        "mobilfunkvertrag",
        "internetvertrag",
        "stromvertrag",
        "versicherungsschein",
        "verlängert sich automatisch",
        "verlaengert sich automatisch",
        "mitgliedschaft",
    ];
    let hit_signals = contract_signals
        .iter()
        .filter(|kw| lower.contains(*kw))
        .count();

    if hit_signals >= 1 || lower.contains("vertrag") && (lower.contains("laufzeit") || lower.contains("kündig") || lower.contains("kuendig")) {
        out.is_contract = true;

        // Notice period (e.g. "Kündigungsfrist: 3 Monate", "4 Wochen", "30 Tage")
        if let Ok(notice_re) = Regex::new(
            r"(?i)(?:kündigungsfrist|kuendigungsfrist|frist\s+von)[^\d\n]{0,24}(\d{1,3})\s*(monat|woche|tag)",
        ) {
            if let Some(cap) = notice_re.captures(text) {
                if let Ok(n) = cap[1].parse::<i64>() {
                    let unit = cap[2].to_ascii_lowercase();
                    out.notice_period_days = Some(if unit.starts_with("monat") {
                        n * 30
                    } else if unit.starts_with("woche") {
                        n * 7
                    } else {
                        n
                    });
                }
            }
        }

        // Auto-renewal period
        if let Ok(renew_re) = Regex::new(
            r"(?i)(?:verlängert|verlaengert)\s+sich[^\d\n]{0,36}(\d{1,2})\s*(monat|jahr)",
        ) {
            if let Some(cap) = renew_re.captures(text) {
                if let Ok(n) = cap[1].parse::<i64>() {
                    let unit = cap[2].to_ascii_lowercase();
                    out.auto_renewal_months = Some(if unit.starts_with("jahr") {
                        n * 12
                    } else {
                        n
                    });
                }
            }
        }

        // Contract start / end dates
        out.contract_start = extract_labeled_date(
            text,
            r"(?i)(?:Vertragsbeginn|Beginn der Laufzeit|Vertrag beginnt am|Laufzeit ab)",
        );
        out.contract_end = extract_labeled_date(
            text,
            r"(?i)(?:Vertragsende|Mindestlaufzeit bis|Laufzeit bis|Vertrag endet am|Erstlaufzeit bis)",
        );

        // Monthly cost
        if let Ok(cost_re) = Regex::new(
            r"(?i)(?:monatlich|pro Monat|Monatsbeitrag|Grundpreis|mtl\.?)[^\d\n]{0,20}(?:EUR|€)?\s*(\d{1,3}(?:\.\d{3})*,\d{2}|\d+[.,]\d{2})\s*(?:EUR|€)?",
        ) {
            if let Some(cap) = cost_re.captures(text) {
                out.contract_monthly_cost = parse_german_amount(&cap[1]);
            }
        }

        out.cancel_by_date = compute_cancel_by_date(
            out.contract_end.as_deref(),
            out.notice_period_days,
        );
    }

    out
}

pub fn parse_german_amount(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = if trimmed.contains(',') {
        // German format: 1.234,56 -> 1234.56
        trimmed.replace('.', "").replace(',', ".")
    } else {
        trimmed.to_string()
    };
    normalized
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0 && *v < 100_000_000.0)
        .map(|v| (v * 100.0).round() / 100.0)
}

fn extract_labeled_date(text: &str, label_pattern: &str) -> Option<String> {
    let full = format!(
        r"{label_pattern}[^\d\n]{{0,24}}(\d{{2}}\.\d{{2}}\.(?:19|20)\d{{2}}|(?:19|20)\d{{2}}-\d{{2}}-\d{{2}})"
    );
    let re = Regex::new(&full).ok()?;
    let cap = re.captures(text)?;
    let raw = &cap[1];
    if raw.contains('.') {
        let parts: Vec<&str> = raw.split('.').collect();
        if parts.len() == 3 {
            let iso = format!("{}-{}-{}", parts[2], parts[1], parts[0]);
            return validate_iso_date(&iso);
        }
    }
    validate_iso_date(raw)
}
