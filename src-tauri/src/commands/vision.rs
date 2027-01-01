#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
#[cfg(target_os = "macos")]
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::classifier::{check_ollama_status, validate_iso_date, validate_local_ollama_url};
use crate::commands::documents::import_files_core;
use crate::commands::fetch_document_detail;
use crate::commands::finance::{
    compute_cancel_by_date, extract_finance_and_contract_from_text, validate_iban_mod97,
};
use crate::error::{AppError, AppResult};
use crate::models::{DocumentDetail, ImportReport};
use crate::state::AppState;

#[cfg(target_os = "macos")]
extern "C" {
    fn docvault_macos_render_pdf_pages_jpeg(
        utf8_path: *const c_char,
        max_pages: i32,
        max_dim: i32,
        out_base64_lines: *mut *mut c_char,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_image_to_pdf(
        image_path: *const c_char,
        output_pdf_path: *const c_char,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_platform_free(ptr: *mut c_char);
}

#[derive(Debug, Serialize)]
struct OllamaVisionRequest {
    model: String,
    stream: bool,
    format: String,
    keep_alive: String,
    messages: Vec<OllamaVisionMessage>,
    options: OllamaVisionOptions,
}

#[derive(Debug, Serialize)]
struct OllamaVisionMessage {
    role: String,
    content: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<String>,
}

#[derive(Debug, Serialize)]
struct OllamaVisionOptions {
    temperature: f32,
}

#[derive(Debug, Deserialize)]
struct OllamaVisionResponse {
    message: OllamaVisionRespMessage,
}

#[derive(Debug, Deserialize)]
struct OllamaVisionRespMessage {
    content: String,
}

#[derive(Debug, Deserialize)]
struct VisionExtractionJson {
    #[serde(default)]
    transcribed_text: Option<String>,
    #[serde(default)]
    sender: Option<String>,
    #[serde(default)]
    doc_date: Option<String>,
    #[serde(default)]
    due_date: Option<String>,
    #[serde(default)]
    due_label: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    action_item: Option<String>,
    #[serde(default)]
    action_type: Option<String>,
    #[serde(default)]
    invoice_amount: Option<f64>,
    #[serde(default)]
    invoice_vat_amount: Option<f64>,
    #[serde(default)]
    invoice_iban: Option<String>,
    #[serde(default)]
    invoice_bic: Option<String>,
    #[serde(default)]
    invoice_recipient: Option<String>,
    #[serde(default)]
    invoice_reference: Option<String>,
    #[serde(default)]
    invoice_number: Option<String>,
    #[serde(default)]
    is_contract: Option<bool>,
    #[serde(default)]
    contract_end: Option<String>,
    #[serde(default)]
    notice_period_days: Option<i64>,
    #[serde(default)]
    contract_monthly_cost: Option<f64>,
}

/// Explicitly converts user-selected receipt / document photos (.jpg, .png, .heic, .webp, .tiff)
/// into clean local 1-page PDFs and imports them into the vault (leaving default bulk image filtering intact!).
#[tauri::command]
pub fn import_photo_as_pdf(
    state: State<'_, AppState>,
    paths: Vec<String>,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    import_photo_as_pdf_core(&state, &paths, target_folder_id)
}

/// Renders the first 2 pages of a PDF locally and sends them to multimodal local `gemma3:4b` Vision
/// to read complex receipts, tables, scans, IBANs, amounts, dates & handwritten notes.
#[tauri::command]
pub async fn vision_analyze_document(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<DocumentDetail> {
    vision_analyze_document_core(&state, document_id).await
}

pub fn import_photo_as_pdf_core(
    state: &AppState,
    paths: &[String],
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    if paths.is_empty() {
        return Err(AppError::Validation("Keine Bilddateien ausgewaehlt.".to_string()));
    }

    let tmp_dir = std::env::temp_dir().join(format!("docvault_photo_import_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir)?;

    let mut converted_pdfs: Vec<String> = Vec::new();
    for raw in paths {
        let src = Path::new(raw);
        if !src.exists() {
            continue;
        }
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "pdf" {
            converted_pdfs.push(raw.clone());
            continue;
        }

        let stem = src
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Beleg");
        let out_pdf = tmp_dir.join(format!("{stem}.pdf"));

        #[cfg(target_os = "macos")]
        {
            let c_in = CString::new(raw.as_str())
                .map_err(|_| AppError::Validation("Ungueltiger Bildpfad.".to_string()))?;
            let c_out = CString::new(out_pdf.to_string_lossy().as_ref())
                .map_err(|_| AppError::Validation("Ungueltiger Zielpfad.".to_string()))?;
            let mut err_ptr: *mut c_char = std::ptr::null_mut();
            let ok = unsafe {
                docvault_macos_image_to_pdf(c_in.as_ptr(), c_out.as_ptr(), &mut err_ptr)
            };
            if !err_ptr.is_null() {
                let msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
                unsafe { docvault_macos_platform_free(err_ptr) };
                return Err(AppError::Internal(msg));
            }
            if ok == 0 {
                return Err(AppError::Internal(
                    "Foto konnte nicht in PDF konvertiert werden.".to_string(),
                ));
            }
            converted_pdfs.push(out_pdf.to_string_lossy().to_string());
        }

        #[cfg(not(target_os = "macos"))]
        {
            image_to_pdf_pure_rust(src, &out_pdf)?;
            converted_pdfs.push(out_pdf.to_string_lossy().to_string());
        }
    }

    let report = import_files_core(state, &converted_pdfs, target_folder_id)?;
    let _ = std::fs::remove_dir_all(&tmp_dir);
    Ok(report)
}

pub async fn vision_analyze_document_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<DocumentDetail> {
    let storage = state.storage_snapshot();
    let (file_name, disk_path, existing_text): (String, PathBuf, String) = {
        let conn = state.db.lock()?;
        let (fname, dpath, text): (String, String, String) = conn
            .query_row(
                "SELECT file_name, disk_path, extracted_text FROM documents WHERE id = ?1 AND deleted_at IS NULL",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (fname, PathBuf::from(dpath), text)
    };

    if !file_name.to_ascii_lowercase().ends_with(".pdf") {
        return Err(AppError::Validation(
            "Der multimodale Vision-Scan unterstuetzt PDF-Dokumente (Scans, Kassenbons, Tabellen, Rechnungen)."
                .to_string(),
        ));
    }
    storage.ensure_within_vault(&disk_path)?;
    if !disk_path.exists() {
        return Err(AppError::NotFound("PDF-Datei nicht auf der Platte gefunden.".to_string()));
    }

    let settings = state.db.load_ai_settings()?;
    let base_url = validate_local_ollama_url(&settings.ollama_url)?;
    let status = check_ollama_status(&state.http_client, &settings).await;
    if !status.ollama_reachable {
        return Err(AppError::Ai(
            "Lokales Ollama ist offline. Starte Ollama oben rechts, um den Vision-Scan mit gemma3:4b zu nutzen."
                .to_string(),
        ));
    }

    // Prefer gemma3 (multimodal Vision!) or configured model
    let vision_model = status
        .available_models
        .iter()
        .find(|m| m.eq_ignore_ascii_case(&settings.ollama_model) && m.to_ascii_lowercase().contains("gemma3"))
        .or_else(|| {
            status
                .available_models
                .iter()
                .find(|m| m.to_ascii_lowercase().starts_with("gemma3"))
        })
        .or_else(|| {
            status
                .available_models
                .iter()
                .find(|m| m.eq_ignore_ascii_case(&settings.ollama_model))
        })
        .cloned()
        .ok_or_else(|| {
            AppError::Ai(
                "Kein Vision-faehiges Modell (wie gemma3:4b) in Ollama gefunden.".to_string(),
            )
        })?;

    let page_images = render_pdf_pages_as_base64(&disk_path, 2, 1280)?;
    if page_images.is_empty() {
        return Err(AppError::Internal(
            "PDF-Seiten konnten nicht fuer den Vision-Scan gerendert werden.".to_string(),
        ));
    }

    let system_prompt = r#"Du bist ein rein lokaler multimodaler Dokumenten-Scanner (Vision) in DocVault.
Analysiere die angehaengten Dokumentseiten (z. B. Kassenbon, Rechnung, Tabelle, Scan, Vertrag) visuell sehr gruendlich.
Antworte AUSSCHLIESSLICH mit gueltigem JSON nach diesem Schema:
{
  "transcribed_text": string,
  "sender": string | null,
  "doc_date": "YYYY-MM-DD" | null,
  "due_date": "YYYY-MM-DD" | null,
  "due_label": string | null,
  "summary": string,
  "action_item": string,
  "action_type": "pay" | "sign" | "reply" | "review" | "archive",
  "invoice_amount": number | null,
  "invoice_vat_amount": number | null,
  "invoice_iban": string | null,
  "invoice_bic": string | null,
  "invoice_recipient": string | null,
  "invoice_reference": string | null,
  "invoice_number": string | null,
  "is_contract": boolean,
  "contract_end": "YYYY-MM-DD" | null,
  "notice_period_days": number | null,
  "contract_monthly_cost": number | null
}
Regeln:
- "transcribed_text": Lies allen sichtbaren Text, Tabellenpositionen, Summen, IBANs, Kundennummern und Datumsangaben moeglichst sauber und strukturiert aus.
- "summary": 2-3 praegnante Saetze auf Deutsch.
- "action_item": kurzes Badge (z. B. "Ueberweisen bis 14.05.", "Nur Ablage").
- "invoice_amount" / "invoice_vat_amount": Dezimalzahlen mit Punkt (z. B. 42.90) oder null.
- "invoice_iban": exakte IBAN ohne Schreibfehler, falls sichtbar, sonst null."#;

    let chat_url = format!("{}/api/chat", base_url.as_str().trim_end_matches('/'));
    let payload = OllamaVisionRequest {
        model: vision_model,
        stream: false,
        format: "json".to_string(),
        keep_alive: "3m".to_string(),
        messages: vec![
            OllamaVisionMessage {
                role: "system".to_string(),
                content: system_prompt.to_string(),
                images: Vec::new(),
            },
            OllamaVisionMessage {
                role: "user".to_string(),
                content: format!(
                    "Analysiere dieses Dokument ('{file_name}') visuell und extrahiere Text, Rechnungsdaten, Vertragsdaten und Zusammenfassung als JSON."
                ),
                images: page_images,
            },
        ],
        options: OllamaVisionOptions { temperature: 0.1 },
    };

    let response = state
        .http_client
        .post(&chat_url)
        .timeout(Duration::from_secs(90))
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Ai(format!("Lokale Vision-Anfrage fehlgeschlagen: {e}")))?;

    if !response.status().is_success() {
        return Err(AppError::Ai(format!(
            "Ollama Vision HTTP-Status {}",
            response.status()
        )));
    }

    let resp: OllamaVisionResponse = response
        .json()
        .await
        .map_err(|e| AppError::Ai(format!("Vision-Antwort unlesbar: {e}")))?;

    let raw = extract_json_slice(&resp.message.content);
    let parsed: VisionExtractionJson = serde_json::from_str(&raw)
        .map_err(|e| AppError::Ai(format!("Vision-JSON ungueltig: {e}")))?;

    // Merge visual transcription into extracted_text (improves FTS5 & RAG dramatically for receipts/scans!)
    let final_text = match parsed.transcribed_text.as_deref().map(str::trim) {
        Some(t) if t.len() >= 15 => {
            if existing_text.trim().len() < 40 || t.len() > existing_text.trim().len() {
                t.to_string()
            } else {
                format!("{}\n\n--- Vision-Scan ({file_name}) ---\n{}", existing_text.trim(), t)
            }
        }
        _ => existing_text.clone(),
    };

    let fb = extract_finance_and_contract_from_text(
        &final_text,
        &file_name,
        parsed.sender.as_deref(),
        parsed.doc_date.as_deref(),
    );

    let clean_doc_date = parsed.doc_date.as_deref().and_then(validate_iso_date);
    let clean_due_date = parsed.due_date.as_deref().and_then(validate_iso_date);
    let clean_sender = parsed.sender.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let clean_summary = parsed.summary.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let clean_action_item = parsed.action_item.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let clean_action_type = parsed
        .action_type
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "pay" | "sign" | "reply" | "review" | "archive"));

    let inv_amount = parsed.invoice_amount.filter(|v| v.is_finite() && *v > 0.0).or(fb.invoice_amount);
    let inv_vat = parsed.invoice_vat_amount.filter(|v| v.is_finite() && *v >= 0.0).or(fb.invoice_vat_amount);
    let inv_iban = parsed
        .invoice_iban
        .as_deref()
        .and_then(|raw| validate_iban_mod97(raw).ok())
        .or(fb.invoice_iban);
    let inv_bic = parsed
        .invoice_bic
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| s.len() == 8 || s.len() == 11)
        .or(fb.invoice_bic);
    let inv_recipient = parsed
        .invoice_recipient
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb.invoice_recipient)
        .or_else(|| clean_sender.clone());
    let inv_ref = parsed
        .invoice_reference
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb.invoice_reference);
    let inv_no = parsed
        .invoice_number
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb.invoice_number);

    let is_contract = parsed.is_contract.unwrap_or(false) || fb.is_contract;
    let contract_end = parsed
        .contract_end
        .as_deref()
        .and_then(validate_iso_date)
        .or(fb.contract_end);
    let notice_days = parsed.notice_period_days.or(fb.notice_period_days);
    let cancel_by = compute_cancel_by_date(contract_end.as_deref(), notice_days);
    let monthly_cost = parsed
        .contract_monthly_cost
        .filter(|v| v.is_finite() && *v > 0.0)
        .or(fb.contract_monthly_cost);

    let mark_unpaid = inv_amount.is_some() || inv_iban.is_some();

    let conn = state.db.lock()?;
    conn.execute(
        "UPDATE documents
         SET extracted_text = ?1,
             needs_ocr = 0,
             sender = COALESCE(?2, sender),
             doc_date = COALESCE(?3, doc_date),
             due_date = COALESCE(?4, due_date),
             due_label = COALESCE(?5, due_label),
             summary = COALESCE(?6, summary),
             action_item = COALESCE(?7, action_item),
             action_type = COALESCE(?8, action_type),
             invoice_amount = COALESCE(?9, invoice_amount),
             invoice_vat_amount = COALESCE(?10, invoice_vat_amount),
             invoice_iban = COALESCE(?11, invoice_iban),
             invoice_bic = COALESCE(?12, invoice_bic),
             invoice_recipient = COALESCE(?13, invoice_recipient),
             invoice_reference = COALESCE(?14, invoice_reference),
             invoice_number = COALESCE(?15, invoice_number),
             payment_status = CASE WHEN payment_status = 'none' AND ?16 = 1 THEN 'unpaid' ELSE payment_status END,
             is_contract = CASE WHEN ?17 = 1 THEN 1 ELSE is_contract END,
             contract_end = COALESCE(?18, contract_end),
             notice_period_days = COALESCE(?19, notice_period_days),
             cancel_by_date = COALESCE(?20, cancel_by_date),
             contract_monthly_cost = COALESCE(?21, contract_monthly_cost),
             updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?22",
        params![
            &final_text,
            &clean_sender,
            &clean_doc_date,
            &clean_due_date,
            &parsed.due_label,
            &clean_summary,
            &clean_action_item,
            &clean_action_type,
            inv_amount,
            inv_vat,
            &inv_iban,
            &inv_bic,
            &inv_recipient,
            &inv_ref,
            &inv_no,
            if mark_unpaid { 1 } else { 0 },
            if is_contract { 1 } else { 0 },
            &contract_end,
            notice_days,
            &cancel_by,
            monthly_cost,
            document_id
        ],
    )?;

    fetch_document_detail(&conn, &storage, document_id)?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
}

