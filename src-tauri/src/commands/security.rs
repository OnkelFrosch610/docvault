#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};
#[cfg(target_os = "macos")]
use std::os::raw::c_char;
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngCore;
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};
use tauri::State;

use crate::commands::folders::get_folder_by_id;
use crate::error::{AppError, AppResult};
use crate::models::{Folder, SecurityStatus};
use crate::state::AppState;

const DVENC_MAGIC: &[u8; 6] = b"DVENC1";
const DVENC_EXT: &str = ".dvenc";
const KEY_FILE_NAME: &str = ".vault_secret_key";

#[cfg(target_os = "macos")]
extern "C" {
    fn docvault_macos_biometric_available() -> i32;
    fn docvault_macos_authenticate_biometric(
        utf8_reason: *const c_char,
        out_error: *mut *mut c_char,
    ) -> i32;
    fn docvault_macos_platform_free(ptr: *mut c_char);
}

// =========================================================================
// Pure Rust AES-256-GCM Authenticated Encryption Primitives
// =========================================================================

pub fn is_dvenc_bytes(bytes: &[u8]) -> bool {
    bytes.len() > DVENC_MAGIC.len() + 12 && &bytes[..6] == DVENC_MAGIC
}

pub fn encrypt_bytes_aes256gcm(key: &[u8; 32], plaintext: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("AES-256-GCM Init fehlgeschlagen: {e}")))?;

    let mut nonce_bytes = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| AppError::Internal(format!("AES-256-GCM Verschluesselung fehlgeschlagen: {e}")))?;

    let mut out = Vec::with_capacity(DVENC_MAGIC.len() + 12 + ciphertext.len());
    out.extend_from_slice(DVENC_MAGIC);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_bytes_aes256gcm(key: &[u8; 32], data: &[u8]) -> AppResult<Vec<u8>> {
    if !is_dvenc_bytes(data) {
        return Err(AppError::Validation(
            "Datei hat kein gueltiges DocVault AES-256-GCM Format (DVENC1).".to_string(),
        ));
    }
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("AES-256-GCM Init fehlgeschlagen: {e}")))?;
    let nonce = Nonce::from_slice(&data[6..18]);
    let plaintext = cipher
        .decrypt(nonce, &data[18..])
        .map_err(|_| AppError::Validation("Entschluesselung fehlgeschlagen (Schluessel oder Integritaet ungueltig).".to_string()))?;
    Ok(plaintext)
}

/// Loads or initializes the 256-bit local master key (chmod 0600 inside app config dir).
pub fn load_or_create_master_key(state: &AppState) -> AppResult<[u8; 32]> {
    let key_path = state.app_config_dir.join(KEY_FILE_NAME);
    if key_path.exists() {
        let raw = std::fs::read(&key_path)?;
        if raw.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&raw);
            return Ok(key);
        }
    }

    let mut key = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut key);
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&key_path, &key)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
    }

    Ok(key)
}

/// Reads a managed vault file, transparently decrypting AES-256-GCM in RAM if `is_encrypted`.
pub fn read_document_bytes_decrypted(
    state: &AppState,
    disk_path: &Path,
    is_encrypted: bool,
) -> AppResult<Vec<u8>> {
    if is_encrypted && !state.is_secret_unlocked() {
        return Err(AppError::Validation(
            "Dieses Dokument liegt in einem geschuetzten Secret-Ordner. Bitte zuerst per Touch ID entsperren."
                .to_string(),
        ));
    }
    let raw = std::fs::read(disk_path)?;
    if is_encrypted || is_dvenc_bytes(&raw) {
        let key = load_or_create_master_key(state)?;
        decrypt_bytes_aes256gcm(&key, &raw)
    } else {
        Ok(raw)
    }
}

/// Encrypts a plain vault file on disk into `<path>.dvenc` atomically and removes the plain file.
pub fn encrypt_vault_file_on_disk(state: &AppState, plain_path: &Path) -> AppResult<PathBuf> {
    let storage = state.storage_snapshot();
    storage.ensure_within_vault(plain_path)?;

    let raw = std::fs::read(plain_path)?;
    if is_dvenc_bytes(&raw) {
        return Ok(plain_path.to_path_buf());
    }

    let key = load_or_create_master_key(state)?;
    let encrypted = encrypt_bytes_aes256gcm(&key, &raw)?;

    let enc_path = if plain_path
        .to_string_lossy()
        .ends_with(DVENC_EXT)
    {
        plain_path.to_path_buf()
    } else {
        PathBuf::from(format!("{}{DVENC_EXT}", plain_path.to_string_lossy()))
    };
    storage.ensure_within_vault(&enc_path)?;

    let tmp_path = PathBuf::from(format!("{}.docvault_enc_tmp", enc_path.to_string_lossy()));
    std::fs::write(&tmp_path, &encrypted)?;
    std::fs::rename(&tmp_path, &enc_path)?;
    if enc_path != plain_path && plain_path.exists() {
        let _ = std::fs::remove_file(plain_path);
    }
    Ok(enc_path)
}

