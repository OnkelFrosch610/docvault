pub mod eml;

#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::Read;
#[cfg(target_os = "macos")]
use std::os::raw::c_char;
use std::path::Path;
use std::sync::Arc;

use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use zip::ZipArchive;

use crate::error::{AppError, AppResult};

/// Max stored extracted text length (bytes) to keep SQLite and FTS5 responsive.
const MAX_EXTRACTED_CHARS: usize = 250_000;

#[derive(Debug, Clone)]
pub struct ExtractionOutcome {
    pub text: String,
    pub needs_ocr: bool,
}

/// Max pages processed by local OCR per PDF to keep scanning responsive and cool.
#[cfg(target_os = "macos")]
const MAX_OCR_PAGES: i32 = 25;

#[cfg(target_os = "macos")]
extern "C" {
    fn docvault_macos_ocr_pdf(
        utf8_path: *const c_char,
        max_pages: i32,
        out_error: *mut *mut c_char,
    ) -> *mut c_char;
    fn docvault_macos_ocr_free(ptr: *mut c_char);
    #[cfg(test)]
    pub(crate) fn docvault_macos_create_scan_pdf(
        utf8_path: *const c_char,
        utf8_text: *const c_char,
    ) -> i32;
}

/// Extensible OCR hook for scan-PDF support.
pub trait OcrProvider: Send + Sync {
    fn name(&self) -> &'static str;

    fn extract_from_pdf(&self, path: &Path) -> AppResult<Option<String>>;
}

/// Native local macOS Vision OCR provider (100% offline, hardware-accelerated via Apple Vision).
#[cfg(target_os = "macos")]
pub struct MacOsVisionOcrProvider;

#[cfg(target_os = "macos")]
impl OcrProvider for MacOsVisionOcrProvider {
    fn name(&self) -> &'static str {
        "macOS Vision OCR (de-DE, en-US)"
    }

    fn extract_from_pdf(&self, path: &Path) -> AppResult<Option<String>> {
        let path_str = path.to_str().ok_or_else(|| {
            AppError::Validation("PDF-Pfad enthaelt ungueltige Zeichen fuer macOS OCR.".to_string())
        })?;
        let c_path = CString::new(path_str).map_err(|_| {
            AppError::Validation("PDF-Pfad enthaelt NUL-Byte.".to_string())
        })?;

        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let text_ptr = unsafe { docvault_macos_ocr_pdf(c_path.as_ptr(), MAX_OCR_PAGES, &mut err_ptr) };

        if !err_ptr.is_null() {
            let err_msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
            unsafe {
                docvault_macos_ocr_free(err_ptr);
                if !text_ptr.is_null() {
                    docvault_macos_ocr_free(text_ptr);
                }
            }
            return Err(AppError::Internal(format!("macOS Vision OCR: {err_msg}")));
        }

        if text_ptr.is_null() {
            return Ok(None);
        }

        let extracted = unsafe { CStr::from_ptr(text_ptr).to_string_lossy().into_owned() };
        unsafe { docvault_macos_ocr_free(text_ptr) };

        let trimmed = extracted.trim();
        if trimmed.is_empty() {
            Ok(None)
        } else {
            Ok(Some(trimmed.to_string()))
        }
    }
}

/// Optional local Tesseract + Poppler (`pdftoppm`) OCR provider for Windows & Linux.
/// 100 % offline; silently returns `Ok(None)` when local tools are not installed.
#[cfg(not(target_os = "macos"))]
pub struct TesseractOcrProvider {
    available: bool,
}

