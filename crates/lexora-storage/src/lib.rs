//! Native SQLite adapters; dictionary packages and personal learning records remain separate.

use lexora_dictionary::PackageError;
use thiserror::Error;

/// Failures opening, installing or updating local content.
#[derive(Debug, Error)]
pub enum StorageError {
    /// The database could not carry out an operation.
    #[error("sqlite operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// A record could not be serialized or decoded.
    #[error("stored record is invalid: {0}")]
    Json(#[from] serde_json::Error),
    /// A dictionary package did not pass domain validation.
    #[error(transparent)]
    Package(#[from] PackageError),
    /// The caller supplied a timestamp SQLite cannot represent.
    #[error("saved word timestamps must fit sqlite's signed integer range")]
    Timestamp,
    /// A package could not be read or safely promoted.
    #[error("filesystem operation failed: {0}")]
    Io(#[from] std::io::Error),
    /// A database failed integrity or format validation.
    #[error("invalid database: {0}")]
    Invalid(String),
    /// A newer application owns the personal database schema.
    #[error("personal database schema {0} is newer than this application supports")]
    UnsupportedSchema(u32),
    /// Learning records failed semantic validation.
    #[error(transparent)]
    Learning(#[from] lexora_learning::LearningError),
}

mod dictionary;
pub use dictionary::{DictionaryImport, DictionaryStore};

mod personal;
pub use personal::Wordbook;

/// Atomically replaces an explicitly selected file after its full contents have been synced.
///
/// # Errors
/// Returns IO failures and preserves the destination if staging fails.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), StorageError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let stage = tempfile::NamedTempFile::new_in(parent)?;
    std::fs::write(stage.path(), bytes)?;
    stage.as_file().sync_all()?;
    stage.persist(path).map_err(|e| e.error)?;
    Ok(())
}
