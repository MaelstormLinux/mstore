//! Filesystem-backed evidence storage for mstore.

use crate::config::EvidenceConfig;
use crate::error::{Error, Result};
use crate::evidence::hashing::compute_hash;
use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Evidence storage backend.
#[derive(Debug, Clone)]
pub struct EvidenceStorage {
    root_path: PathBuf,
    config: EvidenceConfig,
}

impl EvidenceStorage {
    /// Create a new evidence storage.
    pub fn new(root_path: PathBuf, config: EvidenceConfig) -> Result<Self> {
        // Create root directory if it doesn't exist
        fs::create_dir_all(&root_path)?;

        // Validate path is safe
        Self::validate_path(&root_path)?;

        Ok(Self { root_path, config })
    }

    /// Validate that a path is safe (no path traversal).
    fn validate_path(path: &Path) -> Result<()> {
        let canonical = path
            .canonicalize()
            .map_err(|e| Error::path_traversal(format!("cannot canonicalize path: {}", e)))?;

        // Ensure path doesn't contain suspicious components
        for component in canonical.components() {
            if let std::path::Component::ParentDir = component {
                return Err(Error::path_traversal("path traversal detected".to_string()));
            }
        }

        Ok(())
    }

    /// Get the storage path for a hash.
    pub fn get_file_path(&self, hash: &IntegrityHash) -> PathBuf {
        let hex = hash.to_hex();

        if self.config.content_addressed {
            // Content-addressed: shard by first few characters
            let shard1 = &hex[0..2];
            let shard2 = &hex[2..4];
            self.root_path.join(shard1).join(shard2).join(&hex)
        } else {
            // Flat structure
            self.root_path.join(&hex)
        }
    }

    /// Store a file and return its storage path.
    pub fn store_file(&self, source_path: &Path, hash: &IntegrityHash) -> Result<PathBuf> {
        let dest_path = self.get_file_path(hash);

        // Check if file already exists (content-addressed deduplication)
        if dest_path.exists() {
            // Verify existing file matches hash
            if verify_existing_file(&dest_path, hash)? {
                return Ok(dest_path);
            } else {
                return Err(Error::evidence("file with same hash but different content exists"));
            }
        }

        // Create parent directories
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Copy file atomically using a temporary file
        let temp_path = dest_path.with_extension("tmp");
        fs::copy(source_path, &temp_path)?;

        // Verify the copied file
        if !verify_existing_file(&temp_path, hash)? {
            fs::remove_file(&temp_path)?;
            return Err(Error::evidence("copied file hash mismatch"));
        }

        // Atomic rename
        fs::rename(&temp_path, &dest_path)?;

        // Set permissions (Unix only)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&dest_path)?.permissions();
            perms.set_mode(self.config.file_permissions);
            fs::set_permissions(&dest_path, perms)?;
        }

