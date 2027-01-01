use std::collections::HashSet;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::commands::finance::{
    extract_finance_and_contract_from_text, validate_iban_mod97,
};
use crate::error::{AppError, AppResult};
use crate::models::{AiClassificationOutput, AiSettings, AiStatus, DocumentQaResponse};

#[derive(Debug, Clone)]
pub struct FolderContext {
    pub id: i64,
    pub name: String,
    pub relative_path: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilingExample {
    pub file_name: String,
    pub sender: Option<String>,
    pub folder_id: i64,
    pub folder_path: String,
    pub tags: Vec<String>,
}

/// Enforces the 100% local guardrail: only plain HTTP loopback endpoints are accepted.
pub fn validate_local_ollama_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    let url = Url::parse(trimmed).map_err(|e| {
        AppError::Validation(format!("Ungueltige Ollama-URL '{raw}': {e}"))
    })?;

    if url.scheme() != "http" {
        return Err(AppError::Validation(
            "Nur lokales HTTP (z. B. http://127.0.0.1:11434) ist fuer die lokale KI erlaubt."
                .to_string(),
        ));
    }

    let is_loopback = match url.host_str() {
        Some("127.0.0.1") | Some("localhost") | Some("::1") | Some("[::1]") => true,
        _ => false,
    };

    if !is_loopback {
        return Err(AppError::Validation(
            "Sicherheits-Leitplanke: Externe Server sind deaktiviert. Nur 127.0.0.1 / localhost erlaubt."
                .to_string(),
        ));
    }

    Ok(url)
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaTagModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagModel {
    name: String,
}

#[derive(Debug, Serialize)]
struct OllamaChatRequest {
    model: String,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    keep_alive: String,
    messages: Vec<OllamaChatMessage>,
    options: OllamaChatOptions,
}

#[derive(Debug, Serialize)]
struct OllamaChatOptions {
    temperature: f32,
}

#[derive(Debug, Serialize, Deserialize)]
struct OllamaChatMessage {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct OllamaChatResponse {
    message: OllamaChatMessage,
}

pub async fn check_ollama_status(client: &reqwest::Client, settings: &AiSettings) -> AiStatus {
    let validated = match validate_local_ollama_url(&settings.ollama_url) {
        Ok(u) => u,
        Err(err) => {
            return AiStatus {
                ollama_reachable: false,
                active_mode: "fallback".to_string(),
                ollama_url: settings.ollama_url.clone(),
                configured_model: settings.ollama_model.clone(),
                available_models: Vec::new(),
                confidence_threshold: settings.confidence_threshold,
                message: err.to_string(),
            };
        }
    };

    let tags_url = format!("{}/api/tags", validated.as_str().trim_end_matches('/'));
    let resp = client
        .get(&tags_url)
        .timeout(Duration::from_secs(2))
        .send()
        .await;

    match resp {
        Ok(res) if res.status().is_success() => {
            let parsed = res.json::<OllamaTagsResponse>().await.ok();
            let models: Vec<String> = parsed
                .map(|t| t.models.into_iter().map(|m| m.name).collect())
                .unwrap_or_default();

            let model_ready = resolve_installed_model(&settings.ollama_model, &models).is_some();
            let message = if models.is_empty() {
                "Ollama erreichbar, aber noch kein Modell geladen (z. B. `ollama pull llama3.2`). Regel-Fallback aktiv.".to_string()
            } else if model_ready {
                format!("Lokales Ollama bereit ({})", settings.ollama_model)
            } else {
                format!(
                    "Ollama erreichbar, Modell '{}' nicht gefunden. Verfuegbar: {}. Regel-Fallback aktiv bis ein installiertes Modell gewaehlt wird.",
                    settings.ollama_model,
                    models.join(", ")
                )
            };

            AiStatus {
                ollama_reachable: true,
                active_mode: if model_ready {
                    "ollama".to_string()
                } else {
                    "fallback".to_string()
                },
                ollama_url: settings.ollama_url.clone(),
                configured_model: settings.ollama_model.clone(),
                available_models: models,
                confidence_threshold: settings.confidence_threshold,
                message,
            }
        }
        _ => AiStatus {
            ollama_reachable: false,
            active_mode: "fallback".to_string(),
            ollama_url: settings.ollama_url.clone(),
            configured_model: settings.ollama_model.clone(),
            available_models: Vec::new(),
            confidence_threshold: settings.confidence_threshold,
            message: "Ollama lokal nicht erreichbar (127.0.0.1:11434). Regel-Fallback ist aktiv."
                .to_string(),
        },
    }
}

fn resolve_installed_model<'a>(configured: &str, available: &'a [String]) -> Option<&'a str> {
    let target = configured.trim();
    if target.is_empty() {
        return None;
    }
    if let Some(exact) = available.iter().find(|m| m.eq_ignore_ascii_case(target)) {
        return Some(exact.as_str());
    }
    let prefix = format!("{target}:");
    available
        .iter()
        .find(|m| m.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase()))
        .map(|s| s.as_str())
}

/// Classifies a document using local Ollama when available, or falls back cleanly to local rules.
/// Uses past user filing decisions (`examples`) for few-shot learning in both Ollama and Fallback mode!
pub async fn classify_document_local(
    client: &reqwest::Client,
    settings: &AiSettings,
    file_name: &str,
    extracted_text: &str,
    folders: &[FolderContext],
    examples: &[FilingExample],
    existing_tags: &[String],
) -> (AiClassificationOutput, &'static str) {
    if !folders.is_empty() {
        if let Ok(output) = try_classify_with_ollama(
            client,
            settings,
            file_name,
            extracted_text,
            folders,
            examples,
            existing_tags,
        )
        .await
        {
            return (output, "ollama");
        }
    }

    let fallback =
        classify_with_rules(file_name, extracted_text, folders, examples, existing_tags);
    (fallback, "fallback")
}

