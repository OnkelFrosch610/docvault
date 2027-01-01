use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Datenbankfehler: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Dateisystemfehler: {0}")]
    Io(#[from] std::io::Error),

    #[error("Ungueltige Eingabe: {0}")]
    Validation(String),

    #[error("Nicht gefunden: {0}")]
    NotFound(String),

    #[error("Konflikt: {0}")]
    Conflict(String),

    #[error("Lokale KI-Schnittstelle: {0}")]
    Ai(String),

    #[error("Interner Fehler: {0}")]
    Internal(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