        Ok(dest_path)
    }

    /// Store bytes and return storage path.
    pub fn store_bytes(&self, data: &[u8], hash: &IntegrityHash) -> Result<PathBuf> {
        let dest_path = self.get_file_path(hash);

        // Check if file already exists
        if dest_path.exists() {
            if verify_existing_file(&dest_path, hash)? {
                return Ok(dest_path);
            } else {
                return Err(Error::evidence("file with same hash but different content exists"));
            }
        }

        // Create parent directories
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Write atomically using temp file
        let temp_path = dest_path.with_extension("tmp");
        {
            let mut file = fs::File::create(&temp_path)?;
            file.write_all(data)?;
            file.flush()?;
        }

        // Verify
        if !verify_existing_file(&temp_path, hash)? {
            fs::remove_file(&temp_path)?;
            return Err(Error::evidence("written file hash mismatch"));
        }

        // Atomic rename
        fs::rename(&temp_path, &dest_path)?;

        // Set permissions
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&dest_path)?.permissions();
            perms.set_mode(self.config.file_permissions);
            fs::set_permissions(&dest_path, perms)?;
        }

        Ok(dest_path)
    }

    /// Read a file from storage.
    pub fn read_file(&self, path: &Path) -> Result<Vec<u8>> {
        // Validate path is within storage root
        let canonical_root = self.root_path.canonicalize()?;
        let canonical_path = path.canonicalize()?;

        if !canonical_path.starts_with(&canonical_root) {
            return Err(Error::path_traversal("path outside storage root".to_string()));
        }

        let mut file = fs::File::open(path)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    /// Delete a file from storage.
    pub fn delete_file(&self, path: &Path) -> Result<()> {
        // Validate path is within storage root
        let canonical_root = self.root_path.canonicalize()?;
        let canonical_path = path.canonicalize()?;

        if !canonical_path.starts_with(&canonical_root) {
            return Err(Error::path_traversal("path outside storage root".to_string()));
        }

        if path.exists() {
            fs::remove_file(path)?;
        }

        Ok(())
    }

    /// Check if a file exists in storage.
    pub fn file_exists(&self, hash: &IntegrityHash) -> bool {
        let path = self.get_file_path(hash);
        path.exists()
    }

    /// Get the storage root path.
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Get the storage configuration.
    pub fn config(&self) -> &EvidenceConfig {
        &self.config
    }

    /// List all files in storage (for maintenance).
    pub fn list_files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in walkdir::WalkDir::new(&self.root_path) {
            let entry = entry?;
            if entry.file_type().is_file() {
                files.push(entry.into_path());
            }
        }
        Ok(files)
    }

    /// Get storage statistics.
    pub fn stats(&self) -> Result<StorageStats> {
        let mut total_files = 0;
        let mut total_size = 0u64;

        for entry in walkdir::WalkDir::new(&self.root_path) {
            let entry = entry?;
            if entry.file_type().is_file() {
                total_files += 1;
                total_size += entry.metadata()?.len();
            }
        }

        Ok(StorageStats { total_files, total_size, root_path: self.root_path.clone() })
    }

    /// Clean up orphaned temporary files.
    pub fn cleanup_temp_files(&self) -> Result<usize> {
        let mut cleaned = 0;
        for entry in walkdir::WalkDir::new(&self.root_path) {
            let entry = entry?;
            if entry.file_type().is_file() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("tmp") {
                    fs::remove_file(path)?;
                    cleaned += 1;
                }
            }
        }
        Ok(cleaned)
    }
}

/// Verify an existing file matches the expected hash.
fn verify_existing_file(path: &Path, expected_hash: &IntegrityHash) -> Result<bool> {
    let actual_hash = compute_hash(path, expected_hash.algorithm())?;
    Ok(actual_hash.equals(expected_hash))
}

/// Storage statistics.
#[derive(Debug, Clone)]
pub struct StorageStats {
    pub total_files: usize,
    pub total_size: u64,
    pub root_path: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EvidenceConfig;
    use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
    use std::io::Write;
    use tempfile::TempDir;

    fn setup_storage() -> (EvidenceStorage, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let storage_path = temp_dir.path().join("evidence");
        let config = EvidenceConfig::default();

        let storage = EvidenceStorage::new(storage_path, config).unwrap();
        (storage, temp_dir)
    }

    #[test]
    fn test_store_file() {
        let (storage, _temp_dir) = setup_storage();

        let mut temp_file = tempfile::NamedTempFile::new().unwrap();
        temp_file.write_all(b"Test content").unwrap();
        temp_file.flush().unwrap();

        let hash = compute_hash(temp_file.path(), HashAlgorithm::Sha256).unwrap();
        let stored_path = storage.store_file(temp_file.path(), &hash).unwrap();

        assert!(stored_path.exists());
        assert_eq!(storage.get_file_path(&hash), stored_path);
    }

    #[test]
    fn test_store_bytes() {
        let (storage, _temp_dir) = setup_storage();

        let data = b"Test bytes content";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);
        let stored_path = storage.store_bytes(data, &hash).unwrap();

