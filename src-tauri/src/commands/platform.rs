#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
#[cfg(target_os = "macos")]
use std::os::raw::c_char;
use std::path::{Path, PathBuf};

use std::process::Command;

use rusqlite::{params, OptionalExtension};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::commands::documents::{import_bytes_core, import_files_core};
use crate::commands::security::{ensure_document_accessible, read_document_bytes_decrypted};
use crate::error::{AppError, AppResult};
use crate::models::ImportReport;
use crate::state::AppState;

#[cfg(target_os = "macos")]
extern "C" {
    fn docvault_macos_share_files(
        utf8_paths: *const *const c_char,
        count: i32,
        anchor_x: f64,
        anchor_y: f64,
    ) -> i32;
    fn docvault_macos_print_pdf(utf8_path: *const c_char, out_error: *mut *mut c_char) -> i32;
    fn docvault_macos_reveal_in_finder(utf8_path: *const c_char) -> i32;
    fn docvault_macos_open_file(utf8_path: *const c_char) -> i32;
    fn docvault_macos_clipboard_image_to_pdf(
        output_pdf_path: *const c_char,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_clipboard_text() -> *mut c_char;
    fn docvault_macos_platform_free(ptr: *mut c_char);
}

#[tauri::command]
pub fn share_documents(
    state: State<'_, AppState>,
    document_ids: Vec<i64>,
    anchor_x: f64,
    anchor_y: f64,
) -> AppResult<()> {
    if document_ids.is_empty() {
        return Err(AppError::Validation(
            "Keine Dokumente zum Teilen ausgewaehlt.".to_string(),
        ));
    }

    let paths = resolve_existing_vault_paths(&state, &document_ids, true)?;

    #[cfg(target_os = "macos")]
    {
        let c_strings: Vec<CString> = paths
            .iter()
            .filter_map(|p| p.to_str())
            .filter_map(|s| CString::new(s).ok())
            .collect();

        if c_strings.is_empty() {
            return Err(AppError::Validation(
                "Dateipfade konnten nicht fuer macOS Teilen vorbereitet werden.".to_string(),
            ));
        }

        let ptrs: Vec<*const c_char> = c_strings.iter().map(|s| s.as_ptr()).collect();
        let ok = unsafe {
            docvault_macos_share_files(ptrs.as_ptr(), ptrs.len() as i32, anchor_x, anchor_y)
        };
        if ok == 0 {
            return Err(AppError::Internal(
                "macOS Teilen-Menue konnte nicht geoeffnet werden.".to_string(),
            ));
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (anchor_x, anchor_y);
        if let Some(first) = paths.first() {
            let arg = format!("/select,{}", first.display());
            let _ = Command::new("explorer.exe").arg(arg).spawn();
        }
        Ok(())
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = (anchor_x, anchor_y);
        if let Some(first) = paths.first() {
            let dir = first.parent().unwrap_or(first);
            let _ = Command::new("xdg-open").arg(dir).spawn();
        }
        Ok(())
    }
}

/// Prints a document. On macOS, `.pdf` files open the native vector PDFKit print dialog
/// and return `"native_pdf"`; other formats return `"webview_print"` so the UI prints the clean paper view.
#[tauri::command]
pub fn print_document(state: State<'_, AppState>, document_id: i64) -> AppResult<String> {
    let paths = resolve_existing_vault_paths(&state, &[document_id], true)?;
    let path = &paths[0];

    let is_pdf = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);

    #[cfg(target_os = "macos")]
    if is_pdf {
        let path_str = path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger Dateipfad fuer PDF-Druck.".to_string())
        })?;
        let c_path = CString::new(path_str)
            .map_err(|_| AppError::Validation("Dateipfad enthaelt NUL-Byte.".to_string()))?;

        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let ok = unsafe { docvault_macos_print_pdf(c_path.as_ptr(), &mut err_ptr) };

        if !err_ptr.is_null() {
            let msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
            unsafe { docvault_macos_platform_free(err_ptr) };
            return Err(AppError::Internal(msg));
        }

        if ok == 0 {
            return Err(AppError::Internal(
                "macOS PDF-Druckdialog konnte nicht geoeffnet werden.".to_string(),
            ));
        }
        return Ok("native_pdf".to_string());
    }

    let _ = is_pdf;
    Ok("webview_print".to_string())
}