async fn try_classify_with_ollama(
    client: &reqwest::Client,
    settings: &AiSettings,
    file_name: &str,
    extracted_text: &str,
    folders: &[FolderContext],
    examples: &[FilingExample],
    existing_tags: &[String],
) -> AppResult<AiClassificationOutput> {
    let base_url = validate_local_ollama_url(&settings.ollama_url)?;
    let status = check_ollama_status(client, settings).await;
    if !status.ollama_reachable {
        return Err(AppError::Ai("Ollama offline".to_string()));
    }

    let resolved_model = resolve_installed_model(&settings.ollama_model, &status.available_models)
        .ok_or_else(|| AppError::Ai("Konfiguriertes Ollama-Modell nicht installiert".to_string()))?
        .to_string();

    let folder_catalog: Vec<serde_json::Value> = folders
        .iter()
        .map(|f| {
            serde_json::json!({
                "id": f.id,
                "name": f.name,
                "path": f.relative_path,
                "description": f.description
            })
        })
        .collect();

    let truncated_text: String = extracted_text.chars().take(5500).collect();

    let system_prompt = r#"Du bist ein rein lokaler Dokumenten-Klassifizierer fuer eine private Dokumentenverwaltung.
Antworte AUSSCHLIESSLICH mit einem gueltigen JSON-Objekt ohne Markdown oder zusaetzlichen Text.
Exaktes JSON-Schema:
{
  "suggested_folder_id": number | null,
  "confidence": number,
  "doc_date": "YYYY-MM-DD" | null,
  "sender": string | null,
  "suggested_file_name": string | null,
  "due_date": "YYYY-MM-DD" | null,
  "due_label": string | null,
  "suggested_tags": string[],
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
  "contract_start": "YYYY-MM-DD" | null,
  "contract_end": "YYYY-MM-DD" | null,
  "notice_period_days": number | null,
  "auto_renewal_months": number | null,
  "contract_monthly_cost": number | null,
  "reasoning": string
}
Regeln:
- Waehle "suggested_folder_id" NUR aus den uebergebenen Ordner-IDs oder setze null, wenn kein Ordner passt.
- Orientiere dich stark an den uebergebenen bisherigen Einsortierungen (Beispiele des Nutzers).
- "confidence" ist eine Zahl zwischen 0.0 und 1.0.
- "doc_date" im Format YYYY-MM-DD, falls im Dokument erkennbar, sonst null.
- "due_date" im Format YYYY-MM-DD NUR wenn eine klare Zahlungsfrist, Kuendigungsfrist oder Garantiefrist im Dokument steht, sonst null; "due_label" z. B. "Zahlbar bis", "Kuendigungsfrist", "Garantie bis".
- "sender" ist der Absender / Aussteller / Organisation, falls erkennbar, sonst null.
- "suggested_file_name" ist ein sprechender, kompakter Dateiname im Format "JJJJ-MM-TT_Absender_Thema.endung" (gleiche Dateiendung wie Original, ohne Schraegstriche).
- "suggested_tags" sind 0 bis 3 kurze, passende Tags (bevorzugt aus vorhandenen Tags, z. B. "Steuer 2026", "Garantie", "Wichtig").
- "summary" ist eine kurze, praezise Zusammenfassung auf Deutsch in maximal 2-3 Saetzen (Worum geht es, Betrag, wichtige Eckdaten).
- "action_item" ist ein sehr kurzes Badge (2-5 Woerter, z. B. "Ueberweisen bis 31.03.", "Unterschreiben", "Antworten bis 10.05.", "Frist pruefen", oder "Nur Ablage").
- "action_type": "pay" (Zahlung/Rechnung/Mahnung), "sign" (Unterschrift noetig), "reply" (Antwort/Rueckmeldung noetig), "review" (Frist/Pruefung), "archive" (nur ablegen).
- Falls es eine Rechnung / Zahlungsaufforderung ist: extrahiere "invoice_amount" (Brutto-Endbetrag als Zahl, z. B. 149.9), "invoice_vat_amount" (MwSt.-Betrag), "invoice_iban", "invoice_bic", "invoice_recipient", "invoice_reference" (Verwendungszweck) und "invoice_number". Sonst null.
- Falls es ein laufender Vertrag / Abo / Versicherung / Mitgliedschaft ist: setze "is_contract": true und extrahiere "contract_start", "contract_end" (YYYY-MM-DD), "notice_period_days" (z. B. 90 fuer 3 Monate), "auto_renewal_months" (z. B. 12) und "contract_monthly_cost" (monatliche Kosten als Zahl). Sonst false / null.
- "reasoning" ist eine kurze Begruendung der Ordnerwahl auf Deutsch (1-2 Saetze)."#;

    let examples_section = if examples.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nBisherige aehnliche Einsortierungen des Nutzers (als Vorbild nutzen):\n{}",
            serde_json::to_string_pretty(examples).unwrap_or_default()
        )
    };

    let tags_section = if existing_tags.is_empty() {
        String::new()
    } else {
        format!("\nVorhandene Tags: {}", existing_tags.join(", "))
    };

    let user_prompt = format!(
        "Verfuegbare Ordner:\n{}{}{}\n\nNeues Dokument:\nDateiname: {}\nInhalt (Auszug):\n{}",
        serde_json::to_string_pretty(&folder_catalog).unwrap_or_default(),
        examples_section,
        tags_section,
        file_name,
        if truncated_text.trim().is_empty() {
            "(Kein extrahierter Text vorhanden)"
        } else {
            &truncated_text
        }
    );

    let chat_url = format!("{}/api/chat", base_url.as_str().trim_end_matches('/'));
    let payload = OllamaChatRequest {
        model: resolved_model,
        stream: false,
        format: Some("json".to_string()),
        keep_alive: "3m".to_string(),
        messages: vec![
            OllamaChatMessage {
                role: "system".to_string(),
                content: system_prompt.to_string(),
            },
            OllamaChatMessage {
                role: "user".to_string(),
                content: user_prompt,
            },
        ],
        options: OllamaChatOptions { temperature: 0.1 },
    };

    let response = client
        .post(&chat_url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Ai(format!("Ollama Anfrage fehlgeschlagen: {e}")))?;

    if !response.status().is_success() {
        return Err(AppError::Ai(format!(
            "Ollama HTTP-Status {}",
            response.status()
        )));
    }

    let chat_resp: OllamaChatResponse = response
        .json()
        .await
        .map_err(|e| AppError::Ai(format!("Ollama Antwort unlesbar: {e}")))?;

    let raw_json = extract_json_object(&chat_resp.message.content);
    let mut parsed: AiClassificationOutput = serde_json::from_str(&raw_json)
        .map_err(|e| AppError::Ai(format!("Ollama JSON ungueltig: {e}")))?;

    // Guardrail: validate folder_id actually exists in local DB
    let valid_ids: HashSet<i64> = folders.iter().map(|f| f.id).collect();
    if let Some(fid) = parsed.suggested_folder_id {
        if !valid_ids.contains(&fid) {
            parsed.suggested_folder_id = None;
            parsed.confidence = parsed.confidence.min(0.2);
        }
    }

    parsed.confidence = parsed.confidence.clamp(0.0, 1.0);
    parsed.doc_date = parsed
        .doc_date
        .as_deref()
        .and_then(validate_iso_date)
        .or_else(|| extract_document_date(file_name, extracted_text));
    parsed.sender = parsed
        .sender
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (fallback_due_date, fallback_due_label) = extract_due_date(extracted_text);
    parsed.due_date = parsed
        .due_date
        .as_deref()
        .and_then(validate_iso_date)
        .or(fallback_due_date);
    parsed.due_label = parsed
        .due_label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fallback_due_label);
    if parsed.due_date.is_none() {
        parsed.due_label = None;
    }

    parsed.suggested_tags = parsed
        .suggested_tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t.len() <= 36)
        .take(3)
        .collect();
    if parsed.suggested_tags.is_empty() {
        parsed.suggested_tags = infer_tags(
            file_name,
            extracted_text,
            parsed.doc_date.as_deref(),
            existing_tags,
        );
    }

    let matched_folder_name = parsed
        .suggested_folder_id
        .and_then(|fid| folders.iter().find(|f| f.id == fid))
        .map(|f| f.name.as_str());

    parsed.suggested_file_name = parsed
        .suggested_file_name
        .as_deref()
        .and_then(|raw| normalize_suggested_file_name(raw, file_name))
        .or_else(|| {
            build_smart_file_name(
                file_name,
                parsed.doc_date.as_deref(),
                parsed.sender.as_deref(),
                matched_folder_name,
                extracted_text,
            )
        });

    if parsed.reasoning.trim().is_empty() {
        parsed.reasoning = "Klassifiziert durch lokales Ollama-Modell.".to_string();
    }

    let (fb_summary, fb_action_item, fb_action_type) = infer_summary_and_action(
        file_name,
        extracted_text,
        parsed.sender.as_deref(),
        parsed.due_date.as_deref(),
        parsed.due_label.as_deref(),
    );

    parsed.summary = parsed
        .summary
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb_summary);
    parsed.action_item = parsed
        .action_item
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb_action_item);
    parsed.action_type = parsed
        .action_type
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "pay" | "sign" | "reply" | "review" | "archive"))
        .or(fb_action_type);

    // Enrich & validate finance/contract fields with deterministic Rust checks (incl. IBAN MOD-97!)
    let fb_fin = extract_finance_and_contract_from_text(
        extracted_text,
        file_name,
        parsed.sender.as_deref(),
        parsed.doc_date.as_deref(),
    );
    parsed.invoice_amount = parsed
        .invoice_amount
        .filter(|v| v.is_finite() && *v > 0.0)
        .or(fb_fin.invoice_amount);
    parsed.invoice_vat_amount = parsed
        .invoice_vat_amount
        .filter(|v| v.is_finite() && *v >= 0.0)
        .or(fb_fin.invoice_vat_amount);
    parsed.invoice_iban = parsed
        .invoice_iban
        .as_deref()
        .and_then(|raw| validate_iban_mod97(raw).ok())
        .or(fb_fin.invoice_iban);
    parsed.invoice_bic = parsed
        .invoice_bic
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| s.len() == 8 || s.len() == 11)
        .or(fb_fin.invoice_bic);
    parsed.invoice_recipient = parsed
        .invoice_recipient
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb_fin.invoice_recipient);
    parsed.invoice_reference = parsed
        .invoice_reference
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb_fin.invoice_reference);
    parsed.invoice_number = parsed
        .invoice_number
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or(fb_fin.invoice_number);

    let is_c = parsed.is_contract.unwrap_or(false) || fb_fin.is_contract;
    parsed.is_contract = Some(is_c);
    parsed.contract_start = parsed
        .contract_start
        .as_deref()
        .and_then(validate_iso_date)
        .or(fb_fin.contract_start);
    parsed.contract_end = parsed
        .contract_end
        .as_deref()
        .and_then(validate_iso_date)
        .or(fb_fin.contract_end);
    parsed.notice_period_days = parsed
        .notice_period_days
        .filter(|&d| d >= 0 && d <= 3650)
        .or(fb_fin.notice_period_days);
    parsed.auto_renewal_months = parsed
        .auto_renewal_months
        .filter(|&m| m >= 0 && m <= 120)
        .or(fb_fin.auto_renewal_months);
    parsed.contract_monthly_cost = parsed
        .contract_monthly_cost
        .filter(|v| v.is_finite() && *v > 0.0)
        .or(fb_fin.contract_monthly_cost);

    Ok(parsed)
}