#[cfg(not(target_os = "macos"))]
impl TesseractOcrProvider {
    pub fn detect() -> Self {
        let has_tess = std::process::Command::new("tesseract")
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let has_poppler = std::process::Command::new("pdftoppm")
            .arg("-v")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        Self {
            available: has_tess && has_poppler,
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl OcrProvider for TesseractOcrProvider {
    fn name(&self) -> &'static str {
        if self.available {
            "Tesseract OCR + Poppler (lokal, de/en)"
        } else {
            "Kein lokales OCR (optional: tesseract + pdftoppm installieren)"
        }
    }

    fn extract_from_pdf(&self, path: &Path) -> AppResult<Option<String>> {
        if !self.available {
            return Ok(None);
        }

        let tmp_dir = std::env::temp_dir().join(format!(
            "docvault_tess_ocr_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp_dir)?;

        let prefix = tmp_dir.join("page");
        let render_ok = std::process::Command::new("pdftoppm")
            .args([
                "-png",
                "-r",
                "200",
                "-f",
                "1",
                "-l",
                "25",
                path.to_str().unwrap_or_default(),
                prefix.to_str().unwrap_or_default(),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        if !render_ok {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Ok(None);
        }

        let mut pages: Vec<std::path::PathBuf> = std::fs::read_dir(&tmp_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
            })
            .collect();
        pages.sort();

        let mut parts: Vec<String> = Vec::new();
        for img in pages {
            let out = std::process::Command::new("tesseract")
                .args([img.to_str().unwrap_or_default(), "stdout", "-l", "deu+eng"])
                .output()
                .or_else(|_| {
                    std::process::Command::new("tesseract")
                        .args([img.to_str().unwrap_or_default(), "stdout"])
                        .output()
                });
            if let Ok(o) = out {
                if o.status.success() {
                    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if !s.is_empty() {
                        parts.push(s);
                    }
                }
            }
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
        let combined = parts.join("\n\n");
        if combined.trim().is_empty() {
            Ok(None)
        } else {
            Ok(Some(combined))
        }
    }
}

/// Fallback no-op OCR provider for tests or custom pipelines.
#[allow(dead_code)]
pub struct NoopOcrProvider;

impl OcrProvider for NoopOcrProvider {
    fn name(&self) -> &'static str {
        "none"
    }

    fn extract_from_pdf(&self, _path: &Path) -> AppResult<Option<String>> {
        Ok(None)
    }
}

/// Modular per-format text extractor trait.
pub trait TextExtractor: Send + Sync {
    fn supports(&self, ext: &str) -> bool;
    fn extract(&self, path: &Path, ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome>;
}

pub struct ExtractionPipeline {
    extractors: Vec<Box<dyn TextExtractor>>,
    ocr: Arc<dyn OcrProvider>,
}

impl ExtractionPipeline {
    pub fn with_default_extractors() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::with_ocr_provider(Arc::new(MacOsVisionOcrProvider))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self::with_ocr_provider(Arc::new(TesseractOcrProvider::detect()))
        }
    }

    pub fn ocr_provider_name(&self) -> &'static str {
        self.ocr.name()
    }

    pub fn with_ocr_provider(ocr: Arc<dyn OcrProvider>) -> Self {
        let extractors: Vec<Box<dyn TextExtractor>> = vec![
            Box::new(PlainTextExtractor),
            Box::new(EmlExtractor),
            Box::new(DocxExtractor),
            Box::new(OdtExtractor),
            Box::new(XlsxExtractor),
            Box::new(PdfExtractor),
        ];
        Self { extractors, ocr }
    }

    pub fn extract(&self, path: &Path) -> AppResult<ExtractionOutcome> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        for extractor in &self.extractors {
            if extractor.supports(&ext) {
                let mut outcome = extractor.extract(path, self.ocr.as_ref())?;
                outcome.text = normalize_extracted_text(&outcome.text);
                return Ok(outcome);
            }
        }

        Ok(ExtractionOutcome {
            text: String::new(),
            needs_ocr: false,
        })
    }
}

fn normalize_extracted_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut empty_streak = 0usize;

    for line in normalized.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            empty_streak += 1;
            if empty_streak <= 1 {
                lines.push(String::new());
            }
        } else {
            empty_streak = 0;
            lines.push(trimmed.to_string());
        }
    }

    let joined = lines.join("\n").trim().to_string();
    if joined.chars().count() > MAX_EXTRACTED_CHARS {
        joined.chars().take(MAX_EXTRACTED_CHARS).collect()
    } else {
        joined
    }
}