#[tauri::command]
pub fn reveal_document_in_finder(state: State<'_, AppState>, document_id: i64) -> AppResult<()> {
    let paths = resolve_existing_vault_paths(&state, &[document_id], false)?;
    let path = &paths[0];

    #[cfg(target_os = "macos")]
    {
        let path_str = path.to_str().ok_or_else(|| {
            AppError::Validation("Ungueltiger Dateipfad fuer Finder.".to_string())
        })?;
        let c_path = CString::new(path_str)
            .map_err(|_| AppError::Validation("Dateipfad enthaelt NUL-Byte.".to_string()))?;
        let ok = unsafe { docvault_macos_reveal_in_finder(c_path.as_ptr()) };
        if ok == 0 {
            return Err(AppError::Internal(
                "Datei konnte nicht im Finder angezeigt werden.".to_string(),
            ));
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let arg = format!("/select,{}", path.display());
        Command::new("explorer.exe")
            .arg(arg)
            .spawn()
            .map_err(|e| AppError::Internal(format!("Windows Explorer konnte nicht geoeffnet werden: {e}")))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let dir = path.parent().unwrap_or(path);
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| AppError::Internal(format!("Dateimanager konnte nicht geoeffnet werden: {e}")))?;
        Ok(())
    }
}

/// Exports a document's deadline (`due_date`) as a local RFC 5545 `.ics` calendar file
/// and optionally opens it directly in Apple Calendar (1-click handoff).
#[tauri::command]
pub fn export_deadline_ics(
    state: State<'_, AppState>,
    document_id: i64,
    open_in_calendar: Option<bool>,
    save_path: Option<String>,
) -> AppResult<String> {
    export_deadline_ics_core(
        &state,
        document_id,
        open_in_calendar.unwrap_or(true),
        save_path.as_deref(),
    )
}

