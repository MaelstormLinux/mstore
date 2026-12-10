//! Evidence storage module for mstore.

pub mod hashing;
pub mod integrity;
pub mod metadata;
pub mod storage;

use crate::config::EvidenceConfig;
use crate::error::{Error, Result};
use crate::evidence::hashing::compute_hash;
use crate::evidence::integrity::verify_integrity;
use crate::evidence::metadata::EvidenceMetadata;
use crate::evidence::storage::EvidenceStorage;
use mcore::evidence::integrity::HashAlgorithm;
use mcore::evidence::reference::{EvidenceBuilder, EvidenceReference, EvidenceType};
use mcore::types::identifiers::{EvidenceId, SourceId};
use mcore::types::timestamps::Timestamp;
use std::path::PathBuf;

/// High-level evidence manager combining storage and database operations.
#[derive(Clone)]
pub struct EvidenceManager {
    storage: EvidenceStorage,
    config: EvidenceConfig,
}

impl EvidenceManager {
    /// Create a new evidence manager.
    pub fn new(evidence_path: PathBuf, config: EvidenceConfig) -> Result<Self> {
        let storage = EvidenceStorage::new(evidence_path, config.clone())?;
        Ok(Self { storage, config })
    }

    /// Import a file as evidence.
    pub fn import_file(
        &self,
        source_path: &std::path::Path,
        investigation_id: &mcore::types::identifiers::InvestigationId,
        evidence_type: EvidenceType,
        source_id: SourceId,
        original_filename: Option<String>,
        media_type: Option<String>,
        description: Option<String>,
    ) -> Result<EvidenceReference> {
        // Compute hash
        let hash = compute_hash(source_path, HashAlgorithm::Sha256)?;

        // Get file size
        let metadata = std::fs::metadata(source_path)?;
        let size_bytes = metadata.len();

        // Determine original filename
        let filename = original_filename.unwrap_or_else(|| {
            source_path.file_name().and_then(|n| n.to_str()).unwrap_or("unknown").to_string()
        });

        // Store the file
        let stored_path = self.storage.store_file(source_path, &hash)?;

        // Create evidence reference
        let evidence = EvidenceBuilder::default()
            .evidence_type(evidence_type)
            .original_filename(filename)
            .size_bytes(size_bytes)
            .integrity_hash(hash)
            .source_id(source_id)
            .media_type(media_type.unwrap_or_else(|| "application/octet-stream".to_string()))
            .description(description.unwrap_or_default())
            .storage_path(stored_path)
            .build()?;

        Ok(evidence)
    }

    /// Import evidence from bytes.
    pub fn import_bytes(
        &self,
        data: &[u8],
        investigation_id: &mcore::types::identifiers::InvestigationId,
        evidence_type: EvidenceType,
        source_id: SourceId,
        original_filename: String,
        media_type: Option<String>,
        description: Option<String>,
    ) -> Result<EvidenceReference> {
        // Compute hash
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);

        // Store the bytes
        let stored_path = self.storage.store_bytes(data, &hash)?;

        // Create evidence reference
        let evidence = EvidenceBuilder::default()
            .evidence_type(evidence_type)
            .original_filename(original_filename)
            .size_bytes(data.len() as u64)
            .integrity_hash(hash)
            .source_id(source_id)
            .media_type(media_type.unwrap_or_else(|| "application/octet-stream".to_string()))
            .description(description.unwrap_or_default())
            .storage_path(stored_path)
            .build()?;

