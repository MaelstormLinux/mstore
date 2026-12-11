//! Configuration for mstore.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Configuration for the storage engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct StoreConfig {
    /// Path to the SQLite database file.
    pub database_path: PathBuf,

    /// Path to the evidence storage directory.
    pub evidence_path: PathBuf,

    /// Enable WAL mode for better concurrency.
    #[serde(default = "default_true")]
    pub wal_mode: bool,

    /// Busy timeout in milliseconds.
    #[serde(default = "default_busy_timeout")]
    pub busy_timeout_ms: u32,

    /// Maximum number of database connections in pool.
    #[serde(default = "default_pool_size")]
    pub pool_size: usize,

    /// Enable foreign key constraints.
    #[serde(default = "default_true")]
    pub foreign_keys: bool,

    /// Page size for SQLite (must be power of 2 between 512 and 65536).
    #[serde(default = "default_page_size")]
    pub page_size: u32,

    /// Cache size in pages (negative = KB).
    #[serde(default = "default_cache_size")]
    pub cache_size: i32,

    /// Synchronous mode (0=OFF, 1=NORMAL, 2=FULL, 3=EXTRA).
    #[serde(default = "default_synchronous")]
    pub synchronous: u8,

    /// Evidence storage configuration.
    #[serde(default)]
    pub evidence: EvidenceConfig,

    /// Backup configuration.
    #[serde(default)]
    pub backup: BackupConfig,
}

fn default_true() -> bool {
    true
}

fn default_busy_timeout() -> u32 {
    30000
}

fn default_pool_size() -> usize {
    1
}

fn default_page_size() -> u32 {
    4096
}

fn default_cache_size() -> i32 {
    -32768 // 32MB
}

fn default_synchronous() -> u8 {
    1 // NORMAL
}

/// Evidence storage configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct EvidenceConfig {
    /// Use content-addressed storage (hash-based paths).
    #[serde(default = "default_true")]
    pub content_addressed: bool,

    /// Maximum file size for inline storage (bytes).
    #[serde(default = "default_max_inline_size")]
    pub max_inline_size: u64,

    /// Default hash algorithm for evidence.
    #[serde(default = "default_hash_algorithm")]
    pub default_hash_algorithm: String,

    /// Verify integrity on read.
    #[serde(default = "default_true")]
    pub verify_on_read: bool,

    /// File permissions for stored evidence (Unix only).
    #[serde(default = "default_file_permissions")]
    pub file_permissions: u32,
}

fn default_max_inline_size() -> u64 {
    1024 * 1024 // 1MB
}

fn default_hash_algorithm() -> String {
    "sha256".to_string()
}

fn default_file_permissions() -> u32 {
    0o600
}

/// Backup configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct BackupConfig {
    /// Compression level (0-9).
    #[serde(default = "default_compression_level")]
    pub compression_level: u8,

    /// Include evidence files in backup.
    #[serde(default = "default_true")]
    pub include_evidence: bool,

    /// Verify backup integrity after creation.
    #[serde(default = "default_true")]
    pub verify_integrity: bool,

    /// Maximum backup size before splitting (bytes, 0 = unlimited).
    #[serde(default)]
    pub max_backup_size: u64,
}

fn default_compression_level() -> u8 {
    6
}

impl Default for StoreConfig {
    fn default() -> Self {
        let base_dir = dirs::data_dir()
            .or_else(|| dirs::home_dir())
            .unwrap_or_else(|| PathBuf::from("."))
            .join("maelstorm");

        Self {
            database_path: base_dir.join("mstore.db"),
            evidence_path: base_dir.join("evidence"),
            wal_mode: true,
            busy_timeout_ms: 30000,
            pool_size: 1,
            foreign_keys: true,
            page_size: 4096,
            cache_size: -32768,
            synchronous: 1,
            evidence: EvidenceConfig::default(),
            backup: BackupConfig::default(),
        }
    }
}

impl Default for EvidenceConfig {
    fn default() -> Self {
        Self {
            content_addressed: true,
            max_inline_size: 1024 * 1024,
            default_hash_algorithm: "sha256".to_string(),
            verify_on_read: true,
            file_permissions: 0o600,
        }
    }
}

impl Default for BackupConfig {
    fn default() -> Self {
        Self {
            compression_level: 6,
            include_evidence: true,
            verify_integrity: true,
            max_backup_size: 0,
        }
    }
}