pub fn export_deadline_ics_core(
    state: &AppState,
    document_id: i64,
    open_in_calendar: bool,
    save_path: Option<&str>,
) -> AppResult<String> {
    let storage = state.storage_snapshot();
    let (file_name, due_date, due_label, sender, summary, action_item, asn, folder_path): (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
        Option<String>,
    ) = {
        let conn = state.db.lock()?;
        conn.query_row(
            "SELECT d.file_name, d.due_date, d.due_label, d.sender, d.summary, d.action_item, d.asn, f.disk_path
             FROM documents d
             LEFT JOIN folders f ON f.id = d.folder_id
             WHERE d.id = ?1 AND d.deleted_at IS NULL",
            params![document_id],
            |r| {
                let fdisk: Option<String> = r.get(7)?;
                let rel = fdisk
                    .as_deref()
                    .map(|p| storage.relative_display_path(Path::new(p)));
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    rel,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Dokument #{document_id} nicht gefunden.")))?
    };

    let due_str = due_date.ok_or_else(|| {
        AppError::Validation(
            "Dieses Dokument hat noch kein Fristdatum. Setze zuerst eine Frist unter Metadaten."
                .to_string(),
        )
    })?;

    let start_date = chrono::NaiveDate::parse_from_str(&due_str, "%Y-%m-%d").map_err(|_| {
        AppError::Validation(format!("Ungueltiges Fristdatum '{due_str}'."))
    })?;
    let end_date = start_date
        .succ_opt()
        .unwrap_or(start_date);

    let dtstamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let dtstart = start_date.format("%Y%m%d").to_string();
    let dtend = end_date.format("%Y%m%d").to_string();
    let label = due_label.as_deref().unwrap_or("Frist");

    let event_title = match sender.as_deref() {
        Some(s) if !s.trim().is_empty() => format!("DocVault: {label} — {s} ({file_name})"),
        _ => format!("DocVault: {label} — {file_name}"),
    };

    let mut desc_lines = vec![format!("Dokument: {file_name}")];
    if let Some(a) = asn {
        desc_lines.push(format!("Archiv-Nr.: ASN-{a:04}"));
    }
    if let Some(fp) = folder_path {
        desc_lines.push(format!("Ordner: /{fp}"));
    }
    if let Some(act) = action_item {
        desc_lines.push(format!("Aufgabe: {act}"));
    }
    if let Some(sum) = summary {
        desc_lines.push(format!("Zusammenfassung: {sum}"));
    }

    let ics = format!(
        "BEGIN:VCALENDAR\r\n\
         VERSION:2.0\r\n\
         PRODID:-//DocVault//Lokale Dokumentenverwaltung//DE\r\n\
         CALSCALE:GREGORIAN\r\n\
         BEGIN:VEVENT\r\n\
         UID:docvault-doc-{document_id}-{dtstart}@local.docvault\r\n\
         DTSTAMP:{dtstamp}\r\n\
         DTSTART;VALUE=DATE:{dtstart}\r\n\
         DTEND;VALUE=DATE:{dtend}\r\n\
         SUMMARY:{}\r\n\
         DESCRIPTION:{}\r\n\
         BEGIN:VALARM\r\n\
         ACTION:DISPLAY\r\n\
         DESCRIPTION:Erinnerung in 3 Tagen: {}\r\n\
         TRIGGER:-P3D\r\n\
         END:VALARM\r\n\
         BEGIN:VALARM\r\n\
         ACTION:DISPLAY\r\n\
         DESCRIPTION:Heute fällig: {}\r\n\
         TRIGGER:-PT0M\r\n\
         END:VALARM\r\n\
         END:VEVENT\r\n\
         END:VCALENDAR\r\n",
        escape_ics_text(&event_title),
        escape_ics_text(&desc_lines.join("\n")),
        escape_ics_text(&event_title),
        escape_ics_text(&event_title),
    );

    let dest_path = match save_path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => PathBuf::from(custom),
        None => {
            let safe_stem: String = file_name
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .take(40)
                .collect();
            std::env::temp_dir().join(format!("DocVault_Frist_{document_id}_{safe_stem}.ics"))
        }
    };

    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&dest_path, ics)?;

    #[cfg(target_os = "macos")]
    if open_in_calendar {
        if let Some(s) = dest_path.to_str() {
            if let Ok(c_path) = CString::new(s) {
                let _ = unsafe { docvault_macos_open_file(c_path.as_ptr()) };
            }
        }
    }

    #[cfg(target_os = "windows")]
    if open_in_calendar {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd")
            .args(["/C", "start", "", &dest_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    if open_in_calendar {
        let _ = Command::new("xdg-open").arg(&dest_path).spawn();
    }

    Ok(dest_path.to_string_lossy().to_string())
}

fn escape_ics_text(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
}

fn resolve_existing_vault_paths(
    state: &AppState,
    document_ids: &[i64],
    decrypt_to_temp_if_encrypted: bool,
) -> AppResult<Vec<PathBuf>> {
    let storage = state.storage_snapshot();
    let mut seen = std::collections::HashSet::new();
    let mut items: Vec<(i64, String, PathBuf, bool)> = Vec::with_capacity(document_ids.len());

    for &doc_id in document_ids {
        if !seen.insert(doc_id) {
            continue;
        }
        ensure_document_accessible(state, doc_id)?;
        let (file_name, disk_path, is_encrypted): (String, String, bool) = {
            let conn = state.db.lock()?;
            conn.query_row(
                "SELECT file_name, disk_path, is_encrypted FROM documents WHERE id = ?1",
                params![doc_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Dokument #{doc_id} nicht gefunden.")))?
        };

        let path = PathBuf::from(disk_path);
        storage.ensure_within_vault(&path)?;
        if !path.exists() {
            return Err(AppError::NotFound(format!(
                "Datei existiert nicht auf der Platte: {}",
                path.display()
            )));
        }
        items.push((doc_id, file_name, path, is_encrypted));
    }

    let mut paths = Vec::with_capacity(items.len());
    for (doc_id, file_name, path, is_encrypted) in items {
        if is_encrypted && decrypt_to_temp_if_encrypted {
            let plain = read_document_bytes_decrypted(state, &path, true)?;
            let tmp_dir = std::env::temp_dir().join(format!(
                "docvault_decrypted_{}_{}",
                doc_id,
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
            std::fs::create_dir_all(&tmp_dir)?;
            let safe_name = Path::new(&file_name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Dokument.bin");
            let tmp_file = tmp_dir.join(safe_name);
            std::fs::write(&tmp_file, &plain)?;
            paths.push(tmp_file);
        } else {
            paths.push(path);
        }
    }

    Ok(paths)
}

// =========================================================================
// Paket 3: Clipboard Capture (Screenshot -> PDF / Text) & Local Apple Mail Import
// =========================================================================

/// Imports a screenshot/image (as 1-page PDF) OR plain text directly from the macOS clipboard.
#[tauri::command]
pub fn import_from_clipboard(
    state: State<'_, AppState>,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    import_from_clipboard_core(&state, target_folder_id)
}

pub fn import_from_clipboard_core(
    state: &AppState,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    #[cfg(target_os = "macos")]
    {
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
        let tmp_pdf = std::env::temp_dir().join(format!("Screenshot_{stamp}.pdf"));
        let c_out = CString::new(tmp_pdf.to_string_lossy().as_ref())
            .map_err(|_| AppError::Validation("Ungueltiger Temp-Pfad.".to_string()))?;

        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let has_img = unsafe { docvault_macos_clipboard_image_to_pdf(c_out.as_ptr(), &mut err_ptr) };
        if !err_ptr.is_null() {
            let msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
            unsafe { docvault_macos_platform_free(err_ptr) };
            return Err(AppError::Internal(msg));
        }

        if has_img > 0 && tmp_pdf.exists() {
            let report =
                import_files_core(state, &[tmp_pdf.to_string_lossy().to_string()], target_folder_id)?;
            let _ = std::fs::remove_file(&tmp_pdf);
            return Ok(report);
        }

        // Fall back to clipboard plain text
        let txt_ptr = unsafe { docvault_macos_clipboard_text() };
        if !txt_ptr.is_null() {
            let text = unsafe { CStr::from_ptr(txt_ptr).to_string_lossy().into_owned() };
            unsafe { docvault_macos_platform_free(txt_ptr) };
            if !text.trim().is_empty() {
                return import_bytes_core(
                    state,
                    &format!("Notiz_{stamp}.txt"),
                    text.as_bytes(),
                    target_folder_id,
                );
            }
        }

        Err(AppError::Validation(
            "Die macOS-Zwischenablage enthaelt aktuell weder ein Bild/Screenshot noch Text."
                .to_string(),
        ))
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
        let tmp_png = std::env::temp_dir().join(format!("docvault_clip_{stamp}.png"));
        let tmp_pdf = std::env::temp_dir().join(format!("Screenshot_{stamp}.pdf"));

        // 1. Try clipboard image via PowerShell System.Windows.Forms
        let img_script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             if ([System.Windows.Forms.Clipboard]::ContainsImage()) {{ \
               $img = [System.Windows.Forms.Clipboard]::GetImage(); \
               $img.Save('{}', [System.Drawing.Imaging.ImageFormat]::Png); \
               exit 0 \
             }} else {{ exit 1 }}",
            tmp_png.to_string_lossy().replace('\'', "''")
        );
        let img_ok = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &img_script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        if img_ok && tmp_png.exists() {
            let conv = crate::commands::vision::image_to_pdf_pure_rust(&tmp_png, &tmp_pdf);
            let _ = std::fs::remove_file(&tmp_png);
            conv?;
            let report =
                import_files_core(state, &[tmp_pdf.to_string_lossy().to_string()], target_folder_id)?;
            let _ = std::fs::remove_file(&tmp_pdf);
            return Ok(report);
        }

        // 2. Fallback to plain text from Windows clipboard
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-Clipboard -Raw"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                let text = String::from_utf8_lossy(&o.stdout).to_string();
                if !text.trim().is_empty() {
                    return import_bytes_core(
                        state,
                        &format!("Notiz_{stamp}.txt"),
                        text.as_bytes(),
                        target_folder_id,
                    );
                }
            }
        }

        Err(AppError::Validation(
            "Die Windows-Zwischenablage enthaelt aktuell weder ein Bild/Screenshot noch Text."
                .to_string(),
        ))
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
        let tmp_png = std::env::temp_dir().join(format!("docvault_clip_{stamp}.png"));
        let tmp_pdf = std::env::temp_dir().join(format!("Screenshot_{stamp}.pdf"));

        // 1. Try Wayland (`wl-paste`) or X11 (`xclip`) PNG clipboard image
        let img_bytes = Command::new("wl-paste")
            .args(["--no-newline", "--type", "image/png"])
            .output()
            .ok()
            .filter(|o| o.status.success() && !o.stdout.is_empty())
            .map(|o| o.stdout)
            .or_else(|| {
                Command::new("xclip")
                    .args(["-selection", "clipboard", "-t", "image/png", "-o"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success() && !o.stdout.is_empty())
                    .map(|o| o.stdout)
            });

        if let Some(bytes) = img_bytes {
            std::fs::write(&tmp_png, &bytes)?;
            let conv = crate::commands::vision::image_to_pdf_pure_rust(&tmp_png, &tmp_pdf);
            let _ = std::fs::remove_file(&tmp_png);
            conv?;
            let report =
                import_files_core(state, &[tmp_pdf.to_string_lossy().to_string()], target_folder_id)?;
            let _ = std::fs::remove_file(&tmp_pdf);
            return Ok(report);
        }

        // 2. Fallback to plain text via `wl-paste` or `xclip`
        let text_opt = Command::new("wl-paste")
            .args(["--no-newline"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .or_else(|| {
                Command::new("xclip")
                    .args(["-selection", "clipboard", "-o"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            });

        if let Some(text) = text_opt {
            if !text.trim().is_empty() {
                return import_bytes_core(
                    state,
                    &format!("Notiz_{stamp}.txt"),
                    text.as_bytes(),
                    target_folder_id,
                );
            }
        }

        Err(AppError::Validation(
            "Keine Bild- oder Textdaten in der Linux-Zwischenablage gefunden (benoetigt `wl-paste` oder `xclip`)."
                .to_string(),
        ))
    }
}

/// 100 % local Apple Mail import via local AppleScript (zero network calls from DocVault!):
/// Exports either a named local mailbox (e.g. "DocVault-Inbox") OR the currently selected messages
/// in Apple Mail as raw `.eml` files into DocVault (automatically importing & linking PDF attachments!).
#[tauri::command]
pub fn import_from_apple_mail(
    state: State<'_, AppState>,
    mailbox_name: Option<String>,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    import_from_apple_mail_core(&state, mailbox_name.as_deref(), target_folder_id)
}

pub fn import_from_apple_mail_core(
    state: &AppState,
    mailbox_name: Option<&str>,
    target_folder_id: Option<i64>,
) -> AppResult<ImportReport> {
    #[cfg(target_os = "macos")]
    {
        let tmp_dir = std::env::temp_dir().join(format!(
            "docvault_mail_import_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&tmp_dir)?;

        let mbox = mailbox_name.map(str::trim).unwrap_or("");
        let script = r#"on run argv
    set outDir to item 1 of argv
    set targetBox to item 2 of argv
    set exportedCount to 0
    tell application "Mail"
        set msgs to {}
        if targetBox is not "" then
            repeat with acc in accounts
                try
                    set mb to mailbox targetBox of acc
                    set msgs to msgs & (messages of mb)
                end try
            end repeat
            try
                set mbLocal to mailbox targetBox
                set msgs to msgs & (messages of mbLocal)
            end try
        else
            set msgs to selection
        end if
        if (count of msgs) is 0 then
            return "0"
        end if
        set limitCount to count of msgs
        if limitCount > 25 then set limitCount to 25
        repeat with i from 1 to limitCount
            set m to item i of msgs
            try
                set rawSrc to source of m
                set msgId to id of m
                set outPath to outDir & "/Mail_" & msgId & ".eml"
                set fRef to open for access (POSIX file outPath) with write permission
                set eof of fRef to 0
                write rawSrc to fRef as «class utf8»
                close access fRef
                set exportedCount to exportedCount + 1
            end try
        end repeat
    end tell
    return exportedCount as text
end run"#;

        let output = Command::new("/usr/bin/osascript")
            .args([
                "-e",
                script,
                tmp_dir.to_string_lossy().as_ref(),
                mbox,
            ])
            .output()
            .map_err(|e| AppError::Internal(format!("Apple Mail Abruf fehlgeschlagen: {e}")))?;

        if !output.status.success() {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(AppError::Validation(format!(
                "Apple Mail konnte nicht abgefragt werden (bitte Mail-Berechtigung pruefen): {}",
                stderr.trim()
            )));
        }

        let mut eml_paths: Vec<String> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&tmp_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("eml"))
                    .unwrap_or(false)
                {
                    eml_paths.push(p.to_string_lossy().to_string());
                }
            }
        }

        if eml_paths.is_empty() {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            return Err(AppError::Validation(if mbox.is_empty() {
                "Keine ausgewaehlten E-Mails in Apple Mail gefunden. Markiere zuerst eine oder mehrere E-Mails in Apple Mail oder ziehe sie per Drag & Drop hierher."
                    .to_string()
            } else {
                format!(
                    "Kein Postfach namens '{mbox}' mit E-Mails in Apple Mail gefunden."
                )
            }));
        }

        let report = import_files_core(state, &eml_paths, target_folder_id)?;
        let _ = std::fs::remove_dir_all(&tmp_dir);
        Ok(report)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, mailbox_name, target_folder_id);
        Err(AppError::Validation(
            "Direkter Apple-Mail-Abruf ist nur unter macOS verfuegbar. Tipp: Ziehe `.eml`-Dateien aus Thunderbird oder Outlook einfach per Drag & Drop in DocVault — inkl. automatischem Anhang-Import!"
                .to_string(),
        ))
    }
}

/// Opens or hides the compact floating Menu Bar Sorter Dropzone window (always-on-top).
pub fn toggle_sorter_window_inner(app: &AppHandle) -> AppResult<bool> {
    if let Some(win) = app.get_webview_window("sorter") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
            return Ok(false);
        } else {
            let _ = win.show();
            let _ = win.set_focus();
            return Ok(true);
        }
    }

    let win = WebviewWindowBuilder::new(
        app,
        "sorter",
        WebviewUrl::App("index.html?mode=sorter".into()),
    )
    .title("DocVault Sorter — Schnell-Ablage")
    .inner_size(360.0, 320.0)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .center()
    .build()
    .map_err(|e| AppError::Internal(format!("Sorter-Fenster konnte nicht geoeffnet werden: {e}")))?;

    let _ = win.show();
    let _ = win.set_focus();
    Ok(true)
}

#[tauri::command]
pub fn toggle_sorter_window(app: AppHandle) -> AppResult<bool> {
    toggle_sorter_window_inner(&app)
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> AppResult<()> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn notify_vault_changed(app: AppHandle, imported_count: usize) -> AppResult<()> {
    let _ = app.emit("docvault://sorter-imported", imported_count);
    Ok(())
}