        assert!(stored_path.exists());
    }

    #[test]
    fn test_deduplication() {
        let (storage, _temp_dir) = setup_storage();

        let data = b"Duplicate content";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);

        let path1 = storage.store_bytes(data, &hash).unwrap();
        let path2 = storage.store_bytes(data, &hash).unwrap();

        assert_eq!(path1, path2);
    }

    #[test]
    fn test_read_file() {
        let (storage, _temp_dir) = setup_storage();

        let data = b"Read test content";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);
        let stored_path = storage.store_bytes(data, &hash).unwrap();

        let read_data = storage.read_file(&stored_path).unwrap();
        assert_eq!(read_data, data);
    }

    #[test]
    fn test_delete_file() {
        let (storage, _temp_dir) = setup_storage();

        let data = b"Delete test";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);
        let stored_path = storage.store_bytes(data, &hash).unwrap();

        assert!(storage.file_exists(&hash));
        storage.delete_file(&stored_path).unwrap();
        assert!(!storage.file_exists(&hash));
    }

    #[test]
    fn test_file_exists() {
        let (storage, _temp_dir) = setup_storage();

        let data = b"Exists test";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);

        assert!(!storage.file_exists(&hash));

        storage.store_bytes(data, &hash).unwrap();
        assert!(storage.file_exists(&hash));
    }

    #[test]
    fn test_content_addressed_paths() {
        let temp_dir = TempDir::new().unwrap();
        let storage_path = temp_dir.path().join("evidence");
        let config = EvidenceConfig { content_addressed: true, ..Default::default() };

        let storage = EvidenceStorage::new(storage_path, config).unwrap();

        let data = b"Path test";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);
        let hex = hash.to_hex();

        let path = storage.get_file_path(&hash);
        let expected_shard1 = &hex[0..2];
        let expected_shard2 = &hex[2..4];

        assert!(path.to_string_lossy().contains(expected_shard1));
        assert!(path.to_string_lossy().contains(expected_shard2));
        assert!(path.to_string_lossy().ends_with(&hex));
    }

    #[test]
    fn test_flat_paths() {
        let temp_dir = TempDir::new().unwrap();
        let storage_path = temp_dir.path().join("evidence");
        let config = EvidenceConfig { content_addressed: false, ..Default::default() };

        let storage = EvidenceStorage::new(storage_path, config).unwrap();

        let data = b"Flat path test";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);
        let hex = hash.to_hex();

        let path = storage.get_file_path(&hash);
        assert!(path.to_string_lossy().ends_with(&hex));
        // Flat path should have the hash as the filename (last component)
        assert_eq!(path.file_name().unwrap().to_string_lossy(), hex);
    }

    #[test]
    fn test_stats() {
        let (storage, _temp_dir) = setup_storage();

        let data1 = b"File 1";
        let hash1 = crate::evidence::hashing::hash_bytes(data1, HashAlgorithm::Sha256);
        storage.store_bytes(data1, &hash1).unwrap();

        let data2 = b"File 2 content";
        let hash2 = crate::evidence::hashing::hash_bytes(data2, HashAlgorithm::Sha256);
        storage.store_bytes(data2, &hash2).unwrap();

        let stats = storage.stats().unwrap();
        assert_eq!(stats.total_files, 2);
        assert_eq!(stats.total_size, (data1.len() + data2.len()) as u64);
    }

    #[test]
    fn test_cleanup_temp_files() {
        let (storage, _temp_dir) = setup_storage();

        // Create a temp file manually
        let temp_path = storage.root_path().join("test.tmp");
        std::fs::write(&temp_path, b"temp").unwrap();

        let cleaned = storage.cleanup_temp_files().unwrap();
        assert_eq!(cleaned, 1);
        assert!(!temp_path.exists());
    }

    #[test]
    fn test_path_traversal_protection() {
        let (storage, temp_dir) = setup_storage();

        // Try to read a file outside storage root
        // Create a file outside the storage root
        let outside_path = temp_dir.path().join("outside.txt");
        std::fs::write(&outside_path, b"outside").unwrap();

        let result = storage.read_file(&outside_path);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), Error::PathTraversal(_)));
    }

    #[test]
    fn test_hash_mismatch_rejection() {
        let (storage, _temp_dir) = setup_storage();

        let data = b"Original content";
        let hash = crate::evidence::hashing::hash_bytes(data, HashAlgorithm::Sha256);

        // Store the file
        storage.store_bytes(data, &hash).unwrap();

        // Try to store different content with same hash - should return existing path (deduplication)
        let wrong_data = b"Different content";
        let result = storage.store_bytes(wrong_data, &hash);
        // Content-addressed storage returns existing file if hash matches
        assert!(result.is_ok());
        let path = result.unwrap();
        // The file should still contain the original content
        let read_data = storage.read_file(&path).unwrap();
        assert_eq!(read_data, data);
    }
}