/// Decrypts an encrypted `.dvenc` vault file back to its plain path atomically.
pub fn decrypt_vault_file_on_disk(state: &AppState, enc_path: &Path) -> AppResult<PathBuf> {
    let storage = state.storage_snapshot();
    storage.ensure_within_vault(enc_path)?;

    let raw = std::fs::read(enc_path)?;
    if !is_dvenc_bytes(&raw) {
        return Ok(enc_path.to_path_buf());
    }

    let key = load_or_create_master_key(state)?;
    let plain = decrypt_bytes_aes256gcm(&key, &raw)?;

    let enc_str = enc_path.to_string_lossy();
    let plain_path = if let Some(stripped) = enc_str.strip_suffix(DVENC_EXT) {
        PathBuf::from(stripped)
    } else {
        enc_path.to_path_buf()
    };
    storage.ensure_within_vault(&plain_path)?;

    let tmp_path = PathBuf::from(format!("{}.docvault_dec_tmp", plain_path.to_string_lossy()));
    std::fs::write(&tmp_path, &plain)?;
    std::fs::rename(&tmp_path, &plain_path)?;
    if plain_path != enc_path && enc_path.exists() {
        let _ = std::fs::remove_file(enc_path);
    }
    Ok(plain_path)
}

pub fn is_folder_in_secret_subtree(conn: &rusqlite::Connection, folder_id: i64) -> AppResult<bool> {
    let is_sec: bool = conn.query_row(
        "WITH RECURSIVE anc(id, parent_id, is_secret) AS (
            SELECT id, parent_id, is_secret FROM folders WHERE id = ?1
            UNION ALL
            SELECT f.id, f.parent_id, f.is_secret FROM folders f
            INNER JOIN anc a ON f.id = a.parent_id
         )
         SELECT EXISTS(SELECT 1 FROM anc WHERE is_secret = 1)",
        params![folder_id],
        |r| r.get(0),
    )?;
    Ok(is_sec)
}

// =========================================================================
// Tauri Commands: Touch ID, App Lock, Secret PIN & Secret Folders
// =========================================================================

#[tauri::command]
pub fn get_security_status(state: State<'_, AppState>) -> AppResult<SecurityStatus> {
    get_security_status_core(&state)
}

#[tauri::command]
pub fn lock_vault(state: State<'_, AppState>) -> AppResult<SecurityStatus> {
    let lock_enabled = state
        .db
        .get_setting_value("vault_lock_enabled")?
        .map(|v| v == "true")
        .unwrap_or(false);
    state.set_secret_unlocked(false);
    if lock_enabled {
        state.set_app_locked(true);
    }
    get_security_status_core(&state)
}

#[tauri::command]
pub async fn set_vault_lock_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> AppResult<SecurityStatus> {
    #[cfg(not(target_os = "macos"))]
    if enabled {
        let has_pin = state
            .db
            .get_setting_value("vault_pin_hash")?
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        if !has_pin {
            return Err(AppError::Validation(
                "Bitte richte zuerst eine Tresor-PIN ein, bevor du die App-Sperre unter Windows/Linux aktivierst."
                    .to_string(),
            ));
        }
    }

    if !enabled {
        // Confirm identity before turning off the vault lock
        authenticate_macos_owner("Tresor-Sperre deaktivieren").await?;
        state.set_app_locked(false);
    } else {
        authenticate_macos_owner("Tresor-Sperre aktivieren").await?;
    }
    state
        .db
        .set_setting_value("vault_lock_enabled", if enabled { "true" } else { "false" })?;
    get_security_status_core(&state)
}

#[tauri::command]
pub async fn unlock_with_touch_id(
    state: State<'_, AppState>,
    reason: Option<String>,
    unlock_app: Option<bool>,
    unlock_secrets: Option<bool>,
) -> AppResult<SecurityStatus> {
    #[cfg(not(target_os = "macos"))]
    {
        let has_pin = state
            .db
            .get_setting_value("vault_pin_hash")?
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        if has_pin {
            return Err(AppError::Validation(
                "Bitte gib deine Tresor-PIN zum Entsperren ein.".to_string(),
            ));
        }
    }

    let prompt = reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("DocVault Tresor & geschützte Ordner entsperren")
        .to_string();

    authenticate_macos_owner(&prompt).await?;

    if unlock_app.unwrap_or(true) {
        state.set_app_locked(false);
    }
    if unlock_secrets.unwrap_or(true) {
        state.set_secret_unlocked(true);
    }
    get_security_status_core(&state)
}