/// Answers a free-form user question or creates a concise summary strictly from a single local document.
pub async fn ask_document_local(
    client: &reqwest::Client,
    settings: &AiSettings,
    file_name: &str,
    extracted_text: &str,
    doc_date: Option<&str>,
    due_date: Option<&str>,
    sender: Option<&str>,
    question: &str,
) -> AppResult<DocumentQaResponse> {
    let q = question.trim();
    if q.is_empty() {
        return Err(AppError::Validation("Bitte gib eine Frage ein.".to_string()));
    }

    let base_url = validate_local_ollama_url(&settings.ollama_url)?;
    let status = check_ollama_status(client, settings).await;

    let Some(resolved_model) =
        resolve_installed_model(&settings.ollama_model, &status.available_models)
            .map(|s| s.to_string())
    else {
        let mut fallback_lines = vec![
            "Ollama ist aktuell offline oder das Modell ist nicht geladen (oben rechts auf „Ollama starten“ klicken).".to_string(),
            String::new(),
            format!("• Datei: {file_name}"),
        ];
        if let Some(s) = sender {
            fallback_lines.push(format!("• Absender: {s}"));
        }
        if let Some(d) = doc_date {
            fallback_lines.push(format!("• Datum: {d}"));
        }
        if let Some(due) = due_date {
            fallback_lines.push(format!("• Frist: {due}"));
        }
        let preview: String = extracted_text.chars().take(420).collect();
        if !preview.trim().is_empty() {
            fallback_lines.push(format!("• Textauszug: {}", preview.trim()));
        }
        return Ok(DocumentQaResponse {
            answer: fallback_lines.join("\n"),
            source: "fallback".to_string(),
            model: "offline".to_string(),
        });
    };

    if extracted_text.trim().is_empty() {
        return Ok(DocumentQaResponse {
            answer: "Für dieses Dokument liegt noch kein ausgelesener Text vor. Klicke bei einem Scan-PDF zuerst auf „OCR / Neu lesen“.".to_string(),
            source: "fallback".to_string(),
            model: resolved_model,
        });
    }

    // Gemma 3 4B handles long contexts easily; cap at 14k chars for snappy & cool responses
    let truncated_text: String = extracted_text.chars().take(14_000).collect();

    let system_prompt = "Du bist ein rein lokaler Dokumenten-Assistent in DocVault. \
Antworte präzise, klar und hilfreich auf Deutsch (gern mit kurzen Stichpunkten). \
Stütze dich AUSSCHLIESSLICH auf den übergebenen Dokumentinhalt und die Metadaten. \
Erfinde niemals Beträge, Daten oder Fakten. Wenn eine Information nicht im Dokument steht, sage es offen.";

    let user_prompt = format!(
        "Dokument: {file_name}\nAbsender: {}\nDokumentdatum: {}\nFrist: {}\n\nInhalt:\n{}\n\nFrage des Nutzers:\n{q}",
        sender.unwrap_or("unbekannt"),
        doc_date.unwrap_or("unbekannt"),
        due_date.unwrap_or("keine erkannt"),
        truncated_text
    );

    let chat_url = format!("{}/api/chat", base_url.as_str().trim_end_matches('/'));
    let payload = OllamaChatRequest {
        model: resolved_model.clone(),
        stream: false,
        format: None,
        keep_alive: "3m".to_string(),
        messages: vec![
            OllamaChatMessage {
                role: "system".to_string(),
                content: system_prompt.to_string(),
            },
            OllamaChatMessage {
                role: "user".to_string(),
                content: user_prompt,
            },
        ],
        options: OllamaChatOptions { temperature: 0.2 },
    };

    let response = client
        .post(&chat_url)
        .timeout(Duration::from_secs(60))
        .json(&payload)
        .send()
        .await
        .map_err(|e| AppError::Ai(format!("Lokale Ollama-Anfrage fehlgeschlagen: {e}")))?;

    if !response.status().is_success() {
        return Err(AppError::Ai(format!(
            "Ollama antwortete mit HTTP-Status {}",
            response.status()
        )));
    }

    let chat_resp: OllamaChatResponse = response
        .json()
        .await
        .map_err(|e| AppError::Ai(format!("Ollama-Antwort konnte nicht gelesen werden: {e}")))?;

    Ok(DocumentQaResponse {
        answer: chat_resp.message.content.trim().to_string(),
        source: "ollama".to_string(),
        model: resolved_model,
    })
}

