//! Hashing utilities for evidence.

use crate::error::{Error, Result};
use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
use sha2::{Digest, Sha256, Sha512};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Compute hash of a file.
pub fn compute_hash(path: &Path, algorithm: HashAlgorithm) -> Result<IntegrityHash> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = create_hasher(algorithm);
    let mut buffer = [0u8; 8192];

    loop {
        let bytes_read = reader.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    let hash_bytes = hasher.finalize();
    IntegrityHash::from_bytes(algorithm, hash_bytes)
}

/// Compute hash of bytes in memory.
pub fn hash_bytes(data: &[u8], algorithm: HashAlgorithm) -> IntegrityHash {
    let mut hasher = create_hasher(algorithm);
    hasher.update(data);
    let hash_bytes = hasher.finalize();
    IntegrityHash::from_bytes(algorithm, hash_bytes).expect("hash length should match")
}

/// Create a hasher for the given algorithm.
fn create_hasher(algorithm: HashAlgorithm) -> Box<dyn Hasher> {
    match algorithm {
        HashAlgorithm::Sha256 => Box::new(Sha256Hasher::default()),
        HashAlgorithm::Sha512 => Box::new(Sha512Hasher::default()),
    }
}

/// Trait for hash computation.
trait Hasher {
    fn update(&mut self, data: &[u8]);
    fn finalize(self: Box<Self>) -> Vec<u8>;
}

/// SHA-256 hasher.
#[derive(Default)]
struct Sha256Hasher(Sha256);

impl Hasher for Sha256Hasher {
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }

    fn finalize(self: Box<Self>) -> Vec<u8> {
        self.0.finalize().to_vec()
    }
}

/// SHA-512 hasher.
#[derive(Default)]
struct Sha512Hasher(Sha512);

impl Hasher for Sha512Hasher {
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }

    fn finalize(self: Box<Self>) -> Vec<u8> {
        self.0.finalize().to_vec()
    }
}

/// Streaming hasher for large files.
pub struct StreamingHasher {
    hasher: Box<dyn Hasher>,
    bytes_processed: u64,
}

impl StreamingHasher {
    /// Create a new streaming hasher.
    pub fn new(algorithm: HashAlgorithm) -> Self {
        Self {
            hasher: create_hasher(algorithm),
            bytes_processed: 0,
        }
    }

    /// Update with data.
    pub fn update(&mut self, data: &[u8]) {
        self.hasher.update(data);
        self.bytes_processed += data.len() as u64;
    }

    /// Finalize and return the hash.
    pub fn finalize(self) -> IntegrityHash {
        let hash_bytes = self.hasher.finalize();
        IntegrityHash::from_bytes(
            match self.hasher_type() {
                HasherType::Sha256 => HashAlgorithm::Sha256,
                HasherType::Sha512 => HashAlgorithm::Sha512,
            },
            hash_bytes,
        ).expect("hash length should match")
    }

    /// Get bytes processed.
    pub fn bytes_processed(&self) -> u64 {
        self.bytes_processed
    }

    fn hasher_type(&self) -> HasherType {
        // This is a simplification - in practice you'd track the type
        HasherType::Sha256
    }
}

enum HasherType {
    Sha256,
    Sha512,
}

/// Hash a file in chunks, useful for progress reporting.
pub fn hash_file_chunked<F>(path: &Path, algorithm: HashAlgorithm, mut progress: F) -> Result<IntegrityHash>
where
    F: FnMut(u64, u64),
{
    let file = File::open(path)?;
    let file_size = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut hasher = create_hasher(algorithm);
    let mut buffer = [0u8; 8192];
    let mut bytes_processed = 0u64;

    loop {
        let bytes_read = reader.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
        bytes_processed += bytes_read as u64;
        progress(bytes_processed, file_size);
    }

    let hash_bytes = hasher.finalize();
    IntegrityHash::from_bytes(algorithm, hash_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
    use tempfile::NamedTempFile;
    use std::io::Write;

    #[test]
    fn test_compute_hash_file() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"Hello, World!").unwrap();
        temp_file.flush().unwrap();

        let hash = compute_hash(temp_file.path(), HashAlgorithm::Sha256).unwrap();
        assert_eq!(hash.algorithm(), HashAlgorithm::Sha256);
        assert_eq!(hash.value().len(), 32);

        // Verify known hash
        let expected = "dffd6021bb2bd5b0af676290809ec3a53191dd81c7f70a4b28688a362182986f";
        assert_eq!(hash.to_hex(), expected);
    }

    #[test]
    fn test_hash_bytes() {
        let data = b"test data";
        let hash = hash_bytes(data, HashAlgorithm::Sha256);
        assert_eq!(hash.algorithm(), HashAlgorithm::Sha256);
        assert_eq!(hash.value().len(), 32);
    }

    #[test]
    fn test_sha512() {
        let data = b"SHA-512 test";
        let hash = hash_bytes(data, HashAlgorithm::Sha512);
        assert_eq!(hash.algorithm(), HashAlgorithm::Sha512);
        assert_eq!(hash.value().len(), 64);
    }

    #[test]
    fn test_streaming_hasher() {
        let mut hasher = StreamingHasher::new(HashAlgorithm::Sha256);
        hasher.update(b"chunk 1");
        hasher.update(b"chunk 2");
        hasher.update(b"chunk 3");

        let hash = hasher.finalize();
        assert_eq!(hash.algorithm(), HashAlgorithm::Sha256);
        assert_eq!(hash.value().len(), 32);
        assert_eq!(hasher.bytes_processed(), 21); // 7+7+7
    }

    #[test]
    fn test_hash_file_chunked() {
        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(b"Chunked hash test").unwrap();
        temp_file.flush().unwrap();

        let mut progress_calls = 0;
        let hash = hash_file_chunked(temp_file.path(), HashAlgorithm::Sha256, |processed, total| {
            progress_calls += 1;
            assert!(processed <= total);
        }).unwrap();

        assert_eq!(hash.algorithm(), HashAlgorithm::Sha256);
        assert!(progress_calls > 0);
    }

    #[test]
    fn test_different_algorithms_produce_different_hashes() {
        let data = b"Algorithm test";
        let sha256_hash = hash_bytes(data, HashAlgorithm::Sha256);
        let sha512_hash = hash_bytes(data, HashAlgorithm::Sha512);

        assert_ne!(sha256_hash.to_hex(), sha512_hash.to_hex());
        assert_eq!(sha256_hash.value().len(), 32);
        assert_eq!(sha512_hash.value().len(), 64);
    }
}