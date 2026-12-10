//! Error types for mstore.

use mcore::error::Error as McoreError;
use rusqlite::Error as RusqliteError;
use std::io;
use thiserror::Error;
use walkdir::Error as WalkdirError;

/// Result type for mstore operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Comprehensive error type for mstore operations.
#[derive(Debug, Error)]
pub enum Error {
    /// Database operation failed.
    #[error("database error: {0}")]
    Database(#[from] RusqliteError),

    /// I/O operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    /// Serialization/deserialization failed.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Configuration error.
    #[error("configuration error: {0}")]
    Config(String),

    /// Migration error.
    #[error("migration error: {0}")]
    Migration(String),

    /// Integrity verification failed.
    #[error("integrity error: {0}")]
    Integrity(String),

    /// Evidence storage error.
    #[error("evidence error: {0}")]
    Evidence(String),

    /// Backup/restore error.
    #[error("backup error: {0}")]
    Backup(String),

    /// Search/query error.
    #[error("search error: {0}")]
    Search(String),

    /// Validation error.
    #[error("validation error: {0}")]
    Validation(String),

    /// Not found error.
    #[error("not found: {0}")]
    NotFound(String),

    /// Already exists error.
    #[error("already exists: {0}")]
    AlreadyExists(String),

    /// Transaction error.
    #[error("transaction error: {0}")]
    Transaction(String),

    /// Path traversal attempt detected.
    #[error("path traversal attempt: {0}")]
    PathTraversal(String),

    /// Permission denied.
    #[error("permission denied: {0}")]
    PermissionDenied(String),

    /// Mcore error.
    #[error("mcore error: {0}")]
    Mcore(#[from] McoreError),

    /// Walkdir error.
    #[error("walkdir error: {0}")]
    Walkdir(#[from] WalkdirError),

    /// Generic internal error.
    #[error("internal error: {0}")]
    Internal(String),
}

impl Error {
    /// Create a configuration error.
    pub fn config(msg: impl Into<String>) -> Self {
        Self::Config(msg.into())
    }

    /// Create a migration error.
    pub fn migration(msg: impl Into<String>) -> Self {
        Self::Migration(msg.into())
    }

    /// Create an integrity error.
    pub fn integrity(msg: impl Into<String>) -> Self {
        Self::Integrity(msg.into())
    }

    /// Create an evidence error.
    pub fn evidence(msg: impl Into<String>) -> Self {
        Self::Evidence(msg.into())
    }

    /// Create a backup error.
    pub fn backup(msg: impl Into<String>) -> Self {
        Self::Backup(msg.into())
    }

    /// Create a search error.
    pub fn search(msg: impl Into<String>) -> Self {
        Self::Search(msg.into())
    }

    /// Create a validation error.
    pub fn validation(msg: impl Into<String>) -> Self {
        Self::Validation(msg.into())
    }

    /// Create a not found error.
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }

    /// Create an already exists error.
    pub fn already_exists(msg: impl Into<String>) -> Self {
        Self::AlreadyExists(msg.into())
    }

    /// Create a transaction error.
    pub fn transaction(msg: impl Into<String>) -> Self {
        Self::Transaction(msg.into())
    }

    /// Create a path traversal error.
    pub fn path_traversal(msg: impl Into<String>) -> Self {
        Self::PathTraversal(msg.into())
    }

    /// Create a permission denied error.
    pub fn permission_denied(msg: impl Into<String>) -> Self {
        Self::PermissionDenied(msg.into())
    }

    /// Create an internal error.
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
}

impl From<Error> for rusqlite::Error {
    fn from(err: Error) -> Self {
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(1), Some(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_creation() {
        let err = Error::config("test config error");
        assert!(matches!(err, Error::Config(_)));

        let err = Error::not_found("investigation not found");
        assert!(matches!(err, Error::NotFound(_)));
    }
}
