//! Evidence integrity verification for mstore.

use crate::error::{Error, Result};
use crate::evidence::hashing::{compute_hash, hash_bytes};
use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
use std::path::Path;

/// Verify a file's integrity against an expected hash.
pub fn verify_integrity(path: &Path, expected: &IntegrityHash) -> Result<bool> {
    let actual = compute_hash(path, expected.algorithm())?;
    Ok(actual.equals(expected))
}

/// Verify bytes integrity.
pub fn verify_bytes(data: &[u8], expected: &IntegrityHash) -> bool {
    let actual = hash_bytes(data, expected.algorithm());
    actual.equals(expected)
}

/// Integrity verification result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityResult {
    /// Whether the verification passed.
    pub verified: bool,
    /// The expected hash.
    pub expected_hash: IntegrityHash,
    /// The actual hash computed.
    pub actual_hash: IntegrityHash,
    /// Error message if verification failed.
    pub error: Option<String>,
}

impl IntegrityResult {
    /// Create a successful result.
    pub fn success(expected: IntegrityHash, actual: IntegrityHash) -> Self {
        Self {
            verified: true,
            expected_hash: expected,
            actual_hash: actual,
            error: None,
        }
    }

    /// Create a failure result.
    pub fn failure(expected: IntegrityHash, actual: IntegrityHash, error: String) -> Self {
        Self {
            verified: false,
            expected_hash: expected,
            actual_hash: actual,
            error: Some(error),
        }
    }

    /// Create an error result.
    pub fn error(expected: IntegrityHash, error: String) -> Self {
        Self {
            verified: false,
            actual_hash: expected.clone(),
            expected_hash: expected,
            error: Some(error),
        }
    }
}

/// Verify file integrity with detailed result.
pub fn verify_integrity_detailed(path: &Path, expected: &IntegrityHash) -> Result<IntegrityResult> {
    match compute_hash(path, expected.algorithm()) {
        Ok(actual) => {
            if actual.equals(expected) {
                Ok(IntegrityResult::success((*expected).clone(), actual))
            } else {
                Ok(IntegrityResult::failure((*expected).clone(), actual, "hash mismatch".to_string()))
            }
        }
        Err(e) => Ok(IntegrityResult::error((*expected).clone(), e.to_string())),
    }
}

/// Verify multiple files integrity.
pub fn verify_batch(paths: &[(&Path, &IntegrityHash)]) -> Vec<IntegrityResult> {
    paths.iter().map(|(path, expected)| {
        verify_integrity_detailed(path, expected).unwrap_or_else(|e| IntegrityResult::error((*expected).clone(), e.to_string()))
    }).collect()
}

/// Check if a file has been modified since a reference hash.
pub fn check_modified(path: &Path, reference_hash: &IntegrityHash) -> Result<bool> {
    let current_hash = compute_hash(path, reference_hash.algorithm())?;
    Ok(!current_hash.equals(reference_hash))
}

/// Generate a hash for a file (alias for compute_hash).
pub fn generate_hash(path: &Path, algorithm: HashAlgorithm) -> Result<IntegrityHash> {
    compute_hash(path, algorithm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
    use tempfile::NamedTempFile;
    use std::io::Write;

    #[test]
    fn test_verify_integrity() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"test data").unwrap();
        temp_file.flush().unwrap();

        let hash = compute_hash(temp_file.path(), HashAlgorithm::Sha256).unwrap();
        let result = verify_integrity(temp_file.path(), &hash).unwrap();
        assert!(result);
    }

    #[test]
    fn test_verify_integrity_fails() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"test data").unwrap();
        temp_file.flush().unwrap();

        let wrong_hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();
        let result = verify_integrity(temp_file.path(), &wrong_hash).unwrap();
        assert!(!result);
    }

    #[test]
    fn test_verify_bytes() {
        let data = b"verify bytes";
        let hash = hash_bytes(data, HashAlgorithm::Sha256);
        let result = verify_bytes(data, &hash);
        assert!(result);
    }

    #[test]
    fn test_verify_bytes_fails() {
        let data = b"verify bytes";
        let wrong_hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();
        let result = verify_bytes(data, &wrong_hash);
        assert!(!result);
    }

    #[test]
    fn test_verify_integrity_detailed_success() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"detailed test").unwrap();
        temp_file.flush().unwrap();

        let hash = compute_hash(temp_file.path(), HashAlgorithm::Sha256).unwrap();
        let result = verify_integrity_detailed(temp_file.path(), &hash).unwrap();

        assert!(result.verified);
        assert!(result.error.is_none());
        assert_eq!(result.expected_hash, result.actual_hash);
    }

    #[test]
    fn test_verify_integrity_detailed_failure() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"detailed test").unwrap();
        temp_file.flush().unwrap();

        let wrong_hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();
        let result = verify_integrity_detailed(temp_file.path(), &wrong_hash).unwrap();

        assert!(!result.verified);
        assert!(result.error.is_some());
        assert_ne!(result.expected_hash, result.actual_hash);
    }

    #[test]
    fn test_verify_batch() {
        let mut temp_file1 = NamedTempFile::new().unwrap();
        temp_file1.write_all(b"file 1").unwrap();
        temp_file1.flush().unwrap();

        let mut temp_file2 = NamedTempFile::new().unwrap();
        temp_file2.write_all(b"file 2").unwrap();
        temp_file2.flush().unwrap();

        let hash1 = compute_hash(temp_file1.path(), HashAlgorithm::Sha256).unwrap();
        let hash2 = compute_hash(temp_file2.path(), HashAlgorithm::Sha256).unwrap();

        let paths = vec![
            (temp_file1.path(), &hash1),
            (temp_file2.path(), &hash2),
        ];

        let results = verify_batch(&paths);
        assert_eq!(results.len(), 2);
        assert!(results[0].verified);
        assert!(results[1].verified);
    }

    #[test]
    fn test_check_modified() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"original").unwrap();
        temp_file.flush().unwrap();

        let hash = compute_hash(temp_file.path(), HashAlgorithm::Sha256).unwrap();

        // Not modified yet
        let modified = check_modified(temp_file.path(), &hash).unwrap();
        assert!(!modified);

        // Modify the file
        std::fs::write(temp_file.path(), b"modified").unwrap();

        // Now it's modified
        let modified = check_modified(temp_file.path(), &hash).unwrap();
        assert!(modified);
    }

    #[test]
    fn test_generate_hash() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"generate hash").unwrap();
        temp_file.flush().unwrap();

        let hash = generate_hash(temp_file.path(), HashAlgorithm::Sha256).unwrap();
        assert_eq!(hash.algorithm(), HashAlgorithm::Sha256);
        assert_eq!(hash.value().len(), 32);
    }
}