        Ok(evidence)
    }

    /// Get the storage path for an evidence reference.
    pub fn get_storage_path(&self, evidence: &EvidenceReference) -> Result<PathBuf> {
        Ok(self.storage.get_file_path(&evidence.integrity_hash))
    }

    /// Read evidence file content.
    pub fn read_evidence(&self, evidence: &EvidenceReference) -> Result<Vec<u8>> {
        let path = self.get_storage_path(evidence)?;
        self.storage.read_file(&path)
    }

    /// Verify evidence integrity.
    pub fn verify(&self, evidence: &EvidenceReference) -> Result<bool> {
        let path = self.get_storage_path(evidence)?;
        verify_integrity(&path, &evidence.integrity_hash)
    }

    /// Get evidence metadata.
    pub fn metadata(&self, evidence: &EvidenceReference) -> Result<EvidenceMetadata> {
        let path = self.get_storage_path(evidence)?;
        EvidenceMetadata::from_file(&path, evidence)
    }

    /// Delete evidence file (but keep database record).
    pub fn delete_file(&self, evidence: &EvidenceReference) -> Result<()> {
        let path = self.get_storage_path(evidence)?;
        self.storage.delete_file(&path)
    }

    /// Check if evidence file exists.
    pub fn file_exists(&self, evidence: &EvidenceReference) -> bool {
        self.storage.file_exists(&evidence.integrity_hash)
    }

    /// Get the storage configuration.
    pub fn config(&self) -> &EvidenceConfig {
        &self.config
    }

    /// Get the underlying storage.
    pub fn storage(&self) -> &EvidenceStorage {
        &self.storage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{EvidenceConfig, StoreConfig};
    use crate::database::Database;
    use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
    use mcore::evidence::reference::EvidenceType;
    use mcore::types::identifiers::{EvidenceId, InvestigationId, SourceId};
    use std::io::Write;
    use tempfile::TempDir;

    fn setup_manager() -> (EvidenceManager, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let evidence_path = temp_dir.path().join("evidence");
        let config = EvidenceConfig::default();

        let manager = EvidenceManager::new(evidence_path, config).unwrap();
        (manager, temp_dir)
    }

    #[test]
    fn test_import_file() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        // Create a test file
        let mut temp_file = tempfile::NamedTempFile::new().unwrap();
        temp_file.write_all(b"Test evidence content").unwrap();
        temp_file.flush().unwrap();

        let evidence = manager
            .import_file(
                temp_file.path(),
                &inv_id,
                EvidenceType::File,
                source_id,
                Some("test.txt".to_string()),
                Some("text/plain".to_string()),
                Some("Test description".to_string()),
            )
            .unwrap();

        assert_eq!(evidence.original_filename(), "test.txt");
        assert_eq!(evidence.size_bytes(), 21);
        assert_eq!(evidence.evidence_type(), EvidenceType::File);
        assert!(manager.file_exists(&evidence));
    }

    #[test]
    fn test_import_bytes() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let data = b"Binary evidence data";
        let evidence = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "binary.dat".to_string(),
                Some("application/octet-stream".to_string()),
                None,
            )
            .unwrap();

        assert_eq!(evidence.original_filename(), "binary.dat");
        assert_eq!(evidence.size_bytes(), data.len() as u64);
        assert!(manager.file_exists(&evidence));
    }

    #[test]
    fn test_verify_integrity() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let data = b"Verify this content";
        let evidence = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "verify.txt".to_string(),
                None,
                None,
            )
            .unwrap();

        let verified = manager.verify(&evidence).unwrap();
        assert!(verified);
    }

    #[test]
    fn test_read_evidence() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let data = b"Read this content";
        let evidence = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "read.txt".to_string(),
                None,
                None,
            )
            .unwrap();

        let read_data = manager.read_evidence(&evidence).unwrap();
        assert_eq!(read_data, data);
    }

    #[test]
    fn test_metadata() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let data = b"Metadata test";
        let evidence = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "meta.txt".to_string(),
                Some("text/plain".to_string()),
                None,
            )
            .unwrap();

        let metadata = manager.metadata(&evidence).unwrap();
        assert_eq!(metadata.size_bytes, data.len() as u64);
        assert_eq!(metadata.mime_type, Some("text/plain".to_string()));
    }

    #[test]
    fn test_delete_file() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let data = b"Delete me";
        let evidence = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "delete.txt".to_string(),
                None,
                None,
            )
            .unwrap();

        assert!(manager.file_exists(&evidence));
        manager.delete_file(&evidence).unwrap();
        assert!(!manager.file_exists(&evidence));
    }

    #[test]
    fn test_duplicate_import_returns_same_path() {
        let (manager, _temp_dir) = setup_manager();
        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let data = b"Duplicate content";

        let evidence1 = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "dup1.txt".to_string(),
                None,
                None,
            )
            .unwrap();

        let evidence2 = manager
            .import_bytes(
                data,
                &inv_id,
                EvidenceType::File,
                source_id,
                "dup2.txt".to_string(),
                None,
                None,
            )
            .unwrap();

        // Same content should have same hash
        assert_eq!(evidence1.integrity_hash(), evidence2.integrity_hash());
        // But different filenames
        assert_ne!(evidence1.original_filename(), evidence2.original_filename());
    }
}