/// Extracts `.txt`, `.md`, and `.csv`.
struct PlainTextExtractor;

impl TextExtractor for PlainTextExtractor {
    fn supports(&self, ext: &str) -> bool {
        matches!(ext, "txt" | "md" | "csv")
    }

    fn extract(&self, path: &Path, _ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome> {
        let bytes = std::fs::read(path)?;
        let text = match String::from_utf8(bytes) {
            Ok(utf8) => utf8,
            Err(err) => {
                // Fallback for ISO-8859-1 / Windows-1252 German plain text files
                let raw = err.into_bytes();
                raw.into_iter().map(|b| b as char).collect()
            }
        };
        Ok(ExtractionOutcome {
            text,
            needs_ocr: false,
        })
    }
}

/// Extracts `.eml` RFC 5322 / MIME emails (100% local, zero network).
struct EmlExtractor;

impl TextExtractor for EmlExtractor {
    fn supports(&self, ext: &str) -> bool {
        ext == "eml"
    }

    fn extract(&self, path: &Path, _ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome> {
        let bytes = std::fs::read(path)?;
        let parsed = eml::parse_eml_bytes(&bytes);
        Ok(ExtractionOutcome {
            text: eml::format_eml_as_extracted_text(&parsed),
            needs_ocr: false,
        })
    }
}

/// Extracts `.docx` (OOXML Word documents).
struct DocxExtractor;

impl TextExtractor for DocxExtractor {
    fn supports(&self, ext: &str) -> bool {
        ext == "docx"
    }

    fn extract(&self, path: &Path, _ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome> {
        let file = File::open(path)?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| AppError::Internal(format!("DOCX-Archiv ungueltig: {e}")))?;

        let mut parts = Vec::new();

        // Collect headers, main document body, and footers in deterministic order
        let mut entry_names: Vec<String> = (0..archive.len())
            .filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string()))
            .filter(|name| {
                name == "word/document.xml"
                    || (name.starts_with("word/header") && name.ends_with(".xml"))
                    || (name.starts_with("word/footer") && name.ends_with(".xml"))
            })
            .collect();

        entry_names.sort_by_key(|name| {
            if name.starts_with("word/header") {
                (0, name.clone())
            } else if name == "word/document.xml" {
                (1, name.clone())
            } else {
                (2, name.clone())
            }
        });

        for name in entry_names {
            if let Ok(mut entry) = archive.by_name(&name) {
                let mut xml = String::new();
                if entry.read_to_string(&mut xml).is_ok() {
                    let extracted = extract_docx_xml(&xml);
                    if !extracted.trim().is_empty() {
                        parts.push(extracted);
                    }
                }
            }
        }

        Ok(ExtractionOutcome {
            text: parts.join("\n\n"),
            needs_ocr: false,
        })
    }
}