fn extract_json_object(raw: &str) -> String {
    let trimmed = raw.trim();
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end >= start {
            return trimmed[start..=end].to_string();
        }
    }
    trimmed.to_string()
}

/// Deterministic, transparent local rule-based fallback classifier.
/// Works offline with zero external models by matching folder names, descriptions, AND user filing history.
pub fn classify_with_rules(
    file_name: &str,
    extracted_text: &str,
    folders: &[FolderContext],
    examples: &[FilingExample],
    existing_tags: &[String],
) -> AiClassificationOutput {
    let doc_date = extract_document_date(file_name, extracted_text);
    let sender = extract_sender(extracted_text);
    let (due_date, due_label) = extract_due_date(extracted_text);
    let suggested_tags = infer_tags(file_name, extracted_text, doc_date.as_deref(), existing_tags);
    let (summary, action_item, action_type) = infer_summary_and_action(
        file_name,
        extracted_text,
        sender.as_deref(),
        due_date.as_deref(),
        due_label.as_deref(),
    );
    let fin = extract_finance_and_contract_from_text(
        extracted_text,
        file_name,
        sender.as_deref(),
        doc_date.as_deref(),
    );

    if folders.is_empty() {
        let suggested_file_name = build_smart_file_name(
            file_name,
            doc_date.as_deref(),
            sender.as_deref(),
            None,
            extracted_text,
        );
        return AiClassificationOutput {
            suggested_folder_id: None,
            confidence: 0.0,
            doc_date,
            sender,
            suggested_file_name,
            due_date,
            due_label,
            suggested_tags,
            summary,
            action_item,
            action_type,
            invoice_amount: fin.invoice_amount,
            invoice_vat_amount: fin.invoice_vat_amount,
            invoice_iban: fin.invoice_iban,
            invoice_bic: fin.invoice_bic,
            invoice_recipient: fin.invoice_recipient,
            invoice_reference: fin.invoice_reference,
            invoice_number: fin.invoice_number,
            is_contract: Some(fin.is_contract),
            contract_start: fin.contract_start,
            contract_end: fin.contract_end,
            notice_period_days: fin.notice_period_days,
            auto_renewal_months: fin.auto_renewal_months,
            contract_monthly_cost: fin.contract_monthly_cost,
            reasoning: "Noch keine Zielordner angelegt. Erstelle zuerst Ordner mit Beschreibung/Stichwoertern (Regel-Fallback).".to_string(),
        };
    }

    let normalized_file = normalize_for_matching(file_name);
    let normalized_text = normalize_for_matching(extracted_text);
    let file_tokens = tokenize(&normalized_file);
    let text_tokens = tokenize(&normalized_text);

    struct ScoredFolder<'a> {
        folder: &'a FolderContext,
        score: f64,
        matched_terms: Vec<String>,
    }

    let mut scored: Vec<ScoredFolder<'_>> = Vec::new();

    for folder in folders {
        let mut score = 0.0f64;
        let mut matched_terms: Vec<String> = Vec::new();

        // 1. Score folder's own name terms (strong signal)
        let name_terms = extract_keywords(&folder.name);
        for term in &name_terms {
            let mut term_hit = false;
            if matches_term(term, &normalized_file, &file_tokens) {
                score += 3.2;
                term_hit = true;
            }
            if matches_term(term, &normalized_text, &text_tokens) {
                score += 2.2;
                term_hit = true;
            }
            if term_hit {
                push_unique(&mut matched_terms, term);
            }
        }

        // 2. Score folder's description keywords (highest semantic specificity)
        let desc_terms = extract_keywords(&folder.description);
        for term in &desc_terms {
            if name_terms.contains(term) {
                continue;
            }
            let mut term_hit = false;
            if matches_term(term, &normalized_file, &file_tokens) {
                score += 2.8;
                term_hit = true;
            }
            if matches_term(term, &normalized_text, &text_tokens) {
                score += 1.9;
                term_hit = true;
            }
            if term_hit {
                push_unique(&mut matched_terms, term);
            }
        }

        // 3. Mild bonus for ancestor path context (prefers specific subfolder over generic parent)
        let path_terms = extract_keywords(&folder.relative_path);
        let depth = folder.relative_path.matches('/').count();
        for term in &path_terms {
            if name_terms.contains(term) || desc_terms.contains(term) {
                continue;
            }
            if matches_term(term, &normalized_file, &file_tokens)
                || matches_term(term, &normalized_text, &text_tokens)
            {
                score += 0.7;
                push_unique(&mut matched_terms, term);
            }
        }

        // 4. Learning bonus from user's own previous filing history
        let norm_sender = sender.as_deref().map(normalize_for_matching);
        for ex in examples {
            if ex.folder_id != folder.id {
                continue;
            }
            if let (Some(ref cur_s), Some(ref ex_s)) = (&norm_sender, &ex.sender) {
                let norm_ex_s = normalize_for_matching(ex_s);
                if norm_ex_s.len() >= 4
                    && (cur_s.contains(&norm_ex_s) || norm_ex_s.contains(cur_s))
                {
                    score += 4.5;
                    push_unique(&mut matched_terms, &format!("gelernt: {}", ex_s));
                }
            }
            let ex_file_terms = extract_keywords(&ex.file_name);
            for term in ex_file_terms {
                if term.len() >= 5
                    && (matches_term(&term, &normalized_file, &file_tokens)
                        || matches_term(&term, &normalized_text, &text_tokens))
                {
                    score += 1.4;
                    push_unique(&mut matched_terms, &format!("Historie:{term}"));
                }
            }
        }

        // Specificity bonus when nested folder matches directly
        if score > 0.0 && depth > 0 && !matched_terms.is_empty() {
            score += 0.25 * (depth.min(3) as f64);
        }

        scored.push(ScoredFolder {
            folder,
            score,
            matched_terms,
        });
    }

    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let best = &scored[0];
    if best.score <= 0.0 {
        let suggested_file_name = build_smart_file_name(
            file_name,
            doc_date.as_deref(),
            sender.as_deref(),
            None,
            extracted_text,
        );
        return AiClassificationOutput {
            suggested_folder_id: None,
            confidence: 0.0,
            doc_date,
            sender,
            suggested_file_name,
            due_date,
            due_label,
            suggested_tags,
            summary,
            action_item,
            action_type,
            invoice_amount: fin.invoice_amount,
            invoice_vat_amount: fin.invoice_vat_amount,
            invoice_iban: fin.invoice_iban,
            invoice_bic: fin.invoice_bic,
            invoice_recipient: fin.invoice_recipient,
            invoice_reference: fin.invoice_reference,
            invoice_number: fin.invoice_number,
            is_contract: Some(fin.is_contract),
            contract_start: fin.contract_start,
            contract_end: fin.contract_end,
            notice_period_days: fin.notice_period_days,
            auto_renewal_months: fin.auto_renewal_months,
            contract_monthly_cost: fin.contract_monthly_cost,
            reasoning: "Keine eindeutigen Stichwort-Treffer in Ordnernamen oder -beschreibungen gefunden (Regel-Fallback). Tipp: Ordner-Beschreibungen pflegen oder Ollama lokal starten.".to_string(),
        };
    }

    let second_score = scored.get(1).map(|s| s.score).unwrap_or(0.0);
    let margin_ratio = if best.score > 0.0 {
        ((best.score - second_score) / best.score).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Calibrated confidence in [0.32, 0.94]
    let raw_strength = 1.0 - (-best.score / 5.5).exp();
    let confidence = (0.28 + 0.50 * raw_strength + 0.16 * margin_ratio).clamp(0.25, 0.94);
    let rounded_confidence = (confidence * 100.0).round() / 100.0;

    let preview_terms: Vec<String> = best.matched_terms.iter().take(5).cloned().collect();
    let reasoning = format!(
        "Regel-Fallback (Ollama offline): Treffer fuer '{}' anhand [{}].",
        best.folder.relative_path,
        preview_terms.join(", ")
    );

    let suggested_file_name = build_smart_file_name(
        file_name,
        doc_date.as_deref(),
        sender.as_deref(),
        Some(&best.folder.name),
        extracted_text,
    );

    AiClassificationOutput {
        suggested_folder_id: Some(best.folder.id),
        confidence: rounded_confidence,
        doc_date,
        sender,
        suggested_file_name,
        due_date,
        due_label,
        suggested_tags,
        summary,
        action_item,
        action_type,
        invoice_amount: fin.invoice_amount,
        invoice_vat_amount: fin.invoice_vat_amount,
        invoice_iban: fin.invoice_iban,
        invoice_bic: fin.invoice_bic,
        invoice_recipient: fin.invoice_recipient,
        invoice_reference: fin.invoice_reference,
        invoice_number: fin.invoice_number,
        is_contract: Some(fin.is_contract),
        contract_start: fin.contract_start,
        contract_end: fin.contract_end,
        notice_period_days: fin.notice_period_days,
        auto_renewal_months: fin.auto_renewal_months,
        contract_monthly_cost: fin.contract_monthly_cost,
        reasoning,
    }
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|existing| existing == item) {
        list.push(item.to_string());
    }
}