#[tauri::command]
pub fn set_secret_pin(state: State<'_, AppState>, pin: Option<String>) -> AppResult<SecurityStatus> {
    set_secret_pin_core(&state, pin.as_deref())
}

#[tauri::command]
pub fn unlock_with_pin(state: State<'_, AppState>, pin: String) -> AppResult<SecurityStatus> {
    unlock_with_pin_core(&state, &pin)
}

#[tauri::command]
pub async fn set_folder_secret(
    state: State<'_, AppState>,
    folder_id: i64,
    is_secret: bool,
) -> AppResult<Folder> {
    if !state.is_secret_unlocked() {
        let msg = if is_secret {
            "Ordner mit AES-256-GCM schützen (Secret-Ordner)"
        } else {
            "Secret-Ordner entschlüsseln und Schutz aufheben"
        };
        authenticate_macos_owner(msg).await?;
        state.set_secret_unlocked(true);
    }
    set_folder_secret_core(&state, folder_id, is_secret)
}

// =========================================================================
// Core Functions (Directly Testable in `cargo test`)
// =========================================================================

pub fn get_security_status_core(state: &AppState) -> AppResult<SecurityStatus> {
    let vault_lock_enabled = state
        .db
        .get_setting_value("vault_lock_enabled")?
        .map(|v| v == "true")
        .unwrap_or(false);
    let has_pin = state
        .db
        .get_setting_value("vault_pin_hash")?
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let global_shortcut = state
        .db
        .get_setting_value("global_shortcut")?
        .unwrap_or_else(|| "Alt+Shift+D".to_string());

    let (secret_folders_count, encrypted_docs_count): (i64, i64) = {
        let conn = state.db.lock()?;
        let sf: i64 =
            conn.query_row("SELECT COUNT(*) FROM folders WHERE is_secret = 1", [], |r| {
                r.get(0)
            })?;
        let ed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM documents WHERE is_encrypted = 1 AND deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        (sf, ed)
    };

    #[cfg(target_os = "macos")]
    let bio_code = unsafe { docvault_macos_biometric_available() };
    #[cfg(not(target_os = "macos"))]
    let bio_code = 0;

    let (biometric_available, biometric_label) = match bio_code {
        2 => (true, "Touch ID / macOS Passwort".to_string()),
        1 => (true, "macOS System-Passwort".to_string()),
        _ => (false, "Tresor-PIN (AES-256-GCM)".to_string()),
    };

    Ok(SecurityStatus {
        biometric_available,
        biometric_label,
        vault_lock_enabled,
        app_locked: state.is_app_locked(),
        secret_unlocked: state.is_secret_unlocked(),
        secret_folders_count,
        encrypted_docs_count,
        has_pin,
        global_shortcut,
    })
}

pub fn set_secret_pin_core(state: &AppState, raw_pin: Option<&str>) -> AppResult<SecurityStatus> {
    match raw_pin.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pin) => {
            if pin.len() < 4 {
                return Err(AppError::Validation(
                    "Tresor-PIN muss mindestens 4 Zeichen lang sein.".to_string(),
                ));
            }
            let mut salt = [0u8; 16];
            rand::rngs::OsRng.fill_bytes(&mut salt);
            let salt_hex = hex::encode(salt);
            let hash = derive_pin_hash(pin, &salt_hex);
            state.db.set_setting_value("vault_pin_salt", &salt_hex)?;
            state.db.set_setting_value("vault_pin_hash", &hash)?;
        }
        None => {
            state.db.set_setting_value("vault_pin_salt", "")?;
            state.db.set_setting_value("vault_pin_hash", "")?;
        }
    }
    get_security_status_core(state)
}

pub fn unlock_with_pin_core(state: &AppState, pin: &str) -> AppResult<SecurityStatus> {
    let salt = state.db.get_setting_value("vault_pin_salt")?.unwrap_or_default();
    let expected = state.db.get_setting_value("vault_pin_hash")?.unwrap_or_default();
    if expected.is_empty() {
        return Err(AppError::Validation(
            "Noch keine Tresor-PIN eingerichtet. Entsperre per Touch ID oder lege in den Einstellungen eine PIN fest."
                .to_string(),
        ));
    }
    let candidate = derive_pin_hash(pin.trim(), &salt);
    if candidate != expected {
        return Err(AppError::Validation("Falsche Tresor-PIN.".to_string()));
    }
    state.set_app_locked(false);
    state.set_secret_unlocked(true);
    get_security_status_core(state)
}

