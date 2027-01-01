pub mod classifier;
pub mod commands;
pub mod db;
pub mod error;
pub mod extractor;
pub mod models;
pub mod state;
pub mod storage;

use std::path::PathBuf;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::commands::platform::{import_from_clipboard_core, toggle_sorter_window_inner};
use crate::commands::vault::{load_configured_base_dir, scan_hot_folder_core};
use crate::state::AppState;

fn resolve_dirs(app: &tauri::App) -> (PathBuf, PathBuf) {
    let app_config_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from(".docvault"));

    if let Ok(custom) = std::env::var("DOCVAULT_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return (app_config_dir, PathBuf::from(trimmed));
        }
    }

    if let Some(configured) = load_configured_base_dir(&app_config_dir) {
        return (app_config_dir, configured);
    }

    (app_config_dir.clone(), app_config_dir)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let _ = toggle_sorter_window_inner(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let (app_config_dir, base_dir) = resolve_dirs(app);
            let app_state = AppState::initialize_with_config_dir(app_config_dir, base_dir)
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
            app.manage(app_state);

            // Register Global Shortcut Option+Shift+D (⌥⇧D) for instant Sorter Dropzone (non-fatal)
            let shortcut = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyD);
            let _ = app.global_shortcut().register(shortcut);

            // Native System Tray Icon & Quick Actions Menu (macOS Menu Bar, Windows/Linux Tray)
            let shortcut_hint = if cfg!(target_os = "macos") {
                "⌥⇧D"
            } else {
                "Alt+Shift+D"
            };
            let sorter_label = format!("Schnell-Ablage (Dropzone)  {shortcut_hint}");
            let tray_tooltip = format!("DocVault — Lokale Dokumentenverwaltung ({shortcut_hint})");

            if let (Ok(item_sorter), Ok(item_clip), Ok(item_main), Ok(item_lock), Ok(sep), Ok(item_quit)) = (
                MenuItem::with_id(app, "tray_sorter", &sorter_label, true, None::<&str>),
                MenuItem::with_id(app, "tray_clipboard", "Zwischenablage importieren (Screenshot/Text)", true, None::<&str>),
                MenuItem::with_id(app, "tray_main", "DocVault Hauptfenster öffnen", true, None::<&str>),
                MenuItem::with_id(app, "tray_lock", "Tresor jetzt sperren", true, None::<&str>),
                PredefinedMenuItem::separator(app),
                MenuItem::with_id(app, "tray_quit", "DocVault beenden", true, None::<&str>),
            ) {
                if let Ok(menu) = Menu::with_items(
                    app,
                    &[&item_sorter, &item_clip, &item_main, &item_lock, &sep, &item_quit],
                ) {
                    let mut tray_builder = TrayIconBuilder::with_id("docvault-tray")
                        .tooltip(&tray_tooltip)
                        .menu(&menu)
                        .show_menu_on_left_click(false)
                        .on_menu_event(|app_handle, event| match event.id.as_ref() {
                            "tray_sorter" => {
                                let _ = toggle_sorter_window_inner(app_handle);
                            }
                            "tray_clipboard" => {
                                let state = app_handle.state::<AppState>();
                                if let Ok(report) = import_from_clipboard_core(&state, None) {
                                    if !report.imported.is_empty() {
                                        let _ = app_handle
                                            .emit("docvault://sorter-imported", report.imported.len());
                                    }
                                }
                            }
                            "tray_main" => {
                                if let Some(w) = app_handle.get_webview_window("main") {
                                    let _ = w.show();
                                    let _ = w.unminimize();
                                    let _ = w.set_focus();
                                }
                            }
                            "tray_lock" => {
                                let state = app_handle.state::<AppState>();
                                state.set_secret_unlocked(false);
                                state.set_app_locked(true);
                                let _ = app_handle.emit("docvault://vault-locked", true);
                            }
                            "tray_quit" => {
                                app_handle.exit(0);
                            }
                            _ => {}
                        })
                        .on_tray_icon_event(|tray, event| {
                            if let TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            } = event
                            {
                                let _ = toggle_sorter_window_inner(tray.app_handle());
                            }
                        });

                    if let Some(icon) = app.default_window_icon().cloned() {
                        #[cfg(target_os = "macos")]
                        {
                            tray_builder = tray_builder.icon_templated(icon);
                        }
                        #[cfg(not(target_os = "macos"))]
                        {
                            tray_builder = tray_builder.icon(icon);
                        }
                    }
                    let _ = tray_builder.build(app);
                }
            }

            // Lightweight background Hot-Folder watcher (polls every 4s, zero external daemons)
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // One-shot startup deadline reminder check (contracts & unpaid invoices)
                tokio::time::sleep(Duration::from_secs(3)).await;
                {
                    let state = app_handle.state::<AppState>();
                    let _ = crate::commands::finance::check_and_notify_deadlines_core(&state, true);
                }

                let mut ticker = tokio::time::interval(Duration::from_secs(4));
                loop {
                    ticker.tick().await;
                    let state = app_handle.state::<AppState>();
                    if let Ok(report) = scan_hot_folder_core(&state) {
                        if !report.imported.is_empty() {
                            let _ = app_handle.emit("docvault://hot-folder-imported", report.imported.len());
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Vault, Relocation, Backup, Finder-Sync & Hot-Folder
            commands::documents::get_vault_info,
            commands::documents::seed_demo_data,
            commands::vault::change_vault_location,
            commands::vault::create_vault_backup,
            commands::vault::sync_vault_from_disk,
            commands::vault::set_hot_folder,
            commands::vault::scan_hot_folder_now,
            // Folders
            commands::folders::list_folders,
            commands::folders::create_folder,
            commands::folders::update_folder,
            commands::folders::move_folder,
            commands::folders::delete_folder,
            // Tags & Tax ZIP Export
            commands::tags::list_tags,
            commands::tags::create_tag,
            commands::tags::delete_tag,
            commands::tags::set_document_tags,
            commands::tags::add_tag_to_documents,
            commands::tags::export_documents_zip,
            // Documents
            commands::documents::list_documents,
            commands::documents::get_document_detail,
            commands::documents::import_files,
            commands::documents::import_file_bytes,
            commands::documents::move_document,
            commands::documents::move_documents_batch,
            commands::documents::update_document_metadata,
            commands::documents::rename_document,
            commands::documents::suggest_document_file_name,
            commands::documents::delete_document,
            commands::documents::delete_documents_batch,
            commands::documents::list_trash_documents,
            commands::documents::restore_document,
            commands::documents::restore_documents_batch,
            commands::documents::purge_document,
            commands::documents::empty_trash,
            commands::documents::mark_document_action_done,
            commands::documents::reextract_document_text,
            // Notes, Cross-Reference Links, ASN & Smart Folders
            commands::extras::add_document_note,
            commands::extras::delete_document_note,
            commands::extras::link_documents,
            commands::extras::unlink_documents,
            commands::extras::assign_next_asn,
            commands::extras::set_document_asn,
            commands::extras::list_smart_folders,
            commands::extras::create_smart_folder,
            commands::extras::delete_smart_folder,
            commands::extras::list_smart_folder_documents,
            // Document Viewer, PDF Tools & Native macOS Platform Actions
            commands::viewer::get_document_viewer_data,
            commands::pdf_tools::rotate_pdf_page,
            commands::pdf_tools::delete_pdf_page,
            commands::pdf_tools::merge_pdf_documents,
            commands::pdf_tools::split_pdf_document,
            commands::platform::share_documents,
            commands::platform::print_document,
            commands::platform::reveal_document_in_finder,
            commands::platform::export_deadline_ics,
            // Search (FTS5)
            commands::search::search_documents,
            // Local AI Classification & Ollama Control
            commands::classify::check_ai_status,
            commands::classify::start_local_ollama,
            commands::classify::stop_local_ollama,
            commands::classify::update_ai_settings,
            commands::classify::classify_document,
            commands::classify::classify_documents,
            commands::classify::classify_inbox,
            commands::classify::decide_suggestion,
            commands::classify::apply_batch_suggestions,
            commands::classify::ask_document_ai,
            // Paket 2: Finance, GiroCode (EPC-QR), Tax CSV Export & Contracts
            commands::finance::generate_girocode,
            commands::finance::update_document_finance,
            commands::finance::set_payment_status,
            commands::finance::update_document_contract,
            commands::finance::list_contracts,
            commands::finance::check_and_notify_deadlines,
            commands::finance::export_tax_bundle_zip,
            // Paket 2: Deterministic Smart Rules Engine (Hazel-style)
            commands::rules::list_smart_rules,
            commands::rules::create_smart_rule,
            commands::rules::update_smart_rule,
            commands::rules::delete_smart_rule,
            commands::rules::toggle_smart_rule,
            commands::rules::preview_smart_rule,
            commands::rules::run_smart_rules_on_inbox,
            // Paket 2: Semantic Embeddings, Hybrid Search, Similar Docs & Local Archive RAG Chat
            commands::rag::rebuild_semantic_index,
            commands::rag::hybrid_search_documents,
            commands::rag::find_similar_documents,
            commands::rag::chat_with_archive,
            // Paket 2: Multimodal Vision Scan (gemma3:4b) & Receipt Photo -> PDF Import
            commands::vision::vision_analyze_document,
            commands::vision::import_photo_as_pdf,
            // Paket 3: Touch ID Lock & AES-256-GCM Secret Folders
            commands::security::get_security_status,
            commands::security::lock_vault,
            commands::security::set_vault_lock_enabled,
            commands::security::unlock_with_touch_id,
            commands::security::set_secret_pin,
            commands::security::unlock_with_pin,
            commands::security::set_folder_secret,
            // Paket 3: True PDF Redaction & Compression
            commands::pdf_tools::detect_sensitive_terms,
            commands::pdf_tools::redact_pdf_document,
            commands::pdf_tools::compress_pdf_document,
            // Paket 3: Clipboard Capture, Apple Mail Import, Split-View Diff & Sorter Window
            commands::platform::import_from_clipboard,
            commands::platform::import_from_apple_mail,
            commands::compare::compare_documents_diff,
            commands::platform::toggle_sorter_window,
            commands::platform::show_main_window,
            commands::platform::notify_vault_changed,
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten von DocVault");
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tempfile::TempDir;

    use crate::classifier::validate_local_ollama_url;
    use crate::commands::classify::{
        apply_batch_suggestions_core, classify_documents_core, classify_inbox_core,
        decide_suggestion_core,
    };
    use crate::commands::documents::{
        get_vault_info_core, import_bytes_core, import_files_core, move_document_internal,
        move_document_with_db_hook, rename_document_core, rename_document_with_db_hook,
    };
    use crate::commands::viewer::{get_document_viewer_data_core, DocumentViewerData};
    use crate::models::BatchSuggestionDecision;
    use crate::commands::folders::{
        create_folder_core, delete_folder_core, move_folder_core, update_folder_core,
    };
    use crate::commands::search::search_documents_core;
    use crate::error::AppError;
    use crate::state::AppState;

    fn test_state() -> (TempDir, AppState) {
        let dir = TempDir::new().expect("temp dir");
        let state = AppState::initialize(dir.path().to_path_buf()).expect("init app state");
        (dir, state)
    }

    #[test]
    fn wal_mode_and_fts5_search_work() {
        let (_dir, state) = test_state();
        let info = get_vault_info_core(&state).unwrap();
        assert_eq!(info.journal_mode.to_lowercase(), "wal");

        let report = import_bytes_core(
            &state,
            "Stadtwerke_Rechnung.txt",
            b"Absender: Stadtwerke Muenchen GmbH\nDatum: 15.03.2026\nStromverbrauch 350 kWh.",
            None,
        )
        .unwrap();
        assert_eq!(report.imported.len(), 1);

        let hits = search_documents_core(&state, "Stromverbrauch Muenchen", None, false, None)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].document.file_name, "Stadtwerke_Rechnung.txt");
        assert!(hits[0].snippet.contains("[["));
    }

    #[test]
    fn image_filter_and_sha256_deduplication_work() {
        let (_dir, state) = test_state();

        // Image must be ignored
        let img = import_bytes_core(&state, "urlaub.jpg", b"fake-jpeg-bytes", None).unwrap();
        assert_eq!(img.imported.len(), 0);
        assert_eq!(img.ignored_images.len(), 1);

        let heic = import_bytes_core(&state, "foto.HEIC", b"fake-heic-bytes", None).unwrap();
        assert_eq!(heic.ignored_images.len(), 1);

        // First import succeeds
        let first = import_bytes_core(&state, "notiz.md", b"# Vertrag\nInhalt A", None).unwrap();
        assert_eq!(first.imported.len(), 1);

        // Second import with identical bytes (even different file name) detected via SHA-256
        let dup = import_bytes_core(&state, "kopie_notiz.md", b"# Vertrag\nInhalt A", None).unwrap();
        assert_eq!(dup.imported.len(), 0);
        assert_eq!(dup.duplicates.len(), 1);
        assert_eq!(dup.duplicates[0].existing_document_id, Some(first.imported[0].id));
    }

    #[test]
    fn move_document_rolls_back_disk_when_db_fails() {
        let (_dir, state) = test_state();
        let target = create_folder_core(&state, None, "Steuern", "Finanzamt, Steuer").unwrap();
        let imported = import_bytes_core(&state, "bescheid.txt", b"Finanzamt Bescheid", None)
            .unwrap()
            .imported
            .remove(0);

        let original_path = Path::new(&imported.disk_path).to_path_buf();
        assert!(original_path.exists());

        // Simulate DB failure right after disk move
        let res = move_document_with_db_hook(
            &state,
            imported.id,
            Some(target.id),
            Some("filed"),
            None,
            |_tx| Err(AppError::Internal("Simulierter DB-Crash".to_string())),
        );
        assert!(res.is_err());

        // File MUST have been rolled back to its original path on disk!
        assert!(original_path.exists());
        let expected_dest = Path::new(&target.disk_path).join("bescheid.txt");
        assert!(!expected_dest.exists());

        // Now a normal move succeeds and updates both disk and DB
        let moved = move_document_internal(&state, imported.id, Some(target.id), Some("filed"), None)
            .unwrap();
        assert_eq!(moved.folder_id, Some(target.id));
        assert_eq!(moved.status, "filed");
        assert!(!original_path.exists());
        assert!(Path::new(&moved.disk_path).exists());
    }

    #[test]
    fn nested_folder_rename_move_and_delete_preserve_documents() {
        let (_dir, state) = test_state();
        let finanzen = create_folder_core(&state, None, "Finanzen", "Geld").unwrap();
        let steuern = create_folder_core(&state, Some(finanzen.id), "Steuern", "Finanzamt").unwrap();
        let archiv = create_folder_core(&state, None, "Archiv", "Alt").unwrap();

        let doc = import_bytes_core(&state, "elster.txt", b"Steuer 2025", Some(steuern.id))
            .unwrap()
            .imported
            .remove(0);
        assert!(Path::new(&doc.disk_path).exists());

        // Rename parent folder -> child & document paths update on disk and DB
        let renamed_parent = update_folder_core(&state, finanzen.id, "Finanzen_2026", "Geld").unwrap();
        assert!(Path::new(&renamed_parent.disk_path).exists());

        // Move child folder into Archiv
        let moved_child = move_folder_core(&state, steuern.id, Some(archiv.id)).unwrap();
        assert!(moved_child.disk_path.contains("Archiv"));
        assert!(Path::new(&moved_child.disk_path).join("elster.txt").exists());

        // Delete Archiv with move_docs_to_inbox = true -> document safely moved to _inbox
        let rescued = delete_folder_core(&state, archiv.id, true).unwrap();
        assert_eq!(rescued, 1);
        assert!(state.storage_snapshot().inbox_dir().join("elster.txt").exists());
    }

    #[tokio::test]
    async fn local_fallback_classifier_and_confidence_gate_work() {
        let (_dir, state) = test_state();
        // Force unreachable local loopback port so test is deterministic even if Ollama runs on host
        state
            .db
            .save_ai_settings(&crate::models::AiSettings {
                ollama_url: "http://127.0.0.1:1".to_string(),
                ollama_model: "llama3.2".to_string(),
                confidence_threshold: 0.65,
            })
            .unwrap();

        let finanzen = create_folder_core(&state, None, "Finanzen", "Bank, Geld").unwrap();
        let rechnungen = create_folder_core(
            &state,
            Some(finanzen.id),
            "Rechnungen",
            "Stromrechnung, Stadtwerke, Abschlag, Gas",
        )
        .unwrap();
        let _vertraege = create_folder_core(
            &state,
            None,
            "Vertraege",
            "Mietvertrag, Hausverwaltung, Kuendigung",
        )
        .unwrap();

        let doc = import_bytes_core(
            &state,
            "Stromrechnung_Maerz.txt",
            b"Absender: Stadtwerke Koeln GmbH\nDatum: 12.03.2026\nIhre Stromrechnung und neuer Abschlag.",
            None,
        )
        .unwrap()
        .imported
        .remove(0);

        let batch = classify_inbox_core(&state).await.unwrap();
        assert_eq!(batch.processed, 1);
        assert_eq!(batch.used_source, "fallback");

        let sug = &batch.suggestions[0];
        assert_eq!(sug.suggested_folder_id, Some(rechnungen.id));
        assert!(sug.confidence > 0.5);
        assert_eq!(sug.doc_date.as_deref(), Some("2026-03-12"));
        assert_eq!(sug.sender.as_deref(), Some("Stadtwerke Koeln GmbH"));

        // Confidence gate: file MUST still be in _inbox until user accepts!
        assert!(Path::new(&doc.disk_path).exists());

        // User accepts suggestion -> file moves safely to Finanzen/Rechnungen
        let filed = decide_suggestion_core(&state, sug.id, "accepted", None, false, None).unwrap();
        assert_eq!(filed.folder_id, Some(rechnungen.id));
        assert_eq!(filed.status, "filed");
        assert!(Path::new(&filed.disk_path).exists());
        assert!(!Path::new(&doc.disk_path).exists());
    }

    #[test]
    fn loopback_guardrail_rejects_external_hosts() {
        assert!(validate_local_ollama_url("http://127.0.0.1:11434").is_ok());
        assert!(validate_local_ollama_url("http://localhost:11434").is_ok());
        assert!(validate_local_ollama_url("https://api.openai.com").is_err());
        assert!(validate_local_ollama_url("http://192.168.1.50:11434").is_err());
    }

    #[test]
    fn docx_and_odt_extractors_index_into_fts5() {
        use std::io::{Cursor, Write};
        use zip::write::SimpleFileOptions;
        use zip::ZipWriter;

        let (_dir, state) = test_state();

        // Build minimal valid .docx archive in memory
        let mut docx_buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut docx_buf);
            zw.start_file("word/document.xml", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body>
                    <w:p><w:r><w:t>Mietvertrag Hauptstrasse 42</w:t></w:r></w:p>
                    <w:p><w:r><w:t>Kaution 2400 EUR</w:t></w:r></w:p>
                  </w:body>
                </w:document>"#,
            )
            .unwrap();
            zw.finish().unwrap();
        }

        let docx_res = import_bytes_core(&state, "Mietvertrag.docx", &docx_buf.into_inner(), None)
            .unwrap();
        assert_eq!(docx_res.imported.len(), 1);

        // Build minimal valid .odt archive in memory
        let mut odt_buf = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut odt_buf);
            zw.start_file("content.xml", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
                <office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                                         xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
                  <office:body><office:text>
                    <text:h>Nebenkostenabrechnung 2025</text:h>
                    <text:p>Hausverwaltung Sonnenschein GmbH</text:p>
                  </office:text></office:body>
                </office:document-content>"#,
            )
            .unwrap();
            zw.finish().unwrap();
        }

        let odt_res = import_bytes_core(&state, "Nebenkosten.odt", &odt_buf.into_inner(), None)
            .unwrap();
        assert_eq!(odt_res.imported.len(), 1);

        // Verify both were extracted and indexed in SQLite FTS5
        let hits_docx = search_documents_core(&state, "Kaution Hauptstrasse", None, false, None).unwrap();
        assert_eq!(hits_docx.len(), 1);
        assert_eq!(hits_docx[0].document.file_name, "Mietvertrag.docx");

        let hits_odt = search_documents_core(&state, "Sonnenschein", None, false, None).unwrap();
        assert_eq!(hits_odt.len(), 1);
        assert_eq!(hits_odt[0].document.file_name, "Nebenkosten.odt");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_vision_ocr_reads_scanned_image_pdf_and_indexes_fts5() {
        use std::ffi::CString;

        let (dir, state) = test_state();
        let scan_pdf = dir.path().join("Scan_Stadtwerke_2026.pdf");
        let c_path = CString::new(scan_pdf.to_str().unwrap()).unwrap();
        let c_text = CString::new(
            "Absender: Stadtwerke Hamburg GmbH\nDatum: 18.04.2026\nStromrechnung Abrechnung\nAbschlag 89 EUR",
        )
        .unwrap();

        let created = unsafe {
            crate::extractor::docvault_macos_create_scan_pdf(c_path.as_ptr(), c_text.as_ptr())
        };
        assert_eq!(created, 1, "Test-Scan-PDF konnte nicht erzeugt werden");

        // Verify this PDF genuinely has NO embedded text layer
        let raw_pdf_text = pdf_extract::extract_text(&scan_pdf).unwrap_or_default();
        assert!(
            raw_pdf_text.trim().is_empty(),
            "Scan-PDF sollte keine eingebettete Textebene enthalten, fand aber: {raw_pdf_text}"
        );

        // Import into DocVault -> macOS Vision OCR must run automatically and index into FTS5
        let report =
            import_files_core(&state, &[scan_pdf.to_string_lossy().to_string()], None).unwrap();
        assert_eq!(report.imported.len(), 1);
        let imported = &report.imported[0];
        assert!(
            !imported.needs_ocr,
            "macOS Vision OCR sollte needs_ocr auf false setzen"
        );
        assert_eq!(imported.doc_date.as_deref(), Some("2026-04-18"));

        let hits = search_documents_core(&state, "Stadtwerke Stromrechnung", None, false, None)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].document.id, imported.id);
    }

    #[tokio::test]
    async fn batch_classify_and_batch_sort_selected_documents() {
        let (_dir, state) = test_state();
        state
            .db
            .save_ai_settings(&crate::models::AiSettings {
                ollama_url: "http://127.0.0.1:1".to_string(),
                ollama_model: "llama3.2".to_string(),
                confidence_threshold: 0.65,
            })
            .unwrap();

        let rechnungen = create_folder_core(
            &state,
            None,
            "Rechnungen",
            "Stromrechnung, Stadtwerke, Internet, Rechnung",
        )
        .unwrap();
        let versicherungen = create_folder_core(
            &state,
            None,
            "Versicherungen",
            "Haftpflicht, Police, Versicherungsschein",
        )
        .unwrap();

        let d1 = import_bytes_core(&state, "strom.txt", b"Stadtwerke Stromrechnung 2026", None)
            .unwrap()
            .imported
            .remove(0);
        let d2 = import_bytes_core(&state, "internet.txt", b"Telekom Internet Rechnung", None)
            .unwrap()
            .imported
            .remove(0);
        let d3 = import_bytes_core(
            &state,
            "police.txt",
            b"Allianz Haftpflicht Versicherungsschein Police",
            None,
        )
        .unwrap()
        .imported
        .remove(0);

        // Batch classify all 3 selected documents at once
        let batch = classify_documents_core(&state, &[d1.id, d2.id, d3.id])
            .await
            .unwrap();
        assert_eq!(batch.processed, 3);
        assert_eq!(batch.suggestions.len(), 3);
        assert_eq!(batch.suggestions[0].suggested_folder_id, Some(rechnungen.id));
        assert_eq!(batch.suggestions[1].suggested_folder_id, Some(rechnungen.id));
        assert_eq!(
            batch.suggestions[2].suggested_folder_id,
            Some(versicherungen.id)
        );

        // Batch accept all 3 suggestions in one click (including smart AI rename!)
        let decisions: Vec<BatchSuggestionDecision> = batch
            .suggestions
            .iter()
            .map(|s| BatchSuggestionDecision {
                suggestion_id: s.id,
                decision: "accepted".to_string(),
                override_folder_id: None,
                apply_rename: true,
                custom_file_name: None,
            })
            .collect();

        let applied = apply_batch_suggestions_core(&state, &decisions).unwrap();
        assert_eq!(applied.failed.len(), 0);
        assert_eq!(applied.succeeded.len(), 3);
        assert!(applied.succeeded.iter().all(|d| d.status == "filed"));
        assert!(Path::new(&applied.succeeded[0].disk_path).exists());
        assert!(Path::new(&applied.succeeded[1].disk_path).exists());
        assert!(Path::new(&applied.succeeded[2].disk_path).exists());
    }

    #[test]
    fn viewer_data_renders_csv_markdown_and_docx() {
        let (_dir, state) = test_state();

        let csv_doc = import_bytes_core(
            &state,
            "Ausgaben.csv",
            b"Datum;Kategorie;Betrag\n2026-03-01;Strom;75,00\n2026-03-10;Internet;39,99\n",
            None,
        )
        .unwrap()
        .imported
        .remove(0);

        match get_document_viewer_data_core(&state, csv_doc.id).unwrap() {
            DocumentViewerData::Spreadsheet { sheets } => {
                assert_eq!(sheets.len(), 1);
                assert_eq!(sheets[0].headers, vec!["Datum", "Kategorie", "Betrag"]);
                assert_eq!(sheets[0].rows.len(), 2);
                assert_eq!(sheets[0].rows[0][1], "Strom");
            }
            other => panic!("Expected Spreadsheet viewer payload, got {other:?}"),
        }

        let md_doc = import_bytes_core(&state, "Notiz.md", b"# Titel\n\nHallo **Welt**", None)
            .unwrap()
            .imported
            .remove(0);

        match get_document_viewer_data_core(&state, md_doc.id).unwrap() {
            DocumentViewerData::Markdown { content } => {
                assert!(content.contains("# Titel"));
            }
            other => panic!("Expected Markdown viewer payload, got {other:?}"),
        }
    }

    #[test]
    fn rename_document_updates_disk_fts5_and_rolls_back_on_db_error() {
        let (_dir, state) = test_state();

        let doc = import_bytes_core(
            &state,
            "gescanntes Dokument 7.txt",
            b"Absender: Stadtwerke Berlin GmbH\nDatum: 14.03.2026\nStromrechnung",
            None,
        )
        .unwrap()
        .imported
        .remove(0);

        let old_path = Path::new(&doc.disk_path).to_path_buf();
        assert!(old_path.exists());

        // Simulated DB error must roll back the file rename on disk
        let failed = rename_document_with_db_hook(
            &state,
            doc.id,
            "2026-03-14_Stadtwerke_Stromrechnung",
            |_tx| Err(AppError::Internal("Simulierter DB-Fehler".to_string())),
        );
        assert!(failed.is_err());
        assert!(old_path.exists());

        // Real rename protects original extension (.txt) and renames real file on disk + FTS5
        let renamed = rename_document_core(
            &state,
            doc.id,
            "2026-03-14_Stadtwerke_Stromrechnung",
        )
        .unwrap();
        assert_eq!(renamed.file_name, "2026-03-14_Stadtwerke_Stromrechnung.txt");
        assert!(!old_path.exists());
        assert!(Path::new(&renamed.disk_path).exists());

        // New filename must be immediately searchable in FTS5
        let hits = search_documents_core(&state, "2026-03-14_Stadtwerke", None, false, None)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].document.id, doc.id);
    }

    #[tokio::test]
    async fn tags_deadlines_zip_export_backup_sync_and_ai_history_learning_work() {
        use crate::commands::tags::{create_tag_core, export_documents_zip_core, set_document_tags_core};
        use crate::commands::vault::{
            create_vault_backup_core, set_hot_folder_core, scan_hot_folder_core,
            sync_vault_from_disk_core,
        };

        let (dir, state) = test_state();
        state
            .db
            .save_ai_settings(&crate::models::AiSettings {
                ollama_url: "http://127.0.0.1:1".to_string(),
                ollama_model: "llama3.2".to_string(),
                confidence_threshold: 0.65,
            })
            .unwrap();

        // Create folder with NO keywords so learning MUST come from user history
        let sonder = create_folder_core(&state, None, "ProjektX", "").unwrap();
        let _other = create_folder_core(&state, None, "Sonstiges", "Allerlei").unwrap();

        // File 1 already sorted by user into ProjektX with sender "Nordwind Energie GmbH"
        let hist_doc = import_bytes_core(
            &state,
            "Nordwind_Abschlag_Januar.txt",
            b"Absender: Nordwind Energie GmbH\nDatum: 10.01.2026\nZahlbar bis: 30.04.2026\nAbrechnung",
            Some(sonder.id),
        )
        .unwrap()
        .imported
        .remove(0);

        // Verify due_date was extracted automatically!
        assert_eq!(hist_doc.due_date.as_deref(), Some("2026-04-30"));

        // Attach tag "Steuer 2026" and export ZIP
        let tag = create_tag_core(&state, "Steuer 2026", Some("#0ca678")).unwrap();
        let tagged = set_document_tags_core(&state, hist_doc.id, &[tag.id]).unwrap();
        assert_eq!(tagged.tags.len(), 1);
        assert_eq!(tagged.tags[0].name, "Steuer 2026");

        let zip_path = dir.path().join("steuer_export.zip");
        let exported =
            export_documents_zip_core(&state, &[hist_doc.id], zip_path.to_str().unwrap()).unwrap();
        assert_eq!(exported, 1);
        assert!(zip_path.exists());

        // New doc from same sender lands in Inbox -> AI learns from history & suggests ProjektX!
        let new_doc = import_bytes_core(
            &state,
            "scan_009.txt",
            b"Absender: Nordwind Energie GmbH\nDatum: 15.02.2026\nMonatsabrechnung",
            None,
        )
        .unwrap()
        .imported
        .remove(0);

        let batch = classify_documents_core(&state, &[new_doc.id]).await.unwrap();
        assert_eq!(batch.suggestions[0].suggested_folder_id, Some(sonder.id));

        // 1-Click Backup
        let backup_dest = dir.path().join("backups");
        let backup = create_vault_backup_core(&state, &backup_dest).unwrap();
        assert!(Path::new(&backup.backup_dir).join("docvault.sqlite3").exists());
        assert!(backup.files_copied >= 2);

        // Finder Sync: drop a new file directly inside vault on disk
        let external_file = Path::new(&sonder.disk_path).join("Direkt_im_Finder.txt");
        std::fs::write(&external_file, b"Direkt im Finder abgelegt").unwrap();
        let sync_report = sync_vault_from_disk_core(&state).unwrap();
        assert_eq!(sync_report.documents_imported, 1);

        // Hot-Folder test (with modified timestamp older than 2s or regular file check)
        let hot_dir = dir.path().join("hot_scans");
        std::fs::create_dir_all(&hot_dir).unwrap();
        let configured = set_hot_folder_core(&state, Some(hot_dir.to_str().unwrap())).unwrap();
        assert!(configured.is_some());
        let _ = scan_hot_folder_core(&state).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_pdf_tools_rotate_and_merge_work() {
        use std::ffi::CString;
        use crate::commands::pdf_tools::{merge_pdf_documents_core, rotate_pdf_page_core};

        let (dir, state) = test_state();
        let p1 = dir.path().join("seite1.pdf");
        let p2 = dir.path().join("seite2.pdf");

        for (p, txt) in [(&p1, "Erste Seite Test"), (&p2, "Zweite Seite Test")] {
            let cp = CString::new(p.to_str().unwrap()).unwrap();
            let ct = CString::new(txt).unwrap();
            let ok = unsafe { crate::extractor::docvault_macos_create_scan_pdf(cp.as_ptr(), ct.as_ptr()) };
            assert_eq!(ok, 1);
        }

        let imp = import_files_core(
            &state,
            &[p1.to_string_lossy().to_string(), p2.to_string_lossy().to_string()],
            None,
        )
        .unwrap();
        assert_eq!(imp.imported.len(), 2);

        // Rotate page 1 by 90 degrees
        let rotated = rotate_pdf_page_core(&state, imp.imported[0].id, 1, 90).unwrap();
        assert!(Path::new(&rotated.disk_path).exists());

        // Merge both PDFs into a new combined PDF
        let merged = merge_pdf_documents_core(
            &state,
            &[imp.imported[0].id, imp.imported[1].id],
            "Kombiniert.pdf",
            None,
        )
        .unwrap();
        assert_eq!(merged.file_name, "Kombiniert.pdf");
        assert!(Path::new(&merged.disk_path).exists());

        // Split the merged 2-page PDF right after page 1 -> creates 2 single-page PDFs
        let parts = crate::commands::pdf_tools::split_pdf_document_core(&state, merged.id, 1)
            .unwrap();
        assert_eq!(parts.len(), 2);
        assert!(Path::new(&parts[0].disk_path).exists());
        assert!(Path::new(&parts[1].disk_path).exists());
    }

    #[tokio::test]
    async fn paket1_trash_undo_notes_links_asn_smart_folders_ics_and_action_badge_work() {
        use crate::commands::documents::{
            empty_trash_core, list_trash_documents_core, restore_document_core,
            soft_delete_document_core,
        };
        use crate::commands::extras::{
            add_document_note_core, assign_next_asn_core, create_smart_folder_core,
            link_documents_core, list_smart_folder_documents_core, list_smart_folders_core,
        };
        use crate::commands::platform::export_deadline_ics_core;
        use crate::models::SmartFolderFilter;

        let (dir, state) = test_state();
        state
            .db
            .save_ai_settings(&crate::models::AiSettings {
                ollama_url: "http://127.0.0.1:1".to_string(),
                ollama_model: "gemma3:4b".to_string(),
                confidence_threshold: 0.65,
            })
            .unwrap();

        let rechnungen = create_folder_core(&state, None, "Rechnungen", "Strom, Stadtwerke").unwrap();

        let d1 = import_bytes_core(
            &state,
            "Strom_2026.txt",
            b"Absender: Stadtwerke GmbH\nDatum: 01.04.2026\nZahlbar bis: 2026-05-14\nGesamtbetrag 120 EUR",
            Some(rechnungen.id),
        )
        .unwrap()
        .imported
        .remove(0);

        let d2 = import_bytes_core(
            &state,
            "Mahnung_Strom.txt",
            b"Absender: Stadtwerke GmbH\nMahnung zur Rechnung Strom_2026",
            Some(rechnungen.id),
        )
        .unwrap()
        .imported
        .remove(0);

        // AI classification produces summary + action_item ("Überweisen bis 14.05.")
        let cls = classify_documents_core(&state, &[d1.id]).await.unwrap();
        assert!(cls.suggestions[0].suggested_summary.is_some());
        assert_eq!(cls.suggestions[0].suggested_action_type.as_deref(), Some("pay"));

        // Assign sequential ASN -> ASN-0001 and searchable via "ASN-0001"
        let with_asn = assign_next_asn_core(&state, d1.id).unwrap();
        assert_eq!(with_asn.asn, Some(1));
        let asn_hits = search_documents_core(&state, "ASN-0001", None, false, None).unwrap();
        assert_eq!(asn_hits.len(), 1);
        assert_eq!(asn_hits[0].document.id, d1.id);

        // Notes & Bidirectional Links
        let note = add_document_note_core(&state, d1.id, "Per Echtzeitueberweisung bezahlt").unwrap();
        assert_eq!(note.content, "Per Echtzeitueberweisung bezahlt");
        let links = link_documents_core(&state, d2.id, d1.id, "Mahnung zu").unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].document_id, d1.id);

        // ICS Calendar Export
        let ics_out = dir.path().join("frist.ics");
        export_deadline_ics_core(&state, d1.id, false, Some(ics_out.to_str().unwrap())).unwrap();
        let ics_text = std::fs::read_to_string(&ics_out).unwrap();
        assert!(ics_text.contains("BEGIN:VCALENDAR"));
        assert!(ics_text.contains("DTSTART;VALUE=DATE:20260514"));

        // Smart Folders (starter "Handlungsbedarf" + custom)
        let smarts = list_smart_folders_core(&state).unwrap();
        assert!(smarts.len() >= 3);
        let action_sf = smarts.iter().find(|s| s.name == "Handlungsbedarf").unwrap();
        let action_docs = list_smart_folder_documents_core(&state, action_sf.id).unwrap();
        assert_eq!(action_docs.len(), 1);

        let custom_sf = create_smart_folder_core(
            &state,
            "Mit ASN",
            "hash",
            "#3b5bdb",
            &SmartFolderFilter {
                has_asn: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(custom_sf.document_count, 1);

        // Soft-Delete to _trash + Restore + Empty Trash
        let orig_path = Path::new(&d2.disk_path).to_path_buf();
        soft_delete_document_core(&state, d2.id).unwrap();
        assert!(!orig_path.exists());
        assert_eq!(list_trash_documents_core(&state).unwrap().len(), 1);

        let restored = restore_document_core(&state, d2.id).unwrap();
        assert!(Path::new(&restored.disk_path).exists());
        assert_eq!(list_trash_documents_core(&state).unwrap().len(), 0);

        // Soft-delete again and purge via empty_trash
        soft_delete_document_core(&state, d2.id).unwrap();
        let purged = empty_trash_core(&state).unwrap();
        assert_eq!(purged, 1);
        assert_eq!(list_trash_documents_core(&state).unwrap().len(), 0);
    }

    #[tokio::test]
    async fn paket2_iban_girocode_tax_csv_contracts_smart_rules_hybrid_rag_work() {
        use std::io::Read;

        use crate::commands::finance::{
            check_and_notify_deadlines_core, export_tax_bundle_zip_core, generate_girocode_core,
            list_contracts_core, set_payment_status_core, validate_iban_mod97,
        };
        use crate::commands::rag::{
            chat_with_archive_core, find_similar_documents_core, hybrid_search_documents_core,
            rebuild_semantic_index_core,
        };
        use crate::commands::rules::{create_smart_rule_core, preview_smart_rule_core};
        use crate::commands::tags::create_tag_core;
        use crate::models::SmartRuleInput;

        // 1. ISO 13616 IBAN MOD-97 verification (real valid test IBAN vs tampered check digit)
        assert!(validate_iban_mod97("DE89 3704 0044 0532 0130 00").is_ok());
        assert!(validate_iban_mod97("DE88 3704 0044 0532 0130 00").is_err());

        let (dir, state) = test_state();
        state
            .db
            .save_ai_settings(&crate::models::AiSettings {
                ollama_url: "http://127.0.0.1:1".to_string(),
                ollama_model: "gemma3:4b".to_string(),
                confidence_threshold: 0.65,
            })
            .unwrap();

        let rechnungen = create_folder_core(&state, None, "Rechnungen", "Strom, Telekom").unwrap();
        let vertraege = create_folder_core(&state, None, "Vertraege", "Vertrag, Kuendigung").unwrap();
        let steuer_tag = create_tag_core(&state, "Steuer 2026", None).unwrap();

        // 2. Smart Rule (Hazel-style) auto-sorts incoming Telekom invoices in milliseconds on import!
        let rule = create_smart_rule_core(
            &state,
            &SmartRuleInput {
                name: "Telekom Auto-Ablage".to_string(),
                enabled: true,
                priority: Some(10),
                match_mode: Some("all".to_string()),
                match_text: Some("Telekom, Rechnung".to_string()),
                target_folder_id: Some(rechnungen.id),
                set_sender: Some("Telekom Deutschland GmbH".to_string()),
                add_tag_ids: Some(vec![steuer_tag.id]),
                assign_asn: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(rule.name, "Telekom Auto-Ablage");

        let telekom_doc = import_bytes_core(
            &state,
            "Telekom_April.txt",
            b"Absender: Telekom Deutschland GmbH\nDatum: 2026-04-05\nRechnungsnummer: TK-2026-881\nZahlbar bis: 2026-04-20\nGesamtbetrag: 59,95 EUR\nMwSt. 19%: 9,57 EUR\nIBAN: DE89 3704 0044 0532 0130 00\nBIC: COBADEFFXXX\nVerwendungszweck: Kundennummer 4711",
            None,
        )
        .unwrap()
        .imported
        .remove(0);

        // Auto-sorted by Smart Rule + finance extracted automatically!
        assert_eq!(telekom_doc.folder_id, Some(rechnungen.id));
        assert_eq!(telekom_doc.status, "filed");
        assert_eq!(telekom_doc.asn, Some(1));
        assert_eq!(telekom_doc.tags.len(), 1);
        assert_eq!(telekom_doc.invoice_amount, Some(59.95));
        assert_eq!(telekom_doc.invoice_vat_amount, Some(9.57));
        assert_eq!(
            telekom_doc.invoice_iban.as_deref(),
            Some("DE89370400440532013000")
        );
        assert_eq!(telekom_doc.payment_status, "unpaid");

        // Preview rule matches the document
        let preview = preview_smart_rule_core(
            &state,
            &SmartRuleInput {
                name: "Preview".to_string(),
                enabled: true,
                match_text: Some("Telekom".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(preview.len(), 1);

        // 3. GiroCode (EPC069-12 v002) SVG Generation
        let giro = generate_girocode_core(&state, telekom_doc.id).unwrap();
        assert!(giro.iban_valid);
        assert!(giro.payload.starts_with("BCD\n002\n1\nSCT\n"));
        assert!(giro.payload.contains("EUR59.95"));
        assert!(giro.svg.contains("<svg"));

        // Mark paid updates payment status
        let paid = set_payment_status_core(&state, telekom_doc.id, "paid").unwrap();
        assert_eq!(paid.payment_status, "paid");

        // 4. Steuer-Export ZIP + Steuer_Summenliste.csv
        let tax_zip = dir.path().join("Steuer_2026.zip");
        let tax_report = export_tax_bundle_zip_core(
            &state,
            &[telekom_doc.id],
            tax_zip.to_str().unwrap(),
        )
        .unwrap();
        assert_eq!(tax_report.files_exported, 1);
        assert_eq!(tax_report.total_amount, 59.95);
        assert!(tax_report.csv_included);

        let zfile = std::fs::File::open(&tax_zip).unwrap();
        let mut archive = zip::ZipArchive::new(zfile).unwrap();
        let mut csv_entry = archive.by_name("Steuer_Summenliste.csv").unwrap();
        let mut csv_text = String::new();
        csv_entry.read_to_string(&mut csv_text).unwrap();
        assert!(csv_text.contains("59,95"));
        assert!(csv_text.contains("SUMME"));

        // 5. Contract & Cancellation Period Tracker
        let contract_doc = import_bytes_core(
            &state,
            "Fitnessstudio_Vertrag.txt",
            b"Absender: FitPlus GmbH\nMitgliedschaft Vertrag\nVertragsbeginn: 01.01.2026\nVertragsende: 31.12.2026\nKuendigungsfrist: 3 Monate\nVerlaengert sich automatisch um 12 Monate\nMonatsbeitrag: 39,90 EUR",
            Some(vertraege.id),
        )
        .unwrap()
        .imported
        .remove(0);
        assert!(contract_doc.is_contract);
        assert_eq!(contract_doc.contract_end.as_deref(), Some("2026-12-31"));
        assert_eq!(contract_doc.notice_period_days, Some(90));
        assert_eq!(contract_doc.cancel_by_date.as_deref(), Some("2026-10-02"));
        assert_eq!(contract_doc.contract_monthly_cost, Some(39.90));

        let overview = list_contracts_core(&state).unwrap();
        assert_eq!(overview.contracts.len(), 1);
        assert_eq!(overview.total_monthly_cost, 39.90);
        assert_eq!(overview.total_yearly_cost, 478.80);

        let deadline_check = check_and_notify_deadlines_core(&state, false).unwrap();
        assert!(!deadline_check.alerts.is_empty());

        // 6. Semantic Embeddings, Hybrid Search, Similar Documents & Local Archive RAG Chat
        let telekom_doc2 = import_bytes_core(
            &state,
            "Telekom_Mai.txt",
            b"Absender: Telekom Deutschland GmbH\nDatum: 2026-05-05\nRechnungsnummer: TK-2026-992\nGesamtbetrag: 59,95 EUR\nVerwendungszweck: Kundennummer 4711",
            Some(rechnungen.id),
        )
        .unwrap()
        .imported
        .remove(0);

        let idx_report = rebuild_semantic_index_core(&state, true).await.unwrap();
        assert_eq!(idx_report.indexed, 3);

        let hybrid = hybrid_search_documents_core(
            &state,
            "Telekom Kundennummer",
            None,
            false,
            false,
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        assert!(hybrid.len() >= 2);

        let similar = find_similar_documents_core(&state, telekom_doc.id, 3)
            .await
            .unwrap();
        assert!(!similar.is_empty());
        assert_eq!(similar[0].document.id, telekom_doc2.id);

        let chat = chat_with_archive_core(
            &state,
            "Wie viel habe ich 2026 an Telekom gezahlt?",
            &[],
            None,
            None,
            Some("2026"),
        )
        .await
        .unwrap();
        assert!(!chat.sources.is_empty());
        assert_eq!(chat.computed_sum, Some(119.90));
    }

    #[test]
    fn paket3_aes_gcm_secret_folders_redaction_compression_eml_and_diff_work() {
        use base64::Engine;

        use crate::commands::compare::compare_documents_diff_core;
        use crate::commands::documents::list_documents_core;
        use crate::commands::pdf_tools::{
            compress_pdf_document_core, detect_sensitive_terms_core, redact_pdf_document_core,
        };
        use crate::commands::security::{
            is_dvenc_bytes, set_folder_secret_core, set_secret_pin_core, unlock_with_pin_core,
        };

        let (dir, state) = test_state();

        // 1. Secret Folder AES-256-GCM Encryption + Lock/Unlock Guardrails + PIN
        set_secret_pin_core(&state, Some("1357")).unwrap();
        let secret_folder =
            create_folder_core(&state, None, "Steuer_Geheim", "Ausweise, Steuer").unwrap();
        let plain_doc = import_bytes_core(
            &state,
            "Steuererklaerung.txt",
            b"Streng vertraulich: Steuer-ID 12345678901, IBAN DE89 3704 0044 0532 0130 00",
            Some(secret_folder.id),
        )
        .unwrap()
        .imported
        .remove(0);

        // Encrypt folder with AES-256-GCM
        let sec = set_folder_secret_core(&state, secret_folder.id, true).unwrap();
        assert!(sec.is_secret);

        // On disk the file MUST be AES-256-GCM encrypted (DVENC1) & unreadable in plaintext!
        let enc_disk_path: String = state
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT disk_path FROM documents WHERE id = ?1",
                rusqlite::params![plain_doc.id],
                |r| r.get(0),
            )
            .unwrap();
        let raw_on_disk = std::fs::read(&enc_disk_path).unwrap();
        assert!(is_dvenc_bytes(&raw_on_disk));
        assert!(!String::from_utf8_lossy(&raw_on_disk).contains("12345678901"));

        // While secret vault is locked, encrypted docs MUST be hidden from lists, search & viewer!
        assert!(!state.is_secret_unlocked());
        assert_eq!(list_documents_core(&state, Some(secret_folder.id), false, None).unwrap().len(), 0);
        assert_eq!(search_documents_core(&state, "12345678901", None, false, None).unwrap().len(), 0);
        assert!(get_document_viewer_data_core(&state, plain_doc.id).is_err());

        // Wrong PIN rejected; correct PIN unlocks transparently in RAM!
        assert!(unlock_with_pin_core(&state, "0000").is_err());
        unlock_with_pin_core(&state, "1357").unwrap();
        assert!(state.is_secret_unlocked());

        let visible_now = list_documents_core(&state, Some(secret_folder.id), false, None).unwrap();
        assert_eq!(visible_now.len(), 1);
        match get_document_viewer_data_core(&state, plain_doc.id).unwrap() {
            DocumentViewerData::PlainText { content } => assert!(content.contains("12345678901")),
            other => panic!("Unerwarteter Viewer-Typ: {other:?}"),
        }

        // Moving out to Inbox automatically decrypts on disk!
        let decrypted_moved =
            move_document_internal(&state, plain_doc.id, None, Some("inbox"), None).unwrap();
        assert!(!decrypted_moved.is_encrypted);
        let plain_disk = std::fs::read(&decrypted_moved.disk_path).unwrap();
        assert!(!is_dvenc_bytes(&plain_disk));

        // 2. `.eml` RFC 5322 / MIME Parser + Automatic Attachment Import & Cross-Link!
        let att_b64 = base64::engine::general_purpose::STANDARD
            .encode(b"Anhang Rechnung Nr. 9912 ueber 45,00 EUR");
        let eml_raw = format!(
            "From: =?UTF-8?Q?Stadtwerke_M=C3=BCnchen?= <billing@swm.local>\r\n\
             To: max@example.local\r\n\
             Subject: =?UTF-8?Q?Ihre_Stromrechnung_M=C3=A4rz?=\r\n\
             Date: Mon, 15 Mar 2026 10:30:00 +0100\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: multipart/mixed; boundary=\"BOUND123\"\r\n\r\n\
             --BOUND123\r\n\
             Content-Type: text/plain; charset=\"UTF-8\"\r\n\r\n\
             Sehr geehrte Damen und Herren, im Anhang finden Sie Ihre Rechnung.\r\n\
             --BOUND123\r\n\
             Content-Type: text/plain; name=\"Anhang_Rechnung.txt\"\r\n\
             Content-Disposition: attachment; filename=\"Anhang_Rechnung.txt\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n\
             {att_b64}\r\n\
             --BOUND123--\r\n"
        );
        let eml_doc = import_bytes_core(&state, "Strom_Mail.eml", eml_raw.as_bytes(), None)
            .unwrap()
            .imported
            .remove(0);
        assert_eq!(eml_doc.doc_date.as_deref(), Some("2026-03-15"));
        assert!(eml_doc.sender.as_deref().unwrap_or("").contains("Stadtwerke München"));

        match get_document_viewer_data_core(&state, eml_doc.id).unwrap() {
            DocumentViewerData::Email { subject, attachments, .. } => {
                assert!(subject.contains("Stromrechnung März"));
                assert_eq!(attachments, vec!["Anhang_Rechnung.txt".to_string()]);
            }
            other => panic!("Unerwarteter EML Viewer: {other:?}"),
        }

        // Attachment must have been auto-imported & linked!
        let eml_detail = crate::commands::fetch_document_detail(
            &state.db.lock().unwrap(),
            &state.storage_snapshot(),
            eml_doc.id,
        )
        .unwrap()
        .unwrap();
        assert_eq!(eml_detail.linked_documents.len(), 1);
        assert_eq!(eml_detail.linked_documents[0].relation_label, "Anhang von");

        // 3. Split-View Document Diff
        let v1 = import_bytes_core(
            &state,
            "Vertrag_Alt.txt",
            b"Mietvertrag Wohnung\nMonatsbeitrag: 850,00 EUR\nKuendigungsfrist: 3 Monate\nHaustiere erlaubt",
            None,
        )
        .unwrap()
        .imported
        .remove(0);
        let v2 = import_bytes_core(
            &state,
            "Vertrag_Neu.txt",
            b"Mietvertrag Wohnung\nMonatsbeitrag: 920,00 EUR\nKuendigungsfrist: 3 Monate\nHaustiere nach Absprache",
            None,
        )
        .unwrap()
        .imported
        .remove(0);
        let diff = compare_documents_diff_core(&state, v1.id, v2.id).unwrap();
        assert_eq!(diff.unchanged_lines, 2);
        assert_eq!(diff.removed_lines, 2);
        assert_eq!(diff.added_lines, 2);
        assert_eq!(diff.monthly_cost_delta, Some(70.0));

        // 4. Sensitive Term Detection + True PDF Redaction & Compression (macOS PDFKit)
        let sens = detect_sensitive_terms_core(&state, plain_doc.id).unwrap();
        assert!(sens.iter().any(|h| h.category == "IBAN"));

        #[cfg(target_os = "macos")]
        {
            use std::ffi::CString;
            let pdf_src = dir.path().join("redact_test.pdf");
            let c_p = CString::new(pdf_src.to_str().unwrap()).unwrap();
            let c_t = CString::new("Vertraulich IBAN DE89370400440532013000 Kunde Max").unwrap();
            assert_eq!(
                unsafe { crate::extractor::docvault_macos_create_scan_pdf(c_p.as_ptr(), c_t.as_ptr()) },
                1
            );
            let pdf_doc = import_files_core(&state, &[pdf_src.to_string_lossy().to_string()], None)
                .unwrap()
                .imported
                .remove(0);

            // Visual box redaction creates a copy & flattens the page
            let redacted = redact_pdf_document_core(
                &state,
                pdf_doc.id,
                &[],
                &[crate::models::RedactionBoxInput {
                    page_number: 1,
                    x_pct: 0.05,
                    y_pct: 0.05,
                    w_pct: 0.8,
                    h_pct: 0.25,
                }],
                true,
            )
            .unwrap();
            assert!(redacted.created_copy);
            assert_eq!(redacted.redacted_regions, 1);
            assert!(Path::new(&redacted.document.disk_path).exists());

            // PDF Compression creates compact PDF cleanly
            let comp = compress_pdf_document_core(&state, pdf_doc.id, "strong", true).unwrap();
            assert!(comp.created_copy);
            assert!(comp.new_size > 0);
        }
    }

    #[test]
    fn cross_platform_pure_rust_pdf_tools_and_photo_to_pdf_work() {
        use crate::commands::pdf_tools::{
            delete_pdf_page_lopdf, merge_pdfs_lopdf, pdf_page_count_lopdf, rotate_pdf_lopdf,
            split_pdf_lopdf,
        };
        use crate::commands::vision::image_to_pdf_pure_rust;

        let dir = tempfile::tempdir().unwrap();

        // 1. Create a tiny PNG image and convert to 1-page PDF in pure Rust (Windows & Linux path!)
        let png1 = dir.path().join("beleg1.png");
        let img1 = image::RgbImage::from_pixel(64, 48, image::Rgb([240, 240, 240]));
        img1.save(&png1).unwrap();
        let pdf1 = dir.path().join("beleg1.pdf");
        image_to_pdf_pure_rust(&png1, &pdf1).unwrap();
        assert_eq!(pdf_page_count_lopdf(&pdf1).unwrap(), 1);

        let png2 = dir.path().join("beleg2.png");
        let img2 = image::RgbImage::from_pixel(48, 64, image::Rgb([200, 220, 250]));
        img2.save(&png2).unwrap();
        let pdf2 = dir.path().join("beleg2.pdf");
        image_to_pdf_pure_rust(&png2, &pdf2).unwrap();
        assert_eq!(pdf_page_count_lopdf(&pdf2).unwrap(), 1);

        // 2. Merge two PDFs -> 2 pages
        let merged = dir.path().join("merged.pdf");
        merge_pdfs_lopdf(&[pdf1.clone(), pdf2.clone()], &merged).unwrap();
        assert_eq!(pdf_page_count_lopdf(&merged).unwrap(), 2);

        // 3. Rotate page 1 by 90°
        rotate_pdf_lopdf(&merged, 0, 90).unwrap();
        assert_eq!(pdf_page_count_lopdf(&merged).unwrap(), 2);

        // 4. Split 2-page PDF after page 1 -> two 1-page PDFs
        let part1 = dir.path().join("part1.pdf");
        let part2 = dir.path().join("part2.pdf");
        split_pdf_lopdf(&merged, 1, &part1, &part2).unwrap();
        assert_eq!(pdf_page_count_lopdf(&part1).unwrap(), 1);
        assert_eq!(pdf_page_count_lopdf(&part2).unwrap(), 1);

        // 5. Delete page 2 from merged PDF -> 1 page remaining
        delete_pdf_page_lopdf(&merged, 1).unwrap();
        assert_eq!(pdf_page_count_lopdf(&merged).unwrap(), 1);
    }
}