fn normalize_for_matching(input: &str) -> String {
    input
        .to_lowercase()
        .replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss")
}

fn tokenize(normalized: &str) -> HashSet<String> {
    normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| tok.len() >= 2)
        .map(|s| s.to_string())
        .collect()
}

fn extract_keywords(raw: &str) -> Vec<String> {
    const STOPWORDS: &[&str] = &[
        "und", "oder", "fuer", "fur", "alle", "alles", "der", "die", "das", "den", "dem", "des",
        "ein", "eine", "einen", "einem", "einer", "mit", "von", "vom", "zum", "zur", "bei", "aus",
        "auf", "ueber", "uber", "unter", "nach", "vor", "ohne", "sowie", "usw", "etc", "dokumente",
        "unterlagen", "ordner", "dateien", "sonstige", "the", "and", "for", "with", "all",
    ];

    let normalized = normalize_for_matching(raw);
    let mut terms = Vec::new();
    for tok in normalized.split(|c: char| !c.is_alphanumeric()) {
        if tok.len() < 3 || STOPWORDS.contains(&tok) {
            continue;
        }
        push_unique(&mut terms, tok);
    }
    terms
}

fn matches_term(term: &str, haystack: &str, tokens: &HashSet<String>) -> bool {
    if tokens.contains(term) {
        return true;
    }
    // Support German compound words & stems (e.g., "rechnungen" -> "rechnung" matches "stromrechnung")
    let stem = german_light_stem(term);
    if stem.len() >= 4 && haystack.contains(stem) {
        return true;
    }
    term.len() >= 4 && haystack.contains(term)
}