fn derive_pin_hash(pin: &str, salt_hex: &str) -> String {
    // 100,000 iterated SHA-256 rounds with unique salt
    let mut buf = format!("{salt_hex}:{pin}").into_bytes();
    for _ in 0..100_000 {
        let mut h = Sha256::new();
        h.update(&buf);
        buf = h.finalize().to_vec();
    }
    hex::encode(buf)
}

pub fn set_folder_secret_core(
    state: &AppState,
    folder_id: i64,
    is_secret: bool,
) -> AppResult<Folder> {
    // Gather all documents inside this folder subtree
    let docs: Vec<(i64, String, bool)> = {
        let conn = state.db.lock()?;
        let _ = get_folder_by_id(&conn, folder_id)?;
        let mut stmt = conn.prepare(
            "WITH RECURSIVE sub(fid) AS (
                SELECT id FROM folders WHERE id = ?1
                UNION ALL
                SELECT f.id FROM folders f INNER JOIN sub s ON f.parent_id = s.fid
             )
             SELECT d.id, d.disk_path, d.is_encrypted
             FROM documents d
             INNER JOIN sub s ON d.folder_id = s.fid
             WHERE d.deleted_at IS NULL",
        )?;
        let rows = stmt
            .query_map(params![folder_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };

    // Transform files on disk first (encrypt with AES-256-GCM or decrypt cleanly)
    let mut updates: Vec<(i64, String, bool)> = Vec::new();
    for (doc_id, disk_path_str, currently_encrypted) in docs {
        let path = PathBuf::from(&disk_path_str);
        if !path.exists() {
            continue;
        }
        if is_secret && !currently_encrypted {
            let new_path = encrypt_vault_file_on_disk(state, &path)?;
            updates.push((doc_id, new_path.to_string_lossy().to_string(), true));
        } else if !is_secret && currently_encrypted {
            let new_path = decrypt_vault_file_on_disk(state, &path)?;
            updates.push((doc_id, new_path.to_string_lossy().to_string(), false));
        }
    }

    let mut conn = state.db.lock()?;
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE folders
         SET is_secret = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = ?2",
        params![if is_secret { 1 } else { 0 }, folder_id],
    )?;

    for (doc_id, new_path, enc) in updates {
        tx.execute(
            "UPDATE documents
             SET disk_path = ?1, is_encrypted = ?2,
                 updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?3",
            params![&new_path, if enc { 1 } else { 0 }, doc_id],
        )?;
    }

    tx.commit()?;
    get_folder_by_id(&conn, folder_id)
}

async fn authenticate_macos_owner(reason: &str) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        let reason_owned = reason.to_string();
        tokio::task::spawn_blocking(move || {
            let c_reason = CString::new(reason_owned)
                .map_err(|_| AppError::Validation("Ungueltiger Authentifizierungsgrund.".to_string()))?;
            let mut err_ptr: *mut c_char = std::ptr::null_mut();
            let ok = unsafe {
                docvault_macos_authenticate_biometric(c_reason.as_ptr(), &mut err_ptr)
            };
            if !err_ptr.is_null() {
                let msg = unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() };
                unsafe { docvault_macos_platform_free(err_ptr) };
                return Err(AppError::Validation(msg));
            }
            if ok == 0 {
                return Err(AppError::Validation(
                    "Touch ID / Authentifizierung wurde abgebrochen.".to_string(),
                ));
            }
            Ok(())
        })
        .await
        .map_err(|e| AppError::Internal(format!("Auth-Thread Fehler: {e}")))?
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = reason;
        Ok(())
    }
}

/// Helper: checks whether a document is currently accessible (not locked inside a secret folder).
pub fn ensure_document_accessible(state: &AppState, document_id: i64) -> AppResult<bool> {
    let conn = state.db.lock()?;
    let enc_opt: Option<i64> = conn
        .query_row(
            "SELECT is_encrypted FROM documents WHERE id = ?1",
            params![document_id],
            |r| r.get(0),
        )
        .optional()?;
    let is_enc = enc_opt.unwrap_or(0) != 0;
    if is_enc && !state.is_secret_unlocked() {
        return Err(AppError::Validation(if cfg!(target_os = "macos") {
            "Geschuetztes Dokument gesperrt — bitte zuerst per Touch ID oder PIN entsperren."
                .to_string()
        } else {
            "Geschuetztes Dokument gesperrt — bitte zuerst den Secret-Ordner entsperren."
                .to_string()
        }));
    }
    Ok(is_enc)
}
