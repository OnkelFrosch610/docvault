use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

pub const INBOX_DIR_NAME: &str = "_inbox";
pub const TRASH_DIR_NAME: &str = "_trash";

const IGNORED_IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "gif", "webp", "bmp", "tif", "tiff", "svg", "ico",
    "raw", "cr2", "nef", "arw", "dng", "avif",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTypeSupport {
    Supported { ext: String, mime_type: String },
    IgnoredImage { ext: String },
    Unsupported { ext: String },
}

pub fn classify_file_type(file_name: &str) -> FileTypeSupport {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    if ext.is_empty() {
        return FileTypeSupport::Unsupported {
            ext: "(keine Endung)".to_string(),
        };
    }

    if IGNORED_IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return FileTypeSupport::IgnoredImage { ext };
    }

    let mime = match ext.as_str() {
        "pdf" => Some("application/pdf"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "odt" => Some("application/vnd.oasis.opendocument.text"),
        "txt" => Some("text/plain"),
        "md" => Some("text/markdown"),
        "csv" => Some("text/csv"),
        "xlsx" => Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "eml" => Some("message/rfc822"),
        _ => None,
    };

    match mime {
        Some(mime_type) => FileTypeSupport::Supported {
            ext,
            mime_type: mime_type.to_string(),
        },
        None => FileTypeSupport::Unsupported { ext },
    }
}

#[derive(Debug, Clone)]
pub struct VaultStorage {
    vault_root: PathBuf,
}

impl VaultStorage {
    pub fn new(vault_root: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(&vault_root)?;
        let canonical = fs::canonicalize(&vault_root).unwrap_or(vault_root);
        let inbox = canonical.join(INBOX_DIR_NAME);
        fs::create_dir_all(&inbox)?;
        let trash = canonical.join(TRASH_DIR_NAME);
        fs::create_dir_all(&trash)?;
        Ok(Self {
            vault_root: canonical,
        })
    }

    pub fn vault_root(&self) -> &Path {
        &self.vault_root
    }

    pub fn inbox_dir(&self) -> PathBuf {
        self.vault_root.join(INBOX_DIR_NAME)
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.vault_root.join(TRASH_DIR_NAME)
    }