fn german_light_stem(term: &str) -> &str {
    for suffix in ["ungen", "en", "er", "es", "e", "n", "s"] {
        if term.len() > suffix.len() + 4 && term.ends_with(suffix) {
            return &term[..term.len() - suffix.len()];
        }
    }
    term
}

pub fn extract_document_date(file_name: &str, text: &str) -> Option<String> {
    let combined = format!("{file_name}\n{}", text.chars().take(4000).collect::<String>());

    // 1. ISO date: YYYY-MM-DD
    if let Ok(re_iso) = Regex::new(r"\b(19\d{2}|20\d{2})-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])\b") {
        if let Some(cap) = re_iso.captures(&combined) {
            let candidate = format!("{}-{}-{}", &cap[1], &cap[2], &cap[3]);
            if validate_iso_date(&candidate).is_some() {
                return Some(candidate);
            }
        }
    }

    // 2. German numeric date: DD.MM.YYYY
    if let Ok(re_de) = Regex::new(r"\b(0?[1-9]|[12]\d|3[01])\.(0?[1-9]|1[0-2])\.(19\d{2}|20\d{2})\b")
    {
        if let Some(cap) = re_de.captures(&combined) {
            let day: u32 = cap[1].parse().unwrap_or(0);
            let month: u32 = cap[2].parse().unwrap_or(0);
            let year: u32 = cap[3].parse().unwrap_or(0);
            let candidate = format!("{year:04}-{month:02}-{day:02}");
            if validate_iso_date(&candidate).is_some() {
                return Some(candidate);
            }
        }
    }

    // 3. German month name: 15. Maerz 2026
    if let Ok(re_month) = Regex::new(
        r"(?i)\b(0?[1-9]|[12]\d|3[01])\.\s*(januar|februar|märz|maerz|april|mai|juni|juli|august|september|oktober|november|dezember)\s+(19\d{2}|20\d{2})\b",
    ) {
        if let Some(cap) = re_month.captures(&combined) {
            let day: u32 = cap[1].parse().unwrap_or(0);
            let month = match cap[2].to_lowercase().as_str() {
                "januar" => 1,
                "februar" => 2,
                "märz" | "maerz" => 3,
                "april" => 4,
                "mai" => 5,
                "juni" => 6,
                "juli" => 7,
                "august" => 8,
                "september" => 9,
                "oktober" => 10,
                "november" => 11,
                "dezember" => 12,
                _ => 0,
            };
            let year: u32 = cap[3].parse().unwrap_or(0);
            let candidate = format!("{year:04}-{month:02}-{day:02}");
            if validate_iso_date(&candidate).is_some() {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn validate_iso_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .ok()
        .map(|d| d.format("%Y-%m-%d").to_string())
}

pub fn extract_sender(text: &str) -> Option<String> {
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .take(30)
        .collect();

    // 1. Explicit header prefixes
    for line in &lines {
        let lower = line.to_lowercase();
        for prefix in [
            "absender:",
            "von:",
            "rechnungssteller:",
            "aussteller:",
            "sender:",
            "from:",
        ] {
            if lower.starts_with(prefix) {
                let value = line[prefix.len()..].trim();
                if value.len() >= 2 && value.len() <= 90 {
                    return Some(value.to_string());
                }
            }
        }
    }

    // 2. German organization / authority hints in header area
    let org_hints = [
        "gmbh",
        " ag",
        "e.v.",
        " kg",
        "ohg",
        "mbh",
        "finanzamt",
        "stadtwerke",
        "versicherung",
        "krankenkasse",
        "sparkasse",
        "bank",
        "telekom",
        "vodafone",
        "stadtverwaltung",
        "hausverwaltung",
        "praxis",
        "kanzlei",
    ];

    for line in lines.iter().take(15) {
        if line.len() < 4 || line.len() > 80 {
            continue;
        }
        let lower = line.to_lowercase();
        if org_hints.iter().any(|hint| lower.contains(hint)) {
            return Some((*line).to_string());
        }
    }

    None
}

/// Sanitizes an AI-provided filename and ensures it preserves the original file extension.
pub fn normalize_suggested_file_name(raw_suggestion: &str, original_file_name: &str) -> Option<String> {
    let ext = std::path::Path::new(original_file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let stripped = std::path::Path::new(raw_suggestion.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();

    if stripped.is_empty() {
        return None;
    }

    // Strip any mismatched extension from suggestion and re-apply original extension
    let stem = if !ext.is_empty() {
        let lower_ext = format!(".{}", ext.to_ascii_lowercase());
        if stripped.to_ascii_lowercase().ends_with(&lower_ext) {
            &stripped[..stripped.len() - lower_ext.len()]
        } else if let Some(dot) = stripped.rfind('.') {
            if stripped.len() - dot <= 6 {
                &stripped[..dot]
            } else {
                stripped
            }
        } else {
            stripped
        }
    } else {
        stripped
    };

    let clean_stem = sanitize_filename_segment(stem, 68);
    if clean_stem.len() < 3 {
        return None;
    }

    if ext.is_empty() {
        Some(clean_stem)
    } else {
        Some(format!("{clean_stem}.{ext}"))
    }
}

/// Builds a meaningful, human-readable filename (e.g. `2026-03-14_Stadtwerke_Stromrechnung.pdf`)
/// from extracted date, sender, topic/folder, and text content.
pub fn build_smart_file_name(
    original_file_name: &str,
    doc_date: Option<&str>,
    sender: Option<&str>,
    folder_name: Option<&str>,
    extracted_text: &str,
) -> Option<String> {
    let ext = std::path::Path::new(original_file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let mut parts: Vec<String> = Vec::new();

    if let Some(date) = doc_date.and_then(validate_iso_date) {
        parts.push(date);
    }

    if let Some(s) = sender {
        let short_sender = shorten_org_name(s);
        let seg = sanitize_filename_segment(&short_sender, 26);
        if seg.len() >= 2 {
            parts.push(seg);
        }
    }

    let topic = detect_document_topic(extracted_text, folder_name);
    if let Some(t) = topic {
        let seg = sanitize_filename_segment(&t, 26);
        let already_in_sender = parts
            .iter()
            .any(|p| p.to_lowercase().contains(&seg.to_lowercase()));
        if seg.len() >= 3 && !already_in_sender {
            parts.push(seg);
        }
    }

    if parts.is_empty() {
        return None;
    }

    let stem = parts.join("_");
    let final_name = if ext.is_empty() {
        stem
    } else {
        format!("{stem}.{ext}")
    };

    if final_name.eq_ignore_ascii_case(original_file_name) {
        None
    } else {
        Some(final_name)
    }
}

fn shorten_org_name(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for suffix in [" GmbH & Co. KG", " GmbH", " mbH", " AG", " e.V.", " KG", " OHG", " UG"] {
        if let Some(idx) = s.to_lowercase().find(&suffix.to_lowercase()) {
            s = s[..idx].trim().to_string();
        }
    }
    s.split_whitespace().take(3).collect::<Vec<_>>().join("_")
}

fn detect_document_topic(text: &str, folder_name: Option<&str>) -> Option<String> {
    let lower = normalize_for_matching(text);
    const TOPICS: &[(&str, &str)] = &[
        ("einkommensteuerbescheid", "Einkommensteuerbescheid"),
        ("steuerbescheid", "Steuerbescheid"),
        ("lohnsteuerbescheinigung", "Lohnsteuerbescheinigung"),
        ("stromrechnung", "Stromrechnung"),
        ("nebenkostenabrechnung", "Nebenkostenabrechnung"),
        ("mietvertrag", "Mietvertrag"),
        ("arbeitsvertrag", "Arbeitsvertrag"),
        ("haftpflicht", "Haftpflicht"),
        ("versicherungsschein", "Versicherungsschein"),
        ("kontoauszug", "Kontoauszug"),
        ("mahnung", "Mahnung"),
        ("kuendigung", "Kuendigung"),
        ("quittung", "Quittung"),
        ("bescheinigung", "Bescheinigung"),
        ("abrechnung", "Abrechnung"),
        ("rechnung", "Rechnung"),
        ("vertrag", "Vertrag"),
        ("bescheid", "Bescheid"),
        ("police", "Police"),
        ("angebot", "Angebot"),
        ("protokoll", "Protokoll"),
    ];

    for (needle, label) in TOPICS {
        if lower.contains(needle) {
            return Some((*label).to_string());
        }
    }

    folder_name.map(|f| f.to_string())
}

fn sanitize_filename_segment(raw: &str, max_len: usize) -> String {
    let mut out = String::new();
    let mut last_sep = false;

    for ch in raw.trim().chars() {
        let mapped = match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü' | 'ß' => {
                last_sep = false;
                Some(ch)
            }
            ' ' | '_' | '/' | '\\' | ':' | '.' | ',' | ';' => {
                if !last_sep && !out.is_empty() {
                    last_sep = true;
                    Some('_')
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
            if out.chars().count() >= max_len {
                break;
            }
        }
    }

    out.trim_matches('_').to_string()
}

/// Detects German deadlines / due dates (e.g. "zahlbar bis 30.04.2026", "Kündigungsfrist 31.12.2026").
pub fn extract_due_date(text: &str) -> (Option<String>, Option<String>) {
    let sample: String = text.chars().take(6000).collect();
    let patterns: &[(&str, &str)] = &[
        (
            r"(?i)(zahlbar\s+bis(?:\s+zum)?|fällig\s+(?:am|bis)|faellig\s+(?:am|bis)|fälligkeitsdatum|faelligkeitsdatum|zahlungsziel)[:\s]{1,12}((?:0?[1-9]|[12]\d|3[01])\.(?:0?[1-9]|1[0-2])\.(?:19\d{2}|20\d{2})|(?:19\d{2}|20\d{2})-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01]))",
            "Zahlbar bis",
        ),
        (
            r"(?i)(kündigungsfrist|kuendigungsfrist|kündbar\s+bis|kuendbar\s+bis|vertragsende|laufzeit\s+bis)[:\s]{1,12}((?:0?[1-9]|[12]\d|3[01])\.(?:0?[1-9]|1[0-2])\.(?:19\d{2}|20\d{2})|(?:19\d{2}|20\d{2})-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01]))",
            "Kündigungsfrist",
        ),
        (
            r"(?i)(garantie\s+bis|gewährleistung\s+bis|gewaehrleistung\s+bis|gültig\s+bis|gueltig\s+bis)[:\s]{1,12}((?:0?[1-9]|[12]\d|3[01])\.(?:0?[1-9]|1[0-2])\.(?:19\d{2}|20\d{2})|(?:19\d{2}|20\d{2})-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01]))",
            "Gültig / Garantie bis",
        ),
    ];

    for (pat, label) in patterns {
        if let Ok(re) = Regex::new(pat) {
            if let Some(cap) = re.captures(&sample) {
                if let Some(iso) = parse_german_or_iso_date(&cap[2]) {
                    return (Some(iso), Some((*label).to_string()));
                }
            }
        }
    }

    (None, None)
}

fn parse_german_or_iso_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(iso) = validate_iso_date(trimmed) {
        return Some(iso);
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() == 3 {
        let day: u32 = parts[0].parse().ok()?;
        let month: u32 = parts[1].parse().ok()?;
        let year: u32 = parts[2].parse().ok()?;
        return validate_iso_date(&format!("{year:04}-{month:02}-{day:02}"));
    }
    None
}

/// Infers up to 3 helpful local tags (reusing existing user tags first, plus tax/warranty/urgent hints).
pub fn infer_tags(
    file_name: &str,
    extracted_text: &str,
    doc_date: Option<&str>,
    existing_tags: &[String],
) -> Vec<String> {
    let combined = normalize_for_matching(&format!("{file_name}\n{extracted_text}"));
    let mut result: Vec<String> = Vec::new();

    // 1. Match existing user tags first
    for tag in existing_tags {
        let norm_tag = normalize_for_matching(tag);
        if norm_tag.len() >= 3 && combined.contains(&norm_tag) {
            push_unique(&mut result, tag);
            if result.len() >= 3 {
                return result;
            }
        }
    }

    // 2. Smart German household tags
    let year = doc_date
        .and_then(|d| d.get(0..4))
        .unwrap_or("2026");

    if combined.contains("finanzamt")
        || combined.contains("steuerbescheid")
        || combined.contains("einkommensteuer")
        || combined.contains("lohnsteuer")
        || combined.contains("spendenquittung")
        || combined.contains("nebenkostenabrechnung")
    {
        push_unique(&mut result, &format!("Steuer {year}"));
    }

    if combined.contains("garantie") || combined.contains("gewaehrleistung") {
        push_unique(&mut result, "Garantie");
    }

    if combined.contains("mahnung") || combined.contains("kuendigung") {
        push_unique(&mut result, "Wichtig");
    }

    result.truncate(3);
    result
}

/// Heuristic fallback for short German summary & concrete action badge when Ollama is offline.
pub fn infer_summary_and_action(
    file_name: &str,
    extracted_text: &str,
    sender: Option<&str>,
    due_date: Option<&str>,
    due_label: Option<&str>,
) -> (Option<String>, Option<String>, Option<String>) {
    let lower = normalize_for_matching(&format!("{file_name}\n{extracted_text}"));

    let short_due = due_date.and_then(|d| {
        let parts: Vec<&str> = d.split('-').collect();
        if parts.len() == 3 {
            Some(format!("{}.{}.", parts[2], parts[1]))
        } else {
            None
        }
    });

    let (action_item, action_type) = if lower.contains("mahnung")
        || lower.contains("zahlbar bis")
        || lower.contains("bitte ueberweisen")
        || lower.contains("gesamtbetrag")
        || lower.contains("rechnungsbetrag")
    {
        let item = match &short_due {
            Some(d) => format!("Überweisen bis {d}"),
            None => "Zahlung prüfen".to_string(),
        };
        (Some(item), Some("pay".to_string()))
    } else if lower.contains("unterschreiben")
        || lower.contains("unterschrift")
        || lower.contains("bitte unterzeichnen")
    {
        (Some("Unterschreiben".to_string()), Some("sign".to_string()))
    } else if lower.contains("bitte antworten")
        || lower.contains("rueckmeldung")
        || lower.contains("einspruch")
        || lower.contains("kuendigungsfrist")
    {
        let item = match &short_due {
            Some(d) => format!("Frist prüfen ({d})"),
            None => "Rückmeldung / Frist prüfen".to_string(),
        };
        (Some(item), Some("reply".to_string()))
    } else if let Some(d) = &short_due {
        let lbl = due_label.unwrap_or("Frist");
        (Some(format!("{lbl} {d}")), Some("review".to_string()))
    } else {
        (Some("Nur Ablage".to_string()), Some("archive".to_string()))
    };

    let clean_snippet: String = extracted_text
        .lines()
        .map(str::trim)
        .filter(|l| l.len() >= 12)
        .take(3)
        .collect::<Vec<_>>()
        .join(" ");

    let summary = if clean_snippet.is_empty() {
        sender.map(|s| format!("Dokument von {s} ({file_name})."))
    } else {
        let clipped: String = clean_snippet.chars().take(240).collect();
        let prefix = match sender {
            Some(s) => format!("{s}: "),
            None => String::new(),
        };
        Some(format!("{prefix}{clipped}"))
    };

    (summary, action_item, action_type)
}