pub fn render_pdf_pages_as_base64(
    pdf_path: &Path,
    max_pages: i32,
    max_dim: i32,
) -> AppResult<Vec<String>> {
    #[cfg(target_os = "macos")]
    {
        let c_path = CString::new(pdf_path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger PDF-Pfad.".to_string())
        })?)
        .map_err(|_| AppError::Validation("Pfad enthaelt NUL-Byte.".to_string()))?;

        let mut out_ptr: *mut c_char = std::ptr::null_mut();
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let count = unsafe {
            docvault_macos_render_pdf_pages_jpeg(
                c_path.as_ptr(),
                max_pages,
                max_dim,
                &mut out_ptr,
                &mut err_ptr,
            )
        };
        if !err_ptr.is_null() {
            let msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
            unsafe { docvault_macos_platform_free(err_ptr) };
            if !out_ptr.is_null() {
                unsafe { docvault_macos_platform_free(out_ptr) };
            }
            return Err(AppError::Internal(msg));
        }
        if count <= 0 || out_ptr.is_null() {
            return Ok(Vec::new());
        }
        let joined = unsafe { CStr::from_ptr(out_ptr).to_string_lossy().into_owned() };
        unsafe { docvault_macos_platform_free(out_ptr) };
        Ok(joined
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect())
    }

    #[cfg(not(target_os = "macos"))]
    {
        // Optional 100 % local rendering via Poppler (`pdftoppm`) on Linux & Windows
        use base64::Engine;
        let tmp_dir = std::env::temp_dir().join(format!(
            "docvault_vision_render_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp_dir)?;
        let prefix = tmp_dir.join("page");
        let last = max_pages.max(1).to_string();
        let scale = max_dim.max(512).to_string();

        let status = std::process::Command::new("pdftoppm")
            .args([
                "-jpeg",
                "-scale-to",
                &scale,
                "-f",
                "1",
                "-l",
                &last,
                pdf_path.to_str().unwrap_or_default(),
                prefix.to_str().unwrap_or_default(),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();

        let ok = status.map(|s| s.success()).unwrap_or(false);
        if !ok {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err(AppError::Validation(
                "Fuer den Vision-Scan von PDFs unter Windows/Linux wird das lokale Tool `pdftoppm` (Poppler) benoetigt."
                    .to_string(),
            ));
        }

        let mut files: Vec<PathBuf> = std::fs::read_dir(&tmp_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
                    .unwrap_or(false)
            })
            .collect();
        files.sort();

        let mut out = Vec::with_capacity(files.len());
        for f in files {
            if let Ok(bytes) = std::fs::read(&f) {
                out.push(base64::engine::general_purpose::STANDARD.encode(bytes));
            }
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
        Ok(out)
    }
}

/// Pure-Rust cross-platform converter that embeds a JPEG/PNG/WebP/TIFF image into a 1-page PDF.
/// Works identically on Windows, Linux & macOS with zero external dependencies.
pub fn image_to_pdf_pure_rust(image_path: &Path, output_pdf: &Path) -> AppResult<()> {
    use image::codecs::jpeg::JpegEncoder;
    use lopdf::{dictionary, Document, Object, Stream};

    let img = image::open(image_path).map_err(|e| {
        AppError::Validation(format!(
            "Bild '{}' konnte nicht gelesen werden: {e}",
            image_path.display()
        ))
    })?;
    let rgb = img.to_rgb8();
    let (width, height) = rgb.dimensions();
    if width == 0 || height == 0 {
        return Err(AppError::Validation("Bild hat ungueltige Groesse (0 px).".to_string()));
    }

    let mut jpeg_bytes: Vec<u8> = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, 88);
    encoder
        .encode_image(&rgb)
        .map_err(|e| AppError::Internal(format!("JPEG-Codierung fehlgeschlagen: {e}")))?;

    // Fit onto A4-scale points (595 pt width preserving aspect ratio)
    let page_w: f64 = 595.0;
    let page_h: f64 = (page_w * (height as f64) / (width as f64)).max(100.0);

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let img_stream = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => width as i64,
            "Height" => height as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
            "Length" => jpeg_bytes.len() as i64,
        },
        jpeg_bytes,
    );
    let img_id = doc.add_object(Object::Stream(img_stream));

    let content_ops = format!("q\n{page_w:.2} 0 0 {page_h:.2} 0 0 cm\n/Im0 Do\nQ\n");
    let content_id = doc.add_object(Object::Stream(Stream::new(
        dictionary! {},
        content_ops.into_bytes(),
    )));

    let resources = dictionary! {
        "XObject" => dictionary! {
            "Im0" => img_id,
        },
    };

    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), (page_w as f32).into(), (page_h as f32).into()],
        "Resources" => resources,
        "Contents" => content_id,
    });

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    if let Some(parent) = output_pdf.parent() {
        std::fs::create_dir_all(parent)?;
    }
    doc.save(output_pdf)
        .map_err(|e| AppError::Internal(format!("PDF konnte nicht geschrieben werden: {e}")))?;
    Ok(())
}

fn extract_json_slice(raw: &str) -> String {
    let trimmed = raw.trim();
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end >= start {
            return trimmed[start..=end].to_string();
        }
    }
    trimmed.to_string()
}
