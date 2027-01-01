use base64::Engine;
use regex::Regex;

use crate::storage::{classify_file_type, FileTypeSupport};

#[derive(Debug, Clone)]
pub struct ParsedEmailAttachment {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ParsedEmail {
    pub from: String,
    pub to: String,
    pub subject: String,
    pub date: String,
    pub iso_date: Option<String>,
    pub body: String,
    pub attachments: Vec<ParsedEmailAttachment>,
}

/// Pure-Rust RFC 5322 / MIME `.eml` parser (100 % local, zero network).
/// Handles RFC 2047 encoded headers, multipart trees, quoted-printable, base64,
/// HTML fallback stripping, and extracts supported document attachments.
pub fn parse_eml_bytes(raw: &[u8]) -> ParsedEmail {
    let raw_str = String::from_utf8_lossy(raw);
    let normalized = raw_str.replace("\r\n", "\n");
    let (header_block, body_block) = split_headers_and_body(&normalized);
    let headers = parse_headers(header_block);

    let from = decode_rfc2047(headers.get("from").map(String::as_str).unwrap_or(""));
    let to = decode_rfc2047(headers.get("to").map(String::as_str).unwrap_or(""));
    let subject = decode_rfc2047(headers.get("subject").map(String::as_str).unwrap_or("(Ohne Betreff)"));
    let date = headers
        .get("date")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let iso_date = parse_rfc2822_date_to_iso(&date);

    let mut plain_parts: Vec<String> = Vec::new();
    let mut html_parts: Vec<String> = Vec::new();
    let mut attachments: Vec<ParsedEmailAttachment> = Vec::new();

    walk_mime_entity(
        &headers,
        body_block,
        &mut plain_parts,
        &mut html_parts,
        &mut attachments,
        0,
    );

    let body = if !plain_parts.is_empty() {
        plain_parts.join("\n\n").trim().to_string()
    } else if !html_parts.is_empty() {
        strip_html_to_text(&html_parts.join("\n\n"))
    } else {
        body_block.trim().to_string()
    };

    ParsedEmail {
        from: from.trim().to_string(),
        to: to.trim().to_string(),
        subject: subject.trim().to_string(),
        date,
        iso_date,
        body,
        attachments,
    }
}

pub fn format_eml_as_extracted_text(parsed: &ParsedEmail) -> String {
    let mut lines = Vec::new();
    if !parsed.from.is_empty() {
        lines.push(format!("Absender: {}", parsed.from));
    }
    if !parsed.to.is_empty() {
        lines.push(format!("An: {}", parsed.to));
    }
    if !parsed.subject.is_empty() {
        lines.push(format!("Betreff: {}", parsed.subject));
    }
    if let Some(ref d) = parsed.iso_date {
        lines.push(format!("Datum: {d}"));
    } else if !parsed.date.is_empty() {
        lines.push(format!("Datum: {}", parsed.date));
    }
    if !parsed.attachments.is_empty() {
        let names: Vec<&str> = parsed
            .attachments
            .iter()
            .map(|a| a.file_name.as_str())
            .collect();
        lines.push(format!("Anhaenge: {}", names.join(", ")));
    }
    lines.push(String::new());
    lines.push(parsed.body.clone());
    lines.join("\n")
}

fn split_headers_and_body(input: &str) -> (&str, &str) {
    if let Some(idx) = input.find("\n\n") {
        (&input[..idx], &input[idx + 2..])
    } else {
        (input, "")
    }
}

fn parse_headers(block: &str) -> std::collections::HashMap<String, String> {
    let mut map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut current_key: Option<String> = None;

    for line in block.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && current_key.is_some() {
            if let Some(ref k) = current_key {
                if let Some(v) = map.get_mut(k) {
                    v.push(' ');
                    v.push_str(line.trim());
                }
            }
        } else if let Some(colon) = line.find(':') {
            let key = line[..colon].trim().to_ascii_lowercase();
            let val = line[colon + 1..].trim().to_string();
            map.insert(key.clone(), val);
            current_key = Some(key);
        }
    }
    map
}