impl StoreConfig {
    /// Create a new configuration with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the database path.
    pub fn database_path<P: AsRef<Path>>(mut self, path: P) -> Self {
        self.database_path = path.as_ref().to_path_buf();
        self
    }

    /// Set the evidence storage path.
    pub fn evidence_path<P: AsRef<Path>>(mut self, path: P) -> Self {
        self.evidence_path = path.as_ref().to_path_buf();
        self
    }

    /// Enable or disable WAL mode.
    pub fn wal_mode(mut self, enabled: bool) -> Self {
        self.wal_mode = enabled;
        self
    }

    /// Set the busy timeout.
    pub fn busy_timeout(mut self, timeout: Duration) -> Self {
        self.busy_timeout_ms = timeout.as_millis() as u32;
        self
    }

    /// Set the connection pool size.
    pub fn pool_size(mut self, size: usize) -> Self {
        self.pool_size = size.max(1);
        self
    }

    /// Set foreign key enforcement.
    pub fn foreign_keys(mut self, enabled: bool) -> Self {
        self.foreign_keys = enabled;
        self
    }

    /// Validate the configuration.
    pub fn validate(&self) -> Result<()> {
        // Ensure database directory exists
        if let Some(parent) = self.database_path.parent() {
            if !parent.exists() {
                return Err(Error::config(format!(
                    "database directory does not exist: {}",
                    parent.display()
                )));
            }
        }

        // Ensure evidence directory exists or can be created
        if !self.evidence_path.exists() {
            std::fs::create_dir_all(&self.evidence_path).map_err(|e| {
                Error::config(format!(
                    "cannot create evidence directory {}: {}",
                    self.evidence_path.display(),
                    e
                ))
            })?;
        }

        // Validate page size
        if !self.page_size.is_power_of_two() || self.page_size < 512 || self.page_size > 65536 {
            return Err(Error::config(format!(
                "invalid page size: {} (must be power of 2 between 512 and 65536)",
                self.page_size
            )));
        }

        // Validate synchronous mode
        if self.synchronous > 3 {
            return Err(Error::config(format!(
                "invalid synchronous mode: {} (must be 0-3)",
                self.synchronous
            )));
        }

        // Validate evidence config
        self.evidence.validate()?;

        Ok(())
    }

    /// Ensure all required directories exist.
    pub fn ensure_directories(&self) -> Result<()> {
        if let Some(parent) = self.database_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::create_dir_all(&self.evidence_path)?;
        Ok(())
    }
}

impl EvidenceConfig {
    /// Validate evidence configuration.
    pub fn validate(&self) -> Result<()> {
        if self.max_inline_size == 0 {
            return Err(Error::config("max_inline_size must be > 0"));
        }
        if self.default_hash_algorithm != "sha256" && self.default_hash_algorithm != "sha512" {
            return Err(Error::config(format!(
                "unsupported hash algorithm: {}",
                self.default_hash_algorithm
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_default_config() {
        let config = StoreConfig::default();
        assert!(config.wal_mode);
        assert_eq!(config.busy_timeout_ms, 30000);
        assert_eq!(config.pool_size, 1);
        assert!(config.foreign_keys);
    }

    #[test]
    fn test_config_builder() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path)
            .wal_mode(false)
            .busy_timeout(std::time::Duration::from_secs(10))
            .pool_size(5);

        assert_eq!(config.database_path, db_path);
        assert_eq!(config.evidence_path, evidence_path);
        assert!(!config.wal_mode);
        assert_eq!(config.busy_timeout_ms, 10000);
        assert_eq!(config.pool_size, 5);
    }

    #[test]
    fn test_config_validation() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        // Should pass because database directory (temp_dir) exists
        let result = config.validate();
        assert!(result.is_ok());

        // Test with non-existent parent directory
        let nonexistent_path = temp_dir.path().join("nonexistent").join("test.db");
        let config2 =
            StoreConfig::new().database_path(&nonexistent_path).evidence_path(&evidence_path);
        let result2 = config2.validate();
        assert!(result2.is_err());
    }

    #[test]
    fn test_invalid_page_size() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        // Page size not power of 2
        let mut config = config;
        config.page_size = 3000;
        config.ensure_directories().unwrap();
        let result = config.validate();
        assert!(result.is_err());
    }
}
