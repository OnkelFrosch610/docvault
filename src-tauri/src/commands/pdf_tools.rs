#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
#[cfg(target_os = "macos")]
use std::os::raw::c_char;
use std::path::{Path, PathBuf};

use regex::Regex;
use rusqlite::{params, OptionalExtension};
use tauri::State;

use crate::classifier::{extract_document_date, extract_sender};
use crate::commands::folders::get_folder_by_id;
use crate::commands::security::ensure_document_accessible;
use crate::commands::{fetch_document_detail, fetch_document_summary};
use crate::error::{AppError, AppResult};
use crate::models::{
    CompressPdfResult, DocumentDetail, DocumentSummary, RedactPdfResult, RedactionBoxInput,
    SensitiveTermHit,
};
use crate::state::AppState;
use crate::storage::sha256_file;

#[cfg(target_os = "macos")]
#[repr(C)]
struct DocVaultRedactionRect {
    page_index_0based: i32,
    x_pct: f64,
    y_pct: f64,
    w_pct: f64,
    h_pct: f64,
}

#[cfg(target_os = "macos")]
extern "C" {
    fn docvault_macos_pdf_rotate_page(
        utf8_path: *const c_char,
        page_index_0based: i32,
        delta_degrees: i32,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_pdf_delete_page(
        utf8_path: *const c_char,
        page_index_0based: i32,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_pdf_merge(
        input_paths: *const *const c_char,
        count: i32,
        output_path: *const c_char,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_pdf_extract_range(
        input_path: *const c_char,
        start_page_0based: i32,
        end_page_0based: i32,
        output_path: *const c_char,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_pdf_page_count(input_path: *const c_char) -> i32;
    fn docvault_macos_pdf_redact(
        input_path: *const c_char,
        output_path: *const c_char,
        terms: *const *const c_char,
        terms_count: i32,
        rects: *const DocVaultRedactionRect,
        rects_count: i32,
        out_redacted_regions: *mut i32,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_pdf_compress(
        input_path: *const c_char,
        output_path: *const c_char,
        target_dpi: f64,
        jpeg_quality: f64,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_platform_free(ptr: *mut c_char);
}

#[tauri::command]
pub fn rotate_pdf_page(
    state: State<'_, AppState>,
    document_id: i64,
    page_number: i32,
    degrees: i32,
) -> AppResult<DocumentDetail> {
    rotate_pdf_page_core(&state, document_id, page_number, degrees)
}

#[tauri::command]
pub fn delete_pdf_page(
    state: State<'_, AppState>,
    document_id: i64,
    page_number: i32,
) -> AppResult<DocumentDetail> {
    delete_pdf_page_core(&state, document_id, page_number)
}

#[tauri::command]
pub fn merge_pdf_documents(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
    merged_file_name: String,
    target_folder_id: Option<i64>,
) -> AppResult<DocumentSummary> {
    merge_pdf_documents_core(&state, &document_ids, &merged_file_name, target_folder_id)
}

#[tauri::command]
pub fn split_pdf_document(
    state: State<'_, AppState>,
    document_id: i64,
    split_after_page: i32,
) -> AppResult<Vec<DocumentSummary>> {
    split_pdf_document_core(&state, document_id, split_after_page)
}

#[tauri::command]
pub fn detect_sensitive_terms(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<Vec<SensitiveTermHit>> {
    detect_sensitive_terms_core(&state, document_id)
}

#[tauri::command]
pub fn redact_pdf_document(
    state: State<'_, AppState>,
    document_id: i64,
    terms: Vec<String>,
    boxes: Option<Vec<RedactionBoxInput>>,
    save_as_copy: Option<bool>,
) -> AppResult<RedactPdfResult> {
    redact_pdf_document_core(
        &state,
        document_id,
        &terms,
        boxes.as_deref().unwrap_or(&[]),
        save_as_copy.unwrap_or(true),
    )
}

#[tauri::command]
pub fn compress_pdf_document(
    state: State<'_, AppState>,
    document_id: i64,
    level: Option<String>,
    save_as_copy: Option<bool>,
) -> AppResult<CompressPdfResult> {
    compress_pdf_document_core(
        &state,
        document_id,
        level.as_deref().unwrap_or("balanced"),
        save_as_copy.unwrap_or(false),
    )
}

pub fn rotate_pdf_page_core(
    state: &AppState,
    document_id: i64,
    page_number_1based: i32,
    degrees: i32,
) -> AppResult<DocumentDetail> {
    if page_number_1based < 1 {
        return Err(AppError::Validation("Seitennummer muss >= 1 sein.".to_string()));
    }
    let storage = state.storage_snapshot();
    let disk_path = resolve_pdf_path(state, &storage, document_id)?;

    #[cfg(target_os = "macos")]
    {
        let c_path = CString::new(disk_path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger PDF-Pfad.".to_string())
        })?)
        .map_err(|_| AppError::Validation("Pfad enthaelt NUL-Byte.".to_string()))?;

        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let ok = unsafe {
            docvault_macos_pdf_rotate_page(
                c_path.as_ptr(),
                page_number_1based - 1,
                degrees,
                &mut err_ptr,
            )
        };
        check_native_pdf_result(ok, err_ptr)?;
    }

    #[cfg(not(target_os = "macos"))]
    {
        rotate_pdf_lopdf(&disk_path, page_number_1based - 1, degrees)?;
    }

    refresh_pdf_hash_and_size(state, &storage, document_id, &disk_path, false)
}

pub fn delete_pdf_page_core(
    state: &AppState,
    document_id: i64,
    page_number_1based: i32,
) -> AppResult<DocumentDetail> {
    if page_number_1based < 1 {
        return Err(AppError::Validation("Seitennummer muss >= 1 sein.".to_string()));
    }
    let storage = state.storage_snapshot();
    let disk_path = resolve_pdf_path(state, &storage, document_id)?;

    #[cfg(target_os = "macos")]
    {
        let c_path = CString::new(disk_path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger PDF-Pfad.".to_string())
        })?)
        .map_err(|_| AppError::Validation("Pfad enthaelt NUL-Byte.".to_string()))?;

        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let ok = unsafe {
            docvault_macos_pdf_delete_page(c_path.as_ptr(), page_number_1based - 1, &mut err_ptr)
        };
        check_native_pdf_result(ok, err_ptr)?;
    }

    #[cfg(not(target_os = "macos"))]
    {
        delete_pdf_page_lopdf(&disk_path, page_number_1based - 1)?;
    }

    refresh_pdf_hash_and_size(state, &storage, document_id, &disk_path, true)
}

pub fn merge_pdf_documents_core(
    state: &AppState,
    document_ids: &[i64],
    raw_file_name: &str,
    target_folder_id: Option<i64>,
) -> AppResult<DocumentSummary> {
    if document_ids.len() < 2 {
        return Err(AppError::Validation(
            "Bitte waehle mindestens 2 PDF-Dokumente zum Zusammenfuegen aus.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let mut paths: Vec<PathBuf> = Vec::with_capacity(document_ids.len());
    let mut seen = std::collections::HashSet::new();

    for &doc_id in document_ids {
        if !seen.insert(doc_id) {
            continue;
        }
        paths.push(resolve_pdf_path(state, &storage, doc_id)?);
    }

    if paths.len() < 2 {
        return Err(AppError::Validation(
            "Mindestens 2 verschiedene PDF-Dokumente erforderlich.".to_string(),
        ));
    }

    let target_dir = match target_folder_id {
        Some(fid) => {
            let conn = state.db.lock()?;
            PathBuf::from(get_folder_by_id(&conn, fid)?.disk_path)
        }
        None => storage.inbox_dir(),
    };
    storage.create_dir_on_disk(&target_dir)?;

    let trimmed = raw_file_name.trim();
    let desired_name = if trimmed.is_empty() {
        format!(
            "Zusammengefuegt_{}.pdf",
            chrono::Local::now().format("%Y-%m-%d_%H%M")
        )
    } else if trimmed.to_ascii_lowercase().ends_with(".pdf") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.pdf")
    };

    let (dest_path, final_name) = storage.unique_file_path(&target_dir, &desired_name)?;

    #[cfg(target_os = "macos")]
    {
        let c_inputs: Vec<CString> = paths
            .iter()
            .filter_map(|p| p.to_str())
            .filter_map(|s| CString::new(s).ok())
            .collect();
        let ptrs: Vec<*const c_char> = c_inputs.iter().map(|s| s.as_ptr()).collect();
        let c_out = CString::new(dest_path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger Zielpfad.".to_string())
        })?)
        .map_err(|_| AppError::Validation("Zielpfad enthaelt NUL-Byte.".to_string()))?;

        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let ok = unsafe {
            docvault_macos_pdf_merge(ptrs.as_ptr(), ptrs.len() as i32, c_out.as_ptr(), &mut err_ptr)
        };
        check_native_pdf_result(ok, err_ptr)?;
    }

    #[cfg(not(target_os = "macos"))]
    {
        merge_pdfs_lopdf(&paths, &dest_path)?;
    }

    // Index newly merged PDF into SQLite + FTS5
    let hash = sha256_file(&dest_path)?;
    let file_size = std::fs::metadata(&dest_path)?.len() as i64;
    let extraction = state.extractor.extract(&dest_path).unwrap_or_else(|_| {
        crate::extractor::ExtractionOutcome {
            text: String::new(),
            needs_ocr: false,
        }
    });
    let detected_date = extract_document_date(&final_name, &extraction.text);
    let detected_sender = extract_sender(&extraction.text);
    let status = if target_folder_id.is_some() {
        "filed"
    } else {
        "inbox"
    };

    let conn = state.db.lock()?;
    let disk_path_str = dest_path.to_string_lossy().to_string();
    conn.execute(
        "INSERT INTO documents (
            folder_id, file_name, disk_path, mime_type, file_size, sha256,
            extracted_text, doc_date, sender, status, needs_ocr
         ) VALUES (?1, ?2, ?3, 'application/pdf', ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            target_folder_id,
            &final_name,
            &disk_path_str,
            file_size,
            &hash,
            &extraction.text,
            &detected_date,
            &detected_sender,
            status,
            if extraction.needs_ocr { 1 } else { 0 }
        ],
    )?;

    let new_id = conn.last_insert_rowid();
    fetch_document_summary(&conn, &storage, new_id)?
        .ok_or_else(|| AppError::Internal("Zusammengefuegtes PDF konnte nicht geladen werden.".to_string()))
}

/// Splits a multi-page PDF into two new PDFs right after `split_after_page` (1-based)
/// inside the same folder (or Inbox), preserving the original file intact.
pub fn split_pdf_document_core(
    state: &AppState,
    document_id: i64,
    split_after_page: i32,
) -> AppResult<Vec<DocumentSummary>> {
    if split_after_page < 1 {
        return Err(AppError::Validation(
            "Trennseite muss mindestens 1 sein.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let (file_name, folder_id, disk_path) = {
        let conn = state.db.lock()?;
        let (name, fid, path_str): (String, Option<i64>, String) = conn
            .query_row(
                "SELECT file_name, folder_id, disk_path FROM documents WHERE id = ?1 AND deleted_at IS NULL",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (name, fid, PathBuf::from(path_str))
    };

    if !file_name.to_ascii_lowercase().ends_with(".pdf") {
        return Err(AppError::Validation(format!(
            "'{file_name}' ist keine PDF-Datei."
        )));
    }
    storage.ensure_within_vault(&disk_path)?;
    if !disk_path.exists() {
        return Err(AppError::NotFound(format!(
            "PDF-Datei nicht auf der Platte gefunden: {}",
            disk_path.display()
        )));
    }

    let target_dir = disk_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| storage.inbox_dir());

    let stem = Path::new(&file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Dokument");

    #[cfg(target_os = "macos")]
    let (part1_path, part1_name, part2_path, part2_name) = {
        let c_in = CString::new(disk_path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger PDF-Pfad.".to_string())
        })?)
        .map_err(|_| AppError::Validation("Pfad enthaelt NUL-Byte.".to_string()))?;

        let total_pages = unsafe { docvault_macos_pdf_page_count(c_in.as_ptr()) };
        if total_pages < 2 {
            return Err(AppError::Validation(
                "Dieses PDF hat nur 1 Seite und kann nicht getrennt werden.".to_string(),
            ));
        }
        if split_after_page >= total_pages {
            return Err(AppError::Validation(format!(
                "Trennseite muss kleiner als die Gesamtseitenzahl ({total_pages}) sein."
            )));
        }

        let desired1 = format!("{stem}_Teil1_S1-{split_after_page}.pdf");
        let desired2 = format!(
            "{stem}_Teil2_S{}-{total_pages}.pdf",
            split_after_page + 1
        );
        let (p1, n1) = storage.unique_file_path(&target_dir, &desired1)?;
        let (p2, n2) = storage.unique_file_path(&target_dir, &desired2)?;

        let c_out1 = CString::new(p1.to_str().unwrap_or_default())
            .map_err(|_| AppError::Validation("Zielpfad 1 ungueltig.".to_string()))?;
        let c_out2 = CString::new(p2.to_str().unwrap_or_default())
            .map_err(|_| AppError::Validation("Zielpfad 2 ungueltig.".to_string()))?;

        let mut err1: *mut c_char = std::ptr::null_mut();
        let ok1 = unsafe {
            docvault_macos_pdf_extract_range(
                c_in.as_ptr(),
                0,
                split_after_page - 1,
                c_out1.as_ptr(),
                &mut err1,
            )
        };
        check_native_pdf_result(ok1, err1)?;

        let mut err2: *mut c_char = std::ptr::null_mut();
        let ok2 = unsafe {
            docvault_macos_pdf_extract_range(
                c_in.as_ptr(),
                split_after_page,
                total_pages - 1,
                c_out2.as_ptr(),
                &mut err2,
            )
        };
        if let Err(e) = check_native_pdf_result(ok2, err2) {
            let _ = std::fs::remove_file(&p1);
            return Err(e);
        }

        (p1, n1, p2, n2)
    };

    #[cfg(not(target_os = "macos"))]
    let (part1_path, part1_name, part2_path, part2_name) = {
        let total_pages = pdf_page_count_lopdf(&disk_path)?;
        if total_pages < 2 {
            return Err(AppError::Validation(
                "Dieses PDF hat nur 1 Seite und kann nicht getrennt werden.".to_string(),
            ));
        }
        if split_after_page >= total_pages {
            return Err(AppError::Validation(format!(
                "Trennseite muss kleiner als die Gesamtseitenzahl ({total_pages}) sein."
            )));
        }

        let desired1 = format!("{stem}_Teil1_S1-{split_after_page}.pdf");
        let desired2 = format!(
            "{stem}_Teil2_S{}-{total_pages}.pdf",
            split_after_page + 1
        );
        let (p1, n1) = storage.unique_file_path(&target_dir, &desired1)?;
        let (p2, n2) = storage.unique_file_path(&target_dir, &desired2)?;

        split_pdf_lopdf(&disk_path, split_after_page, &p1, &p2)?;
        (p1, n1, p2, n2)
    };

    let mut created = Vec::with_capacity(2);
    for (p, name) in [(part1_path, part1_name), (part2_path, part2_name)] {
        let hash = sha256_file(&p)?;
        let file_size = std::fs::metadata(&p)?.len() as i64;
        let extraction = state.extractor.extract(&p).unwrap_or_else(|_| {
            crate::extractor::ExtractionOutcome {
                text: String::new(),
                needs_ocr: false,
            }
        });
        let detected_date = extract_document_date(&name, &extraction.text);
        let detected_sender = extract_sender(&extraction.text);
        let status = if folder_id.is_some() { "filed" } else { "inbox" };

        let conn = state.db.lock()?;
        let path_str = p.to_string_lossy().to_string();
        conn.execute(
            "INSERT INTO documents (
                folder_id, file_name, disk_path, mime_type, file_size, sha256,
                extracted_text, doc_date, sender, status, needs_ocr
             ) VALUES (?1, ?2, ?3, 'application/pdf', ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                folder_id,
                &name,
                &path_str,
                file_size,
                &hash,
                &extraction.text,
                &detected_date,
                &detected_sender,
                status,
                if extraction.needs_ocr { 1 } else { 0 }
            ],
        )?;
        let new_id = conn.last_insert_rowid();
        if let Some(summary) = fetch_document_summary(&conn, &storage, new_id)? {
            created.push(summary);
        }
    }

    Ok(created)
}

// =========================================================================
// Paket 3: True PDF Redaction (Text-Layer Removing) & PDF Compression
// =========================================================================

pub fn detect_sensitive_terms_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<Vec<SensitiveTermHit>> {
    ensure_document_accessible(state, document_id)?;
    let text: String = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT extracted_text FROM documents WHERE id = ?1",
            params![document_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?
    };

    let mut seen = std::collections::HashSet::new();
    let mut hits = Vec::new();
    let mut push_hit = |category: &str, raw: &str| {
        let val = raw.trim().to_string();
        if val.len() >= 4 && seen.insert(val.to_ascii_lowercase()) {
            hits.push(SensitiveTermHit {
                category: category.to_string(),
                value: val,
            });
        }
    };

    if let Ok(re) = Regex::new(r"(?i)\b[A-Z]{2}\d{2}(?:[ \t-]?[A-Z0-9]){11,26}\b") {
        for m in re.find_iter(&text) {
            push_hit("IBAN", m.as_str());
        }
    }
    if let Ok(re) = Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b") {
        for m in re.find_iter(&text) {
            push_hit("E-Mail", m.as_str());
        }
    }
    if let Ok(re) = Regex::new(r"(?i)(?:Steuer-?ID|Identifikationsnummer|Steuernummer)[:\s]+([0-9 / -]{9,22})") {
        for cap in re.captures_iter(&text) {
            push_hit("Steuer-ID / Nr.", &cap[1]);
        }
    }
    if let Ok(re) = Regex::new(r"(?:\+49|0)[1-9][0-9 \t/-]{7,15}\d") {
        for m in re.find_iter(&text) {
            let s = m.as_str().trim();
            if s.chars().filter(|c| c.is_ascii_digit()).count() >= 8 {
                push_hit("Telefon", s);
            }
        }
    }

    hits.truncate(20);
    Ok(hits)
}

pub fn redact_pdf_document_core(
    state: &AppState,
    document_id: i64,
    terms: &[String],
    boxes: &[RedactionBoxInput],
    save_as_copy: bool,
) -> AppResult<RedactPdfResult> {
    let is_enc = ensure_document_accessible(state, document_id)?;
    if is_enc {
        return Err(AppError::Validation(
            "Bitte entschluessele den Secret-Ordner bzw. verschiebe die Datei vor der PDF-Schwaerzung."
                .to_string(),
        ));
    }

    let clean_terms: Vec<String> = terms
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if clean_terms.is_empty() && boxes.is_empty() {
        return Err(AppError::Validation(
            "Bitte gib mindestens einen Begriff oder Bereich zum Schwaerzen an.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let (file_name, folder_id, disk_path) = {
        let conn = state.db.lock()?;
        let (name, fid, path_str): (String, Option<i64>, String) = conn
            .query_row(
                "SELECT file_name, folder_id, disk_path FROM documents WHERE id = ?1 AND deleted_at IS NULL",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (name, fid, PathBuf::from(path_str))
    };

    if !file_name.to_ascii_lowercase().ends_with(".pdf") {
        return Err(AppError::Validation(
            "PDF-Schwaerzen ist nur fuer PDF-Dokumente verfuegbar.".to_string(),
        ));
    }
    storage.ensure_within_vault(&disk_path)?;

    let (output_path, output_name) = if save_as_copy {
        let target_dir = disk_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| storage.inbox_dir());
        let stem = Path::new(&file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Dokument");
        storage.unique_file_path(&target_dir, &format!("{stem}_geschwaerzt.pdf"))?
    } else {
        (disk_path.clone(), file_name.clone())
    };

    #[cfg(target_os = "macos")]
    let redacted_regions = {
        let c_in = CString::new(disk_path.to_str().unwrap_or_default())
            .map_err(|_| AppError::Validation("Ungueltiger Quellpfad.".to_string()))?;
        let c_out = CString::new(output_path.to_str().unwrap_or_default())
            .map_err(|_| AppError::Validation("Ungueltiger Zielpfad.".to_string()))?;

        let c_terms: Vec<CString> = clean_terms
            .iter()
            .filter_map(|t| CString::new(t.as_str()).ok())
            .collect();
        let term_ptrs: Vec<*const c_char> = c_terms.iter().map(|c| c.as_ptr()).collect();

        let c_rects: Vec<DocVaultRedactionRect> = boxes
            .iter()
            .map(|b| DocVaultRedactionRect {
                page_index_0based: (b.page_number - 1).max(0),
                x_pct: b.x_pct.clamp(0.0, 1.0),
                y_pct: b.y_pct.clamp(0.0, 1.0),
                w_pct: b.w_pct.clamp(0.0, 1.0),
                h_pct: b.h_pct.clamp(0.0, 1.0),
            })
            .collect();

        let mut regions_count: i32 = 0;
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let ok = unsafe {
            docvault_macos_pdf_redact(
                c_in.as_ptr(),
                c_out.as_ptr(),
                if term_ptrs.is_empty() { std::ptr::null() } else { term_ptrs.as_ptr() },
                term_ptrs.len() as i32,
                if c_rects.is_empty() { std::ptr::null() } else { c_rects.as_ptr() },
                c_rects.len() as i32,
                &mut regions_count,
                &mut err_ptr,
            )
        };
        check_native_pdf_result(ok, err_ptr)?;
        regions_count
    };

    #[cfg(not(target_os = "macos"))]
    let redacted_regions: i32 = {
        let _ = (&output_path, &output_name);
        return Err(AppError::Validation(
            "PDF-Schwaerzen ist aktuell fuer macOS (PDFKit) implementiert.".to_string(),
        ));
    };

    let detail = if save_as_copy {
        insert_derived_pdf_document(state, &storage, folder_id, &output_name, &output_path)?
    } else {
        refresh_pdf_hash_and_size(state, &storage, document_id, &output_path, true)?
    };

    Ok(RedactPdfResult {
        document: detail,
        redacted_regions,
        created_copy: save_as_copy,
    })
}

pub fn compress_pdf_document_core(
    state: &AppState,
    document_id: i64,
    level: &str,
    save_as_copy: bool,
) -> AppResult<CompressPdfResult> {
    let is_enc = ensure_document_accessible(state, document_id)?;
    if is_enc {
        return Err(AppError::Validation(
            "Bitte entschluessele den Secret-Ordner vor der PDF-Komprimierung.".to_string(),
        ));
    }

    let storage = state.storage_snapshot();
    let (file_name, folder_id, disk_path, old_size) = {
        let conn = state.db.lock()?;
        let (name, fid, path_str, size): (String, Option<i64>, String, i64) = conn
            .query_row(
                "SELECT file_name, folder_id, disk_path, file_size FROM documents WHERE id = ?1 AND deleted_at IS NULL",
                params![document_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?;
        (name, fid, PathBuf::from(path_str), size)
    };

    if !file_name.to_ascii_lowercase().ends_with(".pdf") {
        return Err(AppError::Validation(
            "PDF-Komprimierung ist nur fuer PDF-Dokumente verfuegbar.".to_string(),
        ));
    }
    storage.ensure_within_vault(&disk_path)?;

    let (dpi, quality) = match level {
        "strong" => (110.0, 0.48),
        "high" => (170.0, 0.78),
        _ => (140.0, 0.65),
    };

    let (output_path, output_name) = if save_as_copy {
        let target_dir = disk_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| storage.inbox_dir());
        let stem = Path::new(&file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Dokument");
        storage.unique_file_path(&target_dir, &format!("{stem}_komprimiert.pdf"))?
    } else {
        (disk_path.clone(), file_name.clone())
    };

    #[cfg(target_os = "macos")]
    {
        let c_in = CString::new(disk_path.to_str().unwrap_or_default())
            .map_err(|_| AppError::Validation("Ungueltiger Quellpfad.".to_string()))?;
        let c_out = CString::new(output_path.to_str().unwrap_or_default())
            .map_err(|_| AppError::Validation("Ungueltiger Zielpfad.".to_string()))?;
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let ok = unsafe {
            docvault_macos_pdf_compress(c_in.as_ptr(), c_out.as_ptr(), dpi, quality, &mut err_ptr)
        };
        check_native_pdf_result(ok, err_ptr)?;
    }

    #[cfg(not(target_os = "macos"))]
    {
        // Optional 100 % local Ghostscript compression on Linux & Windows
        let _ = (dpi, quality);
        let gs_setting = match level {
            "strong" => "/screen",
            "high" => "/printer",
            _ => "/ebook",
        };
        let tmp_out = output_path.with_extension("pdf.gs_tmp");
        let gs_candidates = if cfg!(target_os = "windows") {
            &["gswin64c", "gswin32c", "gs"][..]
        } else {
            &["gs"][..]
        };

        let mut succeeded = false;
        for bin in gs_candidates {
            let status = std::process::Command::new(bin)
                .args([
                    "-sDEVICE=pdfwrite",
                    "-dCompatibilityLevel=1.4",
                    &format!("-dPDFSETTINGS={gs_setting}"),
                    "-dNOPAUSE",
                    "-dQUIET",
                    "-dBATCH",
                    &format!("-sOutputFile={}", tmp_out.display()),
                    disk_path.to_str().unwrap_or_default(),
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            if status.map(|s| s.success()).unwrap_or(false) && tmp_out.exists() {
                succeeded = true;
                break;
            }
        }

        if !succeeded {
            let _ = std::fs::remove_file(&tmp_out);
            return Err(AppError::Validation(
                "Fuer PDF-Komprimierung unter Windows/Linux wird das lokale Tool Ghostscript (`gs` / `gswin64c`) benoetigt."
                    .to_string(),
            ));
        }
        std::fs::rename(&tmp_out, &output_path)?;
    }

    let new_size = std::fs::metadata(&output_path)?.len() as i64;
    let saved_percent = if old_size > 0 {
        (((old_size - new_size) as f64 / old_size as f64) * 100.0 * 10.0).round() / 10.0
    } else {
        0.0
    };

    let detail = if save_as_copy {
        insert_derived_pdf_document(state, &storage, folder_id, &output_name, &output_path)?
    } else {
        refresh_pdf_hash_and_size(state, &storage, document_id, &output_path, false)?
    };

    Ok(CompressPdfResult {
        document: detail,
        old_size,
        new_size,
        saved_percent,
        created_copy: save_as_copy,
    })
}

fn insert_derived_pdf_document(
    state: &AppState,
    storage: &crate::storage::VaultStorage,
    folder_id: Option<i64>,
    file_name: &str,
    disk_path: &Path,
) -> AppResult<DocumentDetail> {
    let hash = sha256_file(disk_path)?;
    let file_size = std::fs::metadata(disk_path)?.len() as i64;
    let extraction = state.extractor.extract(disk_path).unwrap_or_else(|_| {
        crate::extractor::ExtractionOutcome {
            text: String::new(),
            needs_ocr: false,
        }
    });
    let detected_date = extract_document_date(file_name, &extraction.text);
    let detected_sender = extract_sender(&extraction.text);
    let status = if folder_id.is_some() { "filed" } else { "inbox" };

    let conn = state.db.lock()?;
    let path_str = disk_path.to_string_lossy().to_string();
    conn.execute(
        "INSERT INTO documents (
            folder_id, file_name, disk_path, mime_type, file_size, sha256,
            extracted_text, doc_date, sender, status, needs_ocr
         ) VALUES (?1, ?2, ?3, 'application/pdf', ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            folder_id,
            file_name,
            &path_str,
            file_size,
            &hash,
            &extraction.text,
            &detected_date,
            &detected_sender,
            status,
            if extraction.needs_ocr { 1 } else { 0 }
        ],
    )?;
    let new_id = conn.last_insert_rowid();
    fetch_document_detail(&conn, storage, new_id)?
        .ok_or_else(|| AppError::Internal("Neues PDF konnte nicht geladen werden.".to_string()))
}

fn resolve_pdf_path(
    state: &AppState,
    storage: &crate::storage::VaultStorage,
    document_id: i64,
) -> AppResult<PathBuf> {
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

    let is_pdf = Path::new(&file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);

    if !is_pdf {
        return Err(AppError::Validation(format!(
            "'{file_name}' ist keine PDF-Datei."
        )));
    }

    storage.ensure_within_vault(&disk_path)?;
    if !disk_path.exists() {
        return Err(AppError::NotFound(format!(
            "PDF-Datei nicht auf der Platte gefunden: {}",
            disk_path.display()
        )));
    }
    Ok(disk_path)
}

fn refresh_pdf_hash_and_size(
    state: &AppState,
    storage: &crate::storage::VaultStorage,
    document_id: i64,
    disk_path: &Path,
    reextract_text: bool,
) -> AppResult<DocumentDetail> {
    let hash = sha256_file(disk_path)?;
    let file_size = std::fs::metadata(disk_path)?.len() as i64;

    if reextract_text {
        let extraction = state.extractor.extract(disk_path).unwrap_or_else(|_| {
            crate::extractor::ExtractionOutcome {
                text: String::new(),
                needs_ocr: false,
            }
        });
        let conn = state.db.lock()?;
        conn.execute(
            "UPDATE documents
             SET file_size = ?1,
                 sha256 = ?2,
                 extracted_text = ?3,
                 needs_ocr = ?4,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?5",
            params![
                file_size,
                &hash,
                &extraction.text,
                if extraction.needs_ocr { 1 } else { 0 },
                document_id
            ],
        )?;
        fetch_document_detail(&conn, storage, document_id)?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
    } else {
        let conn = state.db.lock()?;
        conn.execute(
            "UPDATE documents
             SET file_size = ?1,
                 sha256 = ?2,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?3",
            params![file_size, &hash, document_id],
        )?;
        fetch_document_detail(&conn, storage, document_id)?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))
    }
}

#[cfg(target_os = "macos")]
fn check_native_pdf_result(ok: i32, err_ptr: *mut c_char) -> AppResult<()> {
    if !err_ptr.is_null() {
        let msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
        unsafe { docvault_macos_platform_free(err_ptr) };
        return Err(AppError::Internal(msg));
    }
    if ok == 0 {
        return Err(AppError::Internal(
            "PDFKit-Bearbeitung fehlgeschlagen.".to_string(),
        ));
    }
    Ok(())
}

// =========================================================================
// Cross-Platform Pure-Rust PDF Tools (lopdf — Windows, Linux & Unit Tests)
// =========================================================================

pub fn pdf_page_count_lopdf(path: &Path) -> AppResult<i32> {
    let doc = lopdf::Document::load(path)
        .map_err(|e| AppError::Validation(format!("PDF konnte nicht geladen werden: {e}")))?;
    Ok(doc.get_pages().len() as i32)
}

pub fn rotate_pdf_lopdf(path: &Path, page_index_0based: i32, delta_degrees: i32) -> AppResult<()> {
    let mut doc = lopdf::Document::load(path)
        .map_err(|e| AppError::Validation(format!("PDF konnte nicht geladen werden: {e}")))?;
    let page_num = (page_index_0based + 1) as u32;
    let pages = doc.get_pages();
    let &page_id = pages.get(&page_num).ok_or_else(|| {
        AppError::Validation(format!("Seite {page_num} existiert nicht im PDF."))
    })?;

    let current_rot: i64 = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|d| d.get(b"Rotate").ok())
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    let next_rot = (current_rot + delta_degrees as i64).rem_euclid(360);

    if let Ok(dict) = doc.get_dictionary_mut(page_id) {
        dict.set("Rotate", lopdf::Object::Integer(next_rot));
    }

    let tmp_path = path.with_extension("pdf.rot_tmp");
    doc.save(&tmp_path)
        .map_err(|e| AppError::Internal(format!("PDF speichern fehlgeschlagen: {e}")))?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn delete_pdf_page_lopdf(path: &Path, page_index_0based: i32) -> AppResult<()> {
    let mut doc = lopdf::Document::load(path)
        .map_err(|e| AppError::Validation(format!("PDF konnte nicht geladen werden: {e}")))?;
    let pages = doc.get_pages();
    if pages.len() <= 1 {
        return Err(AppError::Validation(
            "Die letzte verbleibende Seite eines PDFs kann nicht entfernt werden.".to_string(),
        ));
    }
    let page_num = (page_index_0based + 1) as u32;
    if !pages.contains_key(&page_num) {
        return Err(AppError::Validation(format!(
            "Seite {page_num} existiert nicht im PDF."
        )));
    }

    doc.delete_pages(&[page_num]);
    doc.prune_objects();

    let tmp_path = path.with_extension("pdf.del_tmp");
    doc.save(&tmp_path)
        .map_err(|e| AppError::Internal(format!("PDF speichern fehlgeschlagen: {e}")))?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn split_pdf_lopdf(
    input_path: &Path,
    split_after_page_1based: i32,
    out_part1: &Path,
    out_part2: &Path,
) -> AppResult<()> {
    let total = pdf_page_count_lopdf(input_path)?;
    if total < 2 || split_after_page_1based < 1 || split_after_page_1based >= total {
        return Err(AppError::Validation(format!(
            "Ungueltige Trennseite {split_after_page_1based} fuer PDF mit {total} Seiten."
        )));
    }

    let mut doc1 = lopdf::Document::load(input_path)
        .map_err(|e| AppError::Validation(format!("PDF konnte nicht geladen werden: {e}")))?;
    let drop_for_part1: Vec<u32> = ((split_after_page_1based + 1) as u32..=total as u32).collect();
    doc1.delete_pages(&drop_for_part1);
    doc1.prune_objects();
    doc1.save(out_part1)
        .map_err(|e| AppError::Internal(format!("Teil 1 speichern fehlgeschlagen: {e}")))?;

    let mut doc2 = lopdf::Document::load(input_path)
        .map_err(|e| AppError::Validation(format!("PDF konnte nicht geladen werden: {e}")))?;
    let drop_for_part2: Vec<u32> = (1..=split_after_page_1based as u32).collect();
    doc2.delete_pages(&drop_for_part2);
    doc2.prune_objects();
    if let Err(e) = doc2.save(out_part2) {
        let _ = std::fs::remove_file(out_part1);
        return Err(AppError::Internal(format!("Teil 2 speichern fehlgeschlagen: {e}")));
    }

    Ok(())
}

pub fn merge_pdfs_lopdf(input_paths: &[PathBuf], output_path: &Path) -> AppResult<()> {
    use lopdf::{Bookmark, Document, Object, ObjectId};
    use std::collections::BTreeMap;

    let mut max_id = 1u32;
    let mut documents_pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut document = Document::with_version("1.5");
    let mut pagenum = 1usize;

    for path in input_paths {
        let mut doc = Document::load(path).map_err(|e| {
            AppError::Validation(format!(
                "PDF '{}' konnte nicht zum Zusammenfuegen geladen werden: {e}",
                path.display()
            ))
        })?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        let mut first = false;
        for (_, object_id) in doc.get_pages() {
            if !first {
                let bookmark = Bookmark::new(
                    format!("Dokument {pagenum}"),
                    [0.0, 0.0, 1.0],
                    0,
                    object_id,
                );
                document.add_bookmark(bookmark, None);
                first = true;
                pagenum += 1;
            }
            if let Ok(obj) = doc.get_object(object_id) {
                documents_pages.insert(object_id, obj.to_owned());
            }
        }
        documents_objects.extend(doc.objects);
    }

    let mut catalog_object: Option<(ObjectId, Object)> = None;
    let mut pages_object: Option<(ObjectId, Object)> = None;

    for (object_id, object) in documents_objects.iter() {
        match object.type_name().unwrap_or("") {
            "Catalog" => {
                catalog_object = Some((
                    if let Some((id, _)) = catalog_object {
                        id
                    } else {
                        *object_id
                    },
                    object.clone(),
                ));
            }
            "Pages" => {
                if let Ok(dictionary) = object.as_dict() {
                    let mut dictionary = dictionary.clone();
                    if let Some((_, ref obj)) = pages_object {
                        if let Ok(old_dict) = obj.as_dict() {
                            dictionary.extend(old_dict);
                        }
                    }
                    pages_object = Some((
                        if let Some((id, _)) = pages_object {
                            id
                        } else {
                            *object_id
                        },
                        Object::Dictionary(dictionary),
                    ));
                }
            }
            "Page" | "Outlines" | "Outline" => {}
            _ => {
                document.objects.insert(*object_id, object.clone());
            }
        }
    }

    let (pages_id, pages_obj) = pages_object
        .ok_or_else(|| AppError::Internal("Keine PDF-Seitenstruktur gefunden.".to_string()))?;
    let (catalog_id, catalog_obj) = catalog_object
        .ok_or_else(|| AppError::Internal("Kein PDF-Katalog gefunden.".to_string()))?;

    for (object_id, object) in documents_pages.iter() {
        if let Ok(dictionary) = object.as_dict() {
            let mut dictionary = dictionary.clone();
            dictionary.set("Parent", pages_id);
            document
                .objects
                .insert(*object_id, Object::Dictionary(dictionary));
        }
    }

    if let Ok(dictionary) = pages_obj.as_dict() {
        let mut dictionary = dictionary.clone();
        dictionary.set("Count", documents_pages.len() as u32);
        dictionary.set(
            "Kids",
            documents_pages
                .keys()
                .map(|id| Object::Reference(*id))
                .collect::<Vec<_>>(),
        );
        document
            .objects
            .insert(pages_id, Object::Dictionary(dictionary));
    }

    if let Ok(dictionary) = catalog_obj.as_dict() {
        let mut dictionary = dictionary.clone();
        dictionary.set("Pages", pages_id);
        dictionary.remove(b"Outlines");
        document
            .objects
            .insert(catalog_id, Object::Dictionary(dictionary));
    }

    document.trailer.set("Root", catalog_id);
    document.max_id = document.objects.len() as u32;
    document.renumber_objects();
    document.adjust_zero_pages();
    if let Some(n) = document.build_outline() {
        if let Ok(Object::Dictionary(ref mut dict)) = document.get_object_mut(catalog_id) {
            dict.set("Outlines", Object::Reference(n));
        }
    }
    document.compress();

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    document
        .save(output_path)
        .map_err(|e| AppError::Internal(format!("Zusammengefuegtes PDF konnte nicht gespeichert werden: {e}")))?;
    Ok(())
}