fn walk_mime_entity(
    headers: &std::collections::HashMap<String, String>,
    body: &str,
    plain_parts: &mut Vec<String>,
    html_parts: &mut Vec<String>,
    attachments: &mut Vec<ParsedEmailAttachment>,
    depth: usize,
) {
    if depth > 6 {
        return;
    }

    let content_type = headers
        .get("content-type")
        .map(String::as_str)
        .unwrap_or("text/plain");
    let ct_lower = content_type.to_ascii_lowercase();
    let transfer_enc = headers
        .get("content-transfer-encoding")
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let disposition = headers
        .get("content-disposition")
        .map(String::as_str)
        .unwrap_or("");

    if ct_lower.starts_with("multipart/") {
        if let Some(boundary) = extract_header_param(content_type, "boundary") {
            let marker = format!("--{boundary}");
            for raw_part in body.split(&marker).skip(1) {
                let trimmed = raw_part.trim_start_matches(['\r', '\n']);
                if trimmed.starts_with("--") || trimmed.trim().is_empty() {
                    continue;
                }
                let (part_hdr_str, part_body) = split_headers_and_body(trimmed);
                let part_headers = parse_headers(part_hdr_str);
                walk_mime_entity(
                    &part_headers,
                    part_body.trim_end_matches('\n'),
                    plain_parts,
                    html_parts,
                    attachments,
                    depth + 1,
                );
            }
            return;
        }
    }

    // Check if this part is an attachment with a filename
    let file_name = extract_header_param(disposition, "filename")
        .or_else(|| extract_header_param(content_type, "name"))
        .map(|n| decode_rfc2047(&n));

    let is_attachment = disposition.to_ascii_lowercase().contains("attachment")
        || (file_name.is_some() && !ct_lower.starts_with("text/plain") && !ct_lower.starts_with("text/html"));

    if is_attachment {
        if let Some(fname) = file_name {
            if matches!(classify_file_type(&fname), FileTypeSupport::Supported { .. }) {
                let bytes = decode_body_bytes(body, &transfer_enc);
                if !bytes.is_empty() && bytes.len() <= 32 * 1024 * 1024 {
                    attachments.push(ParsedEmailAttachment {
                        file_name: fname,
                        bytes,
                    });
                }
            }
        }
        return;
    }

    let decoded_bytes = decode_body_bytes(body, &transfer_enc);
    let text = match String::from_utf8(decoded_bytes) {
        Ok(u) => u,
        Err(e) => e.into_bytes().into_iter().map(|b| b as char).collect(),
    };

    if ct_lower.starts_with("text/html") {
        html_parts.push(text);
    } else if ct_lower.starts_with("text/plain") || ct_lower.is_empty() {
        plain_parts.push(text);
    }
}

fn decode_body_bytes(body: &str, transfer_enc: &str) -> Vec<u8> {
    match transfer_enc {
        "base64" => {
            let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
            base64::engine::general_purpose::STANDARD
                .decode(compact.as_bytes())
                .unwrap_or_else(|_| body.as_bytes().to_vec())
        }
        "quoted-printable" => decode_quoted_printable(body),
        _ => body.as_bytes().to_vec(),
    }
}

fn decode_quoted_printable(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2; // soft line break
                continue;
            }
            if i + 2 < bytes.len() {
                if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                        out.push(val);
                        i += 3;
                        continue;
                    }
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn extract_header_param(header: &str, param_name: &str) -> Option<String> {
    let pattern = format!(r#"(?i)\b{param_name}\s*=\s*(?:"([^"]+)"|([^;\s]+))"#);
    let re = Regex::new(&pattern).ok()?;
    let cap = re.captures(header)?;
    cap.get(1)
        .or_else(|| cap.get(2))
        .map(|m| m.as_str().trim().to_string())
}

fn decode_rfc2047(input: &str) -> String {
    let Ok(re) = Regex::new(r"=\?([^?]+)\?([bBqQ])\?([^?]+)\?=") else {
        return input.to_string();
    };
    re.replace_all(input, |caps: &regex::Captures<'_>| {
        let enc = caps[2].to_ascii_uppercase();
        let payload = &caps[3];
        let bytes = if enc == "B" {
            base64::engine::general_purpose::STANDARD
                .decode(payload.as_bytes())
                .unwrap_or_else(|_| payload.as_bytes().to_vec())
        } else {
            decode_quoted_printable(&payload.replace('_', " "))
        };
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(e) => e.into_bytes().into_iter().map(|b| b as char).collect(),
        }
    })
    .into_owned()
}

fn parse_rfc2822_date_to_iso(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip optional trailing timezone comment like "(CET)"
    let clean = trimmed.split('(').next().unwrap_or(trimmed).trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(clean) {
        return Some(dt.format("%Y-%m-%d").to_string());
    }
    // Resilient fallback for sloppy real-world RFC 5322 email headers (mismatched/missing weekday)
    let re = Regex::new(
        r"(?i)\b(\d{1,2})\s+(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+((?:19|20)\d{2})\b",
    )
    .ok()?;
    let cap = re.captures(clean)?;
    let day: u32 = cap[1].parse().ok()?;
    let month: u32 = match &cap[2].to_ascii_lowercase()[..3] {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: i32 = cap[3].parse().ok()?;
    chrono::NaiveDate::from_ymd_opt(year, month, day)
        .map(|d| d.format("%Y-%m-%d").to_string())
}

fn strip_html_to_text(html: &str) -> String {
    let mut s = html.to_string();
    if let Ok(style_re) = Regex::new(r"(?is)<(script|style)[^>]*>.*?</(script|style)>") {
        s = style_re.replace_all(&s, "").into_owned();
    }
    if let Ok(br_re) = Regex::new(r"(?i)<(?:br|p|div|li|tr)[^>]*>") {
        s = br_re.replace_all(&s, "\n").into_owned();
    }
    if let Ok(tag_re) = Regex::new(r"<[^>]+>") {
        s = tag_re.replace_all(&s, "").into_owned();
    }
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .to_string()
}