fn extract_docx_xml(xml: &str) -> String {
    let mut reader = XmlReader::from_str(xml);
    let mut out = String::new();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let local = e.local_name();
                if local.as_ref() == b"t" {
                    in_text = true;
                }
            }
            Ok(Event::Empty(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"tab" => out.push('\t'),
                    b"br" | b"cr" => out.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_text {
                    if let Ok(t) = e.unescape() {
                        out.push_str(&t);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"t" => in_text = false,
                    b"p" | b"tr" => out.push('\n'),
                    b"tc" => out.push('\t'),
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    out
}

/// Extracts `.odt` (OpenDocument Text).
struct OdtExtractor;

impl TextExtractor for OdtExtractor {
    fn supports(&self, ext: &str) -> bool {
        ext == "odt"
    }

    fn extract(&self, path: &Path, _ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome> {
        let file = File::open(path)?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| AppError::Internal(format!("ODT-Archiv ungueltig: {e}")))?;

        let mut xml = String::new();
        {
            let mut entry = archive
                .by_name("content.xml")
                .map_err(|e| AppError::Internal(format!("ODT content.xml fehlt: {e}")))?;
            entry.read_to_string(&mut xml)?;
        }

        let mut reader = XmlReader::from_str(&xml);
        let mut out = String::new();
        let mut text_depth = 0usize;

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    let local = e.local_name();
                    if matches!(local.as_ref(), b"p" | b"h" | b"span" | b"a") {
                        text_depth += 1;
                    }
                }
                Ok(Event::Empty(e)) => {
                    let local = e.local_name();
                    match local.as_ref() {
                        b"s" => out.push(' '),
                        b"tab" => out.push('\t'),
                        b"line-break" => out.push('\n'),
                        _ => {}
                    }
                }
                Ok(Event::Text(e)) => {
                    if text_depth > 0 {
                        if let Ok(t) = e.unescape() {
                            out.push_str(&t);
                        }
                    }
                }
                Ok(Event::End(e)) => {
                    let local = e.local_name();
                    match local.as_ref() {
                        b"p" | b"h" => {
                            text_depth = text_depth.saturating_sub(1);
                            out.push('\n');
                        }
                        b"span" | b"a" => {
                            text_depth = text_depth.saturating_sub(1);
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }

        Ok(ExtractionOutcome {
            text: out,
            needs_ocr: false,
        })
    }
}

/// Extracts `.xlsx` spreadsheets using `calamine`.
struct XlsxExtractor;

impl TextExtractor for XlsxExtractor {
    fn supports(&self, ext: &str) -> bool {
        ext == "xlsx"
    }

    fn extract(&self, path: &Path, _ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome> {
        let mut workbook = open_workbook_auto(path)
            .map_err(|e| AppError::Internal(format!("XLSX konnte nicht gelesen werden: {e}")))?;

        let sheet_names = workbook.sheet_names().to_vec();
        let mut out = String::new();

        for name in sheet_names {
            if let Ok(range) = workbook.worksheet_range(&name) {
                if !out.is_empty() {
                    out.push_str("\n\n");
                }
                out.push_str(&format!("[Tabellenblatt: {name}]\n"));
                for row in range.rows() {
                    let cells: Vec<String> = row
                        .iter()
                        .filter_map(|cell| match cell {
                            Data::Empty => None,
                            Data::String(s) => {
                                let t = s.trim();
                                if t.is_empty() {
                                    None
                                } else {
                                    Some(t.to_string())
                                }
                            }
                            other => Some(other.to_string()),
                        })
                        .collect();
                    if !cells.is_empty() {
                        out.push_str(&cells.join(" | "));
                        out.push('\n');
                    }
                }
            }
        }

        Ok(ExtractionOutcome {
            text: out,
            needs_ocr: false,
        })
    }
}

/// Extracts text-based `.pdf` files and delegates scan-only PDFs to the modular `OcrProvider`.
struct PdfExtractor;

impl TextExtractor for PdfExtractor {
    fn supports(&self, ext: &str) -> bool {
        ext == "pdf"
    }

    fn extract(&self, path: &Path, ocr: &dyn OcrProvider) -> AppResult<ExtractionOutcome> {
        let owned_path = path.to_path_buf();
        let extracted = std::panic::catch_unwind(move || pdf_extract::extract_text(&owned_path))
            .ok()
            .and_then(|res| res.ok())
            .unwrap_or_default();

        let visible_alnum = extracted
            .chars()
            .filter(|c| c.is_alphanumeric())
            .count();

        if visible_alnum < 20 {
            // Looks like a scanned PDF or empty text layer -> delegate to modular OCR hook
            if let Some(ocr_text) = ocr.extract_from_pdf(path)? {
                if !ocr_text.trim().is_empty() {
                    return Ok(ExtractionOutcome {
                        text: ocr_text,
                        needs_ocr: false,
                    });
                }
            }
            return Ok(ExtractionOutcome {
                text: extracted,
                needs_ocr: true,
            });
        }

        Ok(ExtractionOutcome {
            text: extracted,
            needs_ocr: false,
        })
    }
}