    /// Validates and sanitizes a folder segment so it cannot escape the vault or create OS issues.
    pub fn validate_folder_name(raw: &str) -> AppResult<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(AppError::Validation(
                "Ordnername darf nicht leer sein.".to_string(),
            ));
        }
        if trimmed.len() > 120 {
            return Err(AppError::Validation(
                "Ordnername darf maximal 120 Zeichen lang sein.".to_string(),
            ));
        }
        if trimmed.eq_ignore_ascii_case(INBOX_DIR_NAME)
            || trimmed.eq_ignore_ascii_case(TRASH_DIR_NAME)
        {
            return Err(AppError::Validation(
                "Die Namen '_inbox' und '_trash' sind reserviert.".to_string(),
            ));
        }
        if trimmed == "." || trimmed == ".." || trimmed.starts_with('.') {
            return Err(AppError::Validation(
                "Ordnername darf nicht mit einem Punkt beginnen.".to_string(),
            ));
        }
        let forbidden = ['/', '\\', ':', '*', '?', '"', '<', '>', '|', '\0'];
        if trimmed
            .chars()
            .any(|c| forbidden.contains(&c) || c.is_control())
        {
            return Err(AppError::Validation(
                "Ordnername enthaelt ungueltige Pfadzeichen.".to_string(),
            ));
        }
        Ok(trimmed.to_string())
    }

    /// Sanitizes an imported file name (strips directory components and forbidden chars).
    pub fn sanitize_file_name(raw: &str) -> AppResult<String> {
        let base = Path::new(raw)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(raw)
            .trim();

        if base.is_empty() || base == "." || base == ".." {
            return Err(AppError::Validation(
                "Dateiname ist ungueltig.".to_string(),
            ));
        }

        let cleaned: String = base
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                    || c.is_control()
                {
                    '_'
                } else {
                    c
                }
            })
            .collect();

        Ok(cleaned)
    }

    /// Verifies that a target path is strictly within `vault_root` without parent-dir traversal.
    pub fn ensure_within_vault(&self, candidate: &Path) -> AppResult<PathBuf> {
        for comp in candidate.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(AppError::Validation(
                    "Pfad darf keine '..'-Segmente enthalten.".to_string(),
                ));
            }
        }
        if !candidate.starts_with(&self.vault_root) {
            return Err(AppError::Validation(
                "Pfad liegt ausserhalb des lokalen Dokumenten-Tresors.".to_string(),
            ));
        }
        Ok(candidate.to_path_buf())
    }

    /// Converts an absolute vault path into a clean display path relative to vault_root.
    pub fn relative_display_path(&self, abs_path: &Path) -> String {
        abs_path
            .strip_prefix(&self.vault_root)
            .unwrap_or(abs_path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    /// Computes a collision-free file path inside `target_dir`.
    pub fn unique_file_path(&self, target_dir: &Path, desired_name: &str) -> AppResult<(PathBuf, String)> {
        let safe_name = Self::sanitize_file_name(desired_name)?;
        let initial = self.ensure_within_vault(&target_dir.join(&safe_name))?;
        if !initial.exists() {
            return Ok((initial, safe_name));
        }

        let path_obj = Path::new(&safe_name);
        let stem = path_obj
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&safe_name);
        let ext = path_obj.extension().and_then(|e| e.to_str());

        for idx in 1..=10_000 {
            let candidate_name = match ext {
                Some(e) => format!("{stem} ({idx}).{e}"),
                None => format!("{stem} ({idx})"),
            };
            let candidate_path = self.ensure_within_vault(&target_dir.join(&candidate_name))?;
            if !candidate_path.exists() {
                return Ok((candidate_path, candidate_name));
            }
        }

        Err(AppError::Conflict(format!(
            "Kein freier Dateiname fuer '{safe_name}' gefunden."
        )))
    }

    /// Moves a file safely on disk. Supports case-only renames on APFS and cross-filesystem fallback.
    pub fn move_file_on_disk(&self, from: &Path, to: &Path) -> AppResult<()> {
        self.ensure_within_vault(from)?;
        self.ensure_within_vault(to)?;

        if from == to {
            return Ok(());
        }
        if !from.exists() {
            return Err(AppError::NotFound(format!(
                "Quelldatei auf der Platte nicht gefunden: {}",
                from.display()
            )));
        }

        let case_only_rename = from
            .to_string_lossy()
            .eq_ignore_ascii_case(&to.to_string_lossy());

        if !case_only_rename && to.exists() {
            return Err(AppError::Conflict(format!(
                "Zieldatei existiert bereits: {}",
                to.display()
            )));
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }

        if case_only_rename {
            let tmp_name = format!(
                ".docvault_rename_file_{}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            );
            let tmp_path = from.with_file_name(tmp_name);
            fs::rename(from, &tmp_path)?;
            if let Err(err) = fs::rename(&tmp_path, to) {
                let _ = fs::rename(&tmp_path, from);
                return Err(err.into());
            }
            return Ok(());
        }

        match fs::rename(from, to) {
            Ok(()) => Ok(()),
            Err(_) => {
                // Cross-device fallback: copy to sibling temporary file, rename, then remove source
                let tmp_name = format!(
                    ".docvault_tmp_{}",
                    to.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("file")
                );
                let tmp_path = to
                    .parent()
                    .unwrap_or(&self.vault_root)
                    .join(tmp_name);
                fs::copy(from, &tmp_path)?;
                if let Err(err) = fs::rename(&tmp_path, to) {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(err.into());
                }
                if let Err(err) = fs::remove_file(from) {
                    // Roll back destination if source cleanup fails
                    let _ = fs::remove_file(to);
                    return Err(err.into());
                }
                Ok(())
            }
        }
    }

    pub fn move_dir_on_disk(&self, from: &Path, to: &Path) -> AppResult<()> {
        self.ensure_within_vault(from)?;
        self.ensure_within_vault(to)?;
        if from == to {
            return Ok(());
        }
        let case_only_rename = from
            .to_string_lossy()
            .eq_ignore_ascii_case(&to.to_string_lossy());
        if !case_only_rename && to.exists() {
            return Err(AppError::Conflict(format!(
                "Zielordner existiert bereits auf der Platte: {}",
                to.display()
            )));
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        if from.exists() {
            if case_only_rename {
                let tmp = from.with_file_name(format!(
                    ".docvault_rename_tmp_{}",
                    chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
                ));
                fs::rename(from, &tmp)?;
                if let Err(err) = fs::rename(&tmp, to) {
                    let _ = fs::rename(&tmp, from);
                    return Err(err.into());
                }
            } else {
                fs::rename(from, to)?;
            }
        } else {
            fs::create_dir_all(to)?;
        }
        Ok(())
    }

    pub fn create_dir_on_disk(&self, path: &Path) -> AppResult<()> {
        self.ensure_within_vault(path)?;
        fs::create_dir_all(path)?;
        Ok(())
    }

    pub fn remove_dir_tree_on_disk(&self, path: &Path) -> AppResult<()> {
        self.ensure_within_vault(path)?;
        if path == self.vault_root || path == self.inbox_dir() || path == self.trash_dir() {
            return Err(AppError::Validation(
                "Stammverzeichnis, Posteingang oder Papierkorb kann nicht geloescht werden."
                    .to_string(),
            ));
        }
        if path.exists() {
            fs::remove_dir_all(path)?;
        }
        Ok(())
    }

    pub fn copy_into_vault(
        &self,
        source: &Path,
        target_dir: &Path,
        desired_name: &str,
    ) -> AppResult<(PathBuf, String, u64)> {
        self.ensure_within_vault(target_dir)?;
        fs::create_dir_all(target_dir)?;
        let (dest_path, final_name) = self.unique_file_path(target_dir, desired_name)?;
        let bytes_written = fs::copy(source, &dest_path)?;
        Ok((dest_path, final_name, bytes_written))
    }

    pub fn write_bytes_into_vault(
        &self,
        bytes: &[u8],
        target_dir: &Path,
        desired_name: &str,
    ) -> AppResult<(PathBuf, String, u64)> {
        self.ensure_within_vault(target_dir)?;
        fs::create_dir_all(target_dir)?;
        let (dest_path, final_name) = self.unique_file_path(target_dir, desired_name)?;
        fs::write(&dest_path, bytes)?;
        Ok((dest_path, final_name, bytes.len() as u64))
    }
}

pub fn sha256_file(path: &Path) -> AppResult<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}
