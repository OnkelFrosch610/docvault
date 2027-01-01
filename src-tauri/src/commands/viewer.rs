use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;
use zip::ZipArchive;

use crate::commands::security::{ensure_document_accessible, read_document_bytes_decrypted};
use crate::error::{AppError, AppResult};
use crate::extractor::eml::parse_eml_bytes;
use crate::state::AppState;

const MAX_PDF_VIEW_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB safety cap
const MAX_SPREADSHEET_ROWS: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RichBlock {
    Heading {
        level: u8,
        runs: Vec<TextRun>,
    },
    Paragraph {
        runs: Vec<TextRun>,
    },
    ListItem {
        level: u8,
        runs: Vec<TextRun>,
    },
    Table {
        rows: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetData {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocumentViewerData {
    Pdf {
        base64_data: String,
        file_size: u64,
    },
    RichDoc {
        blocks: Vec<RichBlock>,
    },
    Spreadsheet {
        sheets: Vec<SheetData>,
    },
    Markdown {
        content: String,
    },
    Email {
        from: String,
        to: String,
        subject: String,
        date: String,
        body: String,
        attachments: Vec<String>,
    },
    PlainText {
        content: String,
    },
}

#[tauri::command]
pub fn get_document_viewer_data(
    state: State<'_, AppState>,
    document_id: i64,
) -> AppResult<DocumentViewerData> {
    get_document_viewer_data_core(&state, document_id)
}

pub fn get_document_viewer_data_core(
    state: &AppState,
    document_id: i64,
) -> AppResult<DocumentViewerData> {
    let is_encrypted = ensure_document_accessible(state, document_id)?;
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

    let storage = state.storage_snapshot();
    storage.ensure_within_vault(&disk_path)?;
    if !disk_path.exists() {
        return Err(AppError::NotFound(format!(
            "Datei auf der Platte nicht gefunden: {}",
            disk_path.display()
        )));
    }

    let ext = Path::new(&file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if is_encrypted {
        let decrypted_bytes = read_document_bytes_decrypted(state, &disk_path, true)?;
        return render_viewer_from_bytes(&decrypted_bytes, &file_name, &ext);
    }

    match ext.as_str() {
        "pdf" => load_pdf_viewer(&disk_path),
        "docx" => Ok(DocumentViewerData::RichDoc {
            blocks: parse_docx_blocks(&disk_path)?,
        }),
        "odt" => Ok(DocumentViewerData::RichDoc {
            blocks: parse_odt_blocks(&disk_path)?,
        }),
        "xlsx" => Ok(DocumentViewerData::Spreadsheet {
            sheets: parse_xlsx_sheets(&disk_path)?,
        }),
        "csv" => Ok(DocumentViewerData::Spreadsheet {
            sheets: vec![parse_csv_sheet(&disk_path, &file_name)?],
        }),
        "eml" => {
            let bytes = std::fs::read(&disk_path)?;
            Ok(build_email_viewer(&bytes))
        }
        "md" => Ok(DocumentViewerData::Markdown {
            content: read_text_lossy(&disk_path)?,
        }),
        _ => Ok(DocumentViewerData::PlainText {
            content: read_text_lossy(&disk_path)?,
        }),
    }
}

fn build_email_viewer(bytes: &[u8]) -> DocumentViewerData {
    let parsed = parse_eml_bytes(bytes);
    DocumentViewerData::Email {
        from: parsed.from,
        to: parsed.to,
        subject: parsed.subject,
        date: parsed.date,
        body: parsed.body,
        attachments: parsed.attachments.into_iter().map(|a| a.file_name).collect(),
    }
}

fn render_viewer_from_bytes(
    bytes: &[u8],
    file_name: &str,
    ext: &str,
) -> AppResult<DocumentViewerData> {
    match ext {
        "pdf" => {
            if bytes.len() as u64 > MAX_PDF_VIEW_BYTES {
                return Err(AppError::Validation(
                    "PDF ist groesser als 64 MB fuer die direkte Inline-Vorschau.".to_string(),
                ));
            }
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            Ok(DocumentViewerData::Pdf {
                base64_data: encoded,
                file_size: bytes.len() as u64,
            })
        }
        "eml" => Ok(build_email_viewer(bytes)),
        "md" => {
            let content = String::from_utf8_lossy(bytes)
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            Ok(DocumentViewerData::Markdown { content })
        }
        "txt" | "csv" => {
            let content = String::from_utf8_lossy(bytes)
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            if ext == "csv" {
                let tmp = std::env::temp_dir().join(format!(
                    "docvault_mem_{}.csv",
                    chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
                ));
                std::fs::write(&tmp, bytes)?;
                let sheet = parse_csv_sheet(&tmp, file_name);
                let _ = std::fs::remove_file(&tmp);
                Ok(DocumentViewerData::Spreadsheet {
                    sheets: vec![sheet?],
                })
            } else {
                Ok(DocumentViewerData::PlainText { content })
            }
        }
        "docx" | "odt" | "xlsx" => {
            // Brief temp decode for zip/calamine parsers, wiped immediately
            let tmp = std::env::temp_dir().join(format!(
                "docvault_mem_{}.{ext}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
            std::fs::write(&tmp, bytes)?;
            let res = match ext {
                "docx" => parse_docx_blocks(&tmp).map(|blocks| DocumentViewerData::RichDoc { blocks }),
                "odt" => parse_odt_blocks(&tmp).map(|blocks| DocumentViewerData::RichDoc { blocks }),
                _ => parse_xlsx_sheets(&tmp).map(|sheets| DocumentViewerData::Spreadsheet { sheets }),
            };
            let _ = std::fs::remove_file(&tmp);
            res
        }
        _ => Ok(DocumentViewerData::PlainText {
            content: String::from_utf8_lossy(bytes).into_owned(),
        }),
    }
}

fn load_pdf_viewer(path: &Path) -> AppResult<DocumentViewerData> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > MAX_PDF_VIEW_BYTES {
        return Err(AppError::Validation(
            "PDF ist groesser als 64 MB fuer die direkte Inline-Vorschau.".to_string(),
        ));
    }
    let bytes = std::fs::read(path)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(DocumentViewerData::Pdf {
        base64_data: encoded,
        file_size: meta.len(),
    })
}

fn read_text_lossy(path: &Path) -> AppResult<String> {
    let bytes = std::fs::read(path)?;
    let text = match String::from_utf8(bytes) {
        Ok(utf8) => utf8,
        Err(err) => err.into_bytes().into_iter().map(|b| b as char).collect(),
    };
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn parse_docx_blocks(path: &Path) -> AppResult<Vec<RichBlock>> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::Internal(format!("DOCX-Archiv konnte nicht gelesen werden: {e}")))?;

    let mut xml = String::new();
    {
        let mut entry = archive
            .by_name("word/document.xml")
            .map_err(|e| AppError::Internal(format!("word/document.xml fehlt: {e}")))?;
        entry.read_to_string(&mut xml)?;
    }

    let mut reader = XmlReader::from_str(&xml);
    let mut blocks: Vec<RichBlock> = Vec::new();

    let mut in_table = false;
    let mut current_table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row_cells: Vec<String> = Vec::new();
    let mut current_cell_text = String::new();
    let mut in_cell = false;

    let mut in_p = false;
    let mut in_p_pr = false;
    let mut heading_level: Option<u8> = None;
    let mut is_list_item = false;
    let mut list_level: u8 = 0;
    let mut current_runs: Vec<TextRun> = Vec::new();

    let mut in_r_pr = false;
    let mut run_bold = false;
    let mut run_italic = false;
    let mut run_underline = false;
    let mut in_t = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"tbl" => {
                        in_table = true;
                        current_table_rows.clear();
                    }
                    b"tr" if in_table => {
                        current_row_cells.clear();
                    }
                    b"tc" if in_table => {
                        in_cell = true;
                        current_cell_text.clear();
                    }
                    b"p" => {
                        in_p = true;
                        heading_level = None;
                        is_list_item = false;
                        list_level = 0;
                        current_runs.clear();
                    }
                    b"pPr" if in_p => in_p_pr = true,
                    b"numPr" if in_p_pr => is_list_item = true,
                    b"r" if in_p => {
                        run_bold = false;
                        run_italic = false;
                        run_underline = false;
                    }
                    b"rPr" if in_p => in_r_pr = true,
                    b"t" if in_p => in_t = true,
                    b"b" if in_r_pr => run_bold = !is_xml_attr_false(&e),
                    b"i" if in_r_pr => run_italic = !is_xml_attr_false(&e),
                    b"u" if in_r_pr => run_underline = !is_xml_attr_none(&e),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"pStyle" if in_p_pr => {
                        if let Some(style) = get_attr_value(&e, b"val") {
                            heading_level = detect_docx_heading_level(&style);
                        }
                    }
                    b"ilvl" if in_p_pr => {
                        if let Some(val) = get_attr_value(&e, b"val") {
                            list_level = val.parse::<u8>().unwrap_or(0).min(4);
                        }
                    }
                    b"b" if in_r_pr => run_bold = !is_xml_attr_false(&e),
                    b"i" if in_r_pr => run_italic = !is_xml_attr_false(&e),
                    b"u" if in_r_pr => run_underline = !is_xml_attr_none(&e),
                    b"br" | b"cr" if in_p => {
                        if in_cell {
                            current_cell_text.push('\n');
                        } else {
                            push_run(&mut current_runs, "\n", run_bold, run_italic, run_underline);
                        }
                    }
                    b"tab" if in_p => {
                        if in_cell {
                            current_cell_text.push(' ');
                        } else {
                            push_run(&mut current_runs, "    ", run_bold, run_italic, run_underline);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_t {
                    if let Ok(text) = e.unescape() {
                        if in_cell {
                            current_cell_text.push_str(&text);
                        } else {
                            push_run(&mut current_runs, &text, run_bold, run_italic, run_underline);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"t" => in_t = false,
                    b"rPr" => in_r_pr = false,
                    b"pPr" => in_p_pr = false,
                    b"p" => {
                        in_p = false;
                        if in_cell {
                            if !current_cell_text.is_empty() && !current_cell_text.ends_with('\n') {
                                current_cell_text.push('\n');
                            }
                        } else if !runs_are_empty(&current_runs) {
                            if let Some(level) = heading_level {
                                blocks.push(RichBlock::Heading {
                                    level,
                                    runs: std::mem::take(&mut current_runs),
                                });
                            } else if is_list_item {
                                blocks.push(RichBlock::ListItem {
                                    level: list_level,
                                    runs: std::mem::take(&mut current_runs),
                                });
                            } else {
                                blocks.push(RichBlock::Paragraph {
                                    runs: std::mem::take(&mut current_runs),
                                });
                            }
                        }
                    }
                    b"tc" if in_table => {
                        in_cell = false;
                        current_row_cells.push(current_cell_text.trim().to_string());
                        current_cell_text.clear();
                    }
                    b"tr" if in_table => {
                        if !current_row_cells.is_empty() {
                            current_table_rows.push(std::mem::take(&mut current_row_cells));
                        }
                    }
                    b"tbl" => {
                        in_table = false;
                        if !current_table_rows.is_empty() {
                            blocks.push(RichBlock::Table {
                                rows: std::mem::take(&mut current_table_rows),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    Ok(blocks)
}

fn parse_odt_blocks(path: &Path) -> AppResult<Vec<RichBlock>> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::Internal(format!("ODT-Archiv konnte nicht gelesen werden: {e}")))?;

    let mut xml = String::new();
    {
        let mut entry = archive
            .by_name("content.xml")
            .map_err(|e| AppError::Internal(format!("ODT content.xml fehlt: {e}")))?;
        entry.read_to_string(&mut xml)?;
    }

    let mut reader = XmlReader::from_str(&xml);
    let mut blocks: Vec<RichBlock> = Vec::new();

    let mut list_depth = 0usize;
    let mut in_table = false;
    let mut current_table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row_cells: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut current_cell_text = String::new();

    let mut in_heading: Option<u8> = None;
    let mut in_p = false;
    let mut current_runs: Vec<TextRun> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"list" => list_depth += 1,
                    b"table" => {
                        in_table = true;
                        current_table_rows.clear();
                    }
                    b"table-row" if in_table => current_row_cells.clear(),
                    b"table-cell" if in_table => {
                        in_cell = true;
                        current_cell_text.clear();
                    }
                    b"h" => {
                        let lvl = get_attr_value(&e, b"outline-level")
                            .and_then(|v| v.parse::<u8>().ok())
                            .unwrap_or(1)
                            .clamp(1, 4);
                        in_heading = Some(lvl);
                        current_runs.clear();
                    }
                    b"p" => {
                        in_p = true;
                        current_runs.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local = e.local_name();
                if in_p || in_heading.is_some() {
                    match local.as_ref() {
                        b"s" => {
                            if in_cell {
                                current_cell_text.push(' ');
                            } else {
                                push_run(&mut current_runs, " ", false, false, false);
                            }
                        }
                        b"tab" => {
                            if in_cell {
                                current_cell_text.push(' ');
                            } else {
                                push_run(&mut current_runs, "    ", false, false, false);
                            }
                        }
                        b"line-break" => {
                            if in_cell {
                                current_cell_text.push('\n');
                            } else {
                                push_run(&mut current_runs, "\n", false, false, false);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if in_p || in_heading.is_some() {
                    if let Ok(t) = e.unescape() {
                        if in_cell {
                            current_cell_text.push_str(&t);
                        } else {
                            push_run(&mut current_runs, &t, false, false, false);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let local = e.local_name();
                match local.as_ref() {
                    b"list" => list_depth = list_depth.saturating_sub(1),
                    b"h" => {
                        if let Some(level) = in_heading.take() {
                            if !in_cell && !runs_are_empty(&current_runs) {
                                blocks.push(RichBlock::Heading {
                                    level,
                                    runs: std::mem::take(&mut current_runs),
                                });
                            }
                        }
                    }
                    b"p" => {
                        in_p = false;
                        if in_cell {
                            if !current_cell_text.is_empty() && !current_cell_text.ends_with('\n') {
                                current_cell_text.push('\n');
                            }
                        } else if !runs_are_empty(&current_runs) {
                            if list_depth > 0 {
                                blocks.push(RichBlock::ListItem {
                                    level: (list_depth - 1).min(4) as u8,
                                    runs: std::mem::take(&mut current_runs),
                                });
                            } else {
                                blocks.push(RichBlock::Paragraph {
                                    runs: std::mem::take(&mut current_runs),
                                });
                            }
                        }
                    }
                    b"table-cell" if in_table => {
                        in_cell = false;
                        current_row_cells.push(current_cell_text.trim().to_string());
                        current_cell_text.clear();
                    }
                    b"table-row" if in_table => {
                        if !current_row_cells.is_empty() {
                            current_table_rows.push(std::mem::take(&mut current_row_cells));
                        }
                    }
                    b"table" => {
                        in_table = false;
                        if !current_table_rows.is_empty() {
                            blocks.push(RichBlock::Table {
                                rows: std::mem::take(&mut current_table_rows),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    Ok(blocks)
}

fn parse_xlsx_sheets(path: &Path) -> AppResult<Vec<SheetData>> {
    let mut workbook = open_workbook_auto(path)
        .map_err(|e| AppError::Internal(format!("XLSX konnte nicht geoeffnet werden: {e}")))?;

    let names = workbook.sheet_names().to_vec();
    let mut sheets = Vec::with_capacity(names.len());

    for name in names {
        if let Ok(range) = workbook.worksheet_range(&name) {
            let mut all_rows: Vec<Vec<String>> = Vec::new();
            let mut max_cols = 0usize;

            for row in range.rows() {
                let vals: Vec<String> = row
                    .iter()
                    .map(|cell| match cell {
                        Data::Empty => String::new(),
                        Data::String(s) => s.trim().to_string(),
                        other => other.to_string(),
                    })
                    .collect();

                if vals.iter().all(|v| v.is_empty()) {
                    continue;
                }
                max_cols = max_cols.max(vals.len());
                all_rows.push(vals);
            }

            if all_rows.is_empty() {
                sheets.push(SheetData {
                    name,
                    headers: Vec::new(),
                    rows: Vec::new(),
                    total_rows: 0,
                    truncated: false,
                });
                continue;
            }

            for row in &mut all_rows {
                row.resize(max_cols, String::new());
            }

            let headers = all_rows.remove(0);
            let total_rows = all_rows.len();
            let truncated = total_rows > MAX_SPREADSHEET_ROWS;
            if truncated {
                all_rows.truncate(MAX_SPREADSHEET_ROWS);
            }

            sheets.push(SheetData {
                name,
                headers,
                rows: all_rows,
                total_rows,
                truncated,
            });
        }
    }

    Ok(sheets)
}

fn parse_csv_sheet(path: &Path, file_name: &str) -> AppResult<SheetData> {
    let text = read_text_lossy(path)?;
    let first_line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");

    let semi_count = first_line.matches(';').count();
    let comma_count = first_line.matches(',').count();
    let tab_count = first_line.matches('\t').count();
    let delimiter = if tab_count > semi_count && tab_count > comma_count {
        '\t'
    } else if semi_count >= comma_count && semi_count > 0 {
        ';'
    } else {
        ','
    };

    let mut parsed_rows = parse_delimited_records(&text, delimiter);
    parsed_rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));

    if parsed_rows.is_empty() {
        return Ok(SheetData {
            name: file_name.to_string(),
            headers: Vec::new(),
            rows: Vec::new(),
            total_rows: 0,
            truncated: false,
        });
    }

    let max_cols = parsed_rows.iter().map(Vec::len).max().unwrap_or(0);
    for row in &mut parsed_rows {
        row.resize(max_cols, String::new());
    }

    let headers = parsed_rows.remove(0);
    let total_rows = parsed_rows.len();
    let truncated = total_rows > MAX_SPREADSHEET_ROWS;
    if truncated {
        parsed_rows.truncate(MAX_SPREADSHEET_ROWS);
    }

    Ok(SheetData {
        name: file_name.to_string(),
        headers,
        rows: parsed_rows,
        total_rows,
        truncated,
    })
}

fn parse_delimited_records(input: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            in_quotes = true;
        } else if c == delimiter {
            row.push(field.trim().to_string());
            field.clear();
        } else if c == '\n' {
            row.push(field.trim().to_string());
            field.clear();
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        rows.push(row);
    }

    rows
}

fn push_run(runs: &mut Vec<TextRun>, text: &str, bold: bool, italic: bool, underline: bool) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.bold == bold && last.italic == italic && last.underline == underline {
            last.text.push_str(text);
            return;
        }
    }
    runs.push(TextRun {
        text: text.to_string(),
        bold,
        italic,
        underline,
    });
}

fn runs_are_empty(runs: &[TextRun]) -> bool {
    runs.iter().all(|r| r.text.trim().is_empty())
}

fn get_attr_value(e: &quick_xml::events::BytesStart<'_>, local_name: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.local_name().as_ref() == local_name {
            if let Ok(val) = attr.unescape_value() {
                return Some(val.into_owned());
            }
        }
    }
    None
}

fn is_xml_attr_false(e: &quick_xml::events::BytesStart<'_>) -> bool {
    get_attr_value(e, b"val")
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "off"))
        .unwrap_or(false)
}

fn is_xml_attr_none(e: &quick_xml::events::BytesStart<'_>) -> bool {
    get_attr_value(e, b"val")
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "none" | "0" | "false"))
        .unwrap_or(false)
}

fn detect_docx_heading_level(style: &str) -> Option<u8> {
    let lower = style.to_ascii_lowercase();
    if lower == "title" || lower == "titel" {
        return Some(1);
    }
    if lower == "subtitle" || lower == "untertitel" {
        return Some(2);
    }
    for prefix in ["heading", "berschrift", "ueberschrift", "überschrift"] {
        if let Some(idx) = lower.find(prefix) {
            let rest = &lower[idx + prefix.len()..];
            let digit = rest.chars().find(|c| c.is_ascii_digit());
            if let Some(d) = digit {
                return Some((d as u8 - b'0').clamp(1, 4));
            }
            return Some(1);
        }
    }
    None
}
