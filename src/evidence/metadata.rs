//! Evidence metadata extraction and management.

use crate::error::{Error, Result};
use mcore::evidence::integrity::IntegrityHash;
use mcore::evidence::reference::EvidenceReference;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

/// Evidence file metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct EvidenceMetadata {
    /// File size in bytes.
    pub size_bytes: u64,
    /// File creation time.
    pub created: Option<SystemTime>,
    /// File last modified time.
    pub modified: Option<SystemTime>,
    /// File last accessed time.
    pub accessed: Option<SystemTime>,
    /// File permissions (Unix mode).
    #[cfg(unix)]
    pub permissions: Option<u32>,
    /// Whether file is read-only.
    pub readonly: bool,
    /// MIME type if detectable.
    pub mime_type: Option<String>,
    /// File extension.
    pub extension: Option<String>,
}

impl EvidenceMetadata {
    /// Extract metadata from a file.
    pub fn from_file(path: &Path, evidence: &EvidenceReference) -> Result<Self> {
        let metadata = fs::metadata(path)?;

        let created = metadata.created().ok();
        let modified = metadata.modified().ok();
        let accessed = metadata.accessed().ok();

        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::MetadataExt;
            Some(metadata.mode() & 0o777)
        };

        let readonly = metadata.permissions().readonly();
        let extension = path.extension().and_then(|s| s.to_str()).map(|s| s.to_string());

        // MIME type detection (basic)
        let mime_type = evidence.media_type.clone().or_else(|| {
            extension
                .as_ref()
                .and_then(|ext| match ext.to_lowercase().as_str() {
                    "txt" => Some("text/plain"),
                    "pdf" => Some("application/pdf"),
                    "png" => Some("image/png"),
                    "jpg" | "jpeg" => Some("image/jpeg"),
                    "gif" => Some("image/gif"),
                    "html" | "htm" => Some("text/html"),
                    "json" => Some("application/json"),
                    "xml" => Some("application/xml"),
                    "csv" => Some("text/csv"),
                    "zip" => Some("application/zip"),
                    "tar" => Some("application/x-tar"),
                    "gz" => Some("application/gzip"),
                    "pcap" | "pcapng" => Some("application/vnd.tcpdump.pcap"),
                    "log" => Some("text/plain"),
                    _ => None,
                })
                .map(|s| s.to_string())
        });

        Ok(Self {
            size_bytes: metadata.len(),
            created,
            modified,
            accessed,
            #[cfg(unix)]
            permissions,
            readonly,
            mime_type,
            extension,
        })
    }

    /// Check if metadata matches evidence reference.
    pub fn matches(&self, evidence: &EvidenceReference) -> bool {
        self.size_bytes == evidence.size_bytes()
    }

    /// Get a human-readable size string.
    pub fn human_size(&self) -> String {
        const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
        let mut size = self.size_bytes as f64;
        let mut unit_idx = 0;

        while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
            size /= 1024.0;
            unit_idx += 1;
        }

        if unit_idx == 0 {
            format!("{} {}", self.size_bytes, UNITS[unit_idx])
        } else {
            format!("{:.2} {}", size, UNITS[unit_idx])
        }
    }
}

/// Evidence collection metadata for grouping.
#[derive(Debug, Clone)]
pub struct EvidenceCollectionMetadata {
    /// Total number of evidence files.
    pub total_files: usize,
    /// Total size in bytes.
    pub total_size: u64,
    /// Evidence types present.
    pub types: Vec<String>,
    /// Date range of collection.
    pub date_range: Option<(SystemTime, SystemTime)>,
    /// Hash algorithms used.
    pub hash_algorithms: Vec<String>,
}

impl EvidenceCollectionMetadata {
    /// Create from a list of evidence references.
    pub fn from_evidence(evidences: &[EvidenceReference]) -> Self {
        let mut total_size = 0u64;
        let mut types = std::collections::HashSet::new();
        let mut hash_algorithms = std::collections::HashSet::new();
        let mut dates = Vec::new();

        for evidence in evidences {
            total_size += evidence.size_bytes();
            types.insert(evidence.evidence_type().to_string());
            hash_algorithms.insert(evidence.integrity_hash().algorithm().to_string());
            dates.push(evidence.collected_at());
        }

        let date_range = if !dates.is_empty() {
            let min = dates.iter().min().cloned();
            let max = dates.iter().max().cloned();
            min.zip(max).map(|(min, max)| {
                // Convert Timestamp to SystemTime (approximate)
                let min_sys =
                    SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(min.as_unix() as u64);
                let max_sys =
                    SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(max.as_unix() as u64);
                (min_sys, max_sys)
            })
        } else {
            None
        };

        Self {
            total_files: evidences.len(),
            total_size,
            types: types.into_iter().collect(),
            date_range,
            hash_algorithms: hash_algorithms.into_iter().collect(),
        }
    }

    /// Get human-readable total size.
    pub fn human_total_size(&self) -> String {
        const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
        let mut size = self.total_size as f64;
        let mut unit_idx = 0;

        while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
            size /= 1024.0;
            unit_idx += 1;
        }

        if unit_idx == 0 {
            format!("{} {}", self.total_size, UNITS[unit_idx])
        } else {
            format!("{:.2} {}", size, UNITS[unit_idx])
        }
    }
}

/// Evidence verification report.
#[derive(Debug, Clone)]
pub struct EvidenceVerificationReport {
    /// Total files checked.
    pub total_checked: usize,
    /// Files that passed verification.
    pub passed: usize,
    /// Files that failed verification.
    pub failed: usize,
    /// Files that were missing.
    pub missing: usize,
    /// Files with errors.
    pub errors: usize,
    /// Detailed results.
    pub details: Vec<VerificationDetail>,
}

/// Individual verification detail.
#[derive(Debug, Clone)]
pub struct VerificationDetail {
    pub evidence_id: String,
    pub filename: String,
    pub status: VerificationStatus,
    pub expected_hash: String,
    pub actual_hash: Option<String>,
    pub error: Option<String>,
}

/// Verification status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationStatus {
    Passed,
    Failed,
    Missing,
    Error,
}

impl EvidenceVerificationReport {
    /// Create a new empty report.
    pub fn new() -> Self {
        Self { total_checked: 0, passed: 0, failed: 0, missing: 0, errors: 0, details: Vec::new() }
    }

    /// Add a verification result.
    pub fn add_result(&mut self, detail: VerificationDetail) {
        self.total_checked += 1;
        match detail.status {
            VerificationStatus::Passed => self.passed += 1,
            VerificationStatus::Failed => self.failed += 1,
            VerificationStatus::Missing => self.missing += 1,
            VerificationStatus::Error => self.errors += 1,
        }
        self.details.push(detail);
    }

    /// Check if all verifications passed.
    pub fn all_passed(&self) -> bool {
        self.failed == 0 && self.missing == 0 && self.errors == 0
    }

    /// Get success rate as percentage.
    pub fn success_rate(&self) -> f64 {
        if self.total_checked == 0 {
            100.0
        } else {
            (self.passed as f64 / self.total_checked as f64) * 100.0
        }
    }
}

impl Default for EvidenceVerificationReport {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
    use mcore::evidence::reference::{EvidenceBuilder, EvidenceType};
    use mcore::types::identifiers::{EvidenceId, SourceId};
    use mcore::types::timestamps::Timestamp;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_evidence_metadata() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        std::fs::write(&file_path, b"test content").unwrap();

        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();
        let evidence = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("test.txt")
            .size_bytes(12)
            .integrity_hash(hash)
            .source_id(source_id)
            .media_type("text/plain")
            .build()
            .unwrap();

        let metadata = EvidenceMetadata::from_file(&file_path, &evidence).unwrap();
        assert_eq!(metadata.size_bytes, 12);
        assert_eq!(metadata.extension, Some("txt".to_string()));
        assert_eq!(metadata.mime_type, Some("text/plain".to_string()));
    }

    #[test]
    fn test_human_size() {
        let metadata = EvidenceMetadata {
            size_bytes: 1024,
            created: None,
            modified: None,
            accessed: None,
            #[cfg(unix)]
            permissions: None,
            readonly: false,
            mime_type: None,
            extension: None,
        };
        assert_eq!(metadata.human_size(), "1.00 KB");

        let metadata = EvidenceMetadata {
            size_bytes: 1_500_000,
            created: None,
            modified: None,
            accessed: None,
            #[cfg(unix)]
            permissions: None,
            readonly: false,
            mime_type: None,
            extension: None,
        };
        assert_eq!(metadata.human_size(), "1.43 MB");
    }

    #[test]
    fn test_collection_metadata() {
        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();

        let evidence1 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("file1.txt")
            .size_bytes(1000)
            .integrity_hash(hash.clone())
            .source_id(source_id)
            .build()
            .unwrap();

        let evidence2 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::Image)
            .original_filename("image.png")
            .size_bytes(2000)
            .integrity_hash(hash.clone())
            .source_id(source_id)
            .build()
            .unwrap();

        let collection = EvidenceCollectionMetadata::from_evidence(&[evidence1, evidence2]);
        assert_eq!(collection.total_files, 2);
        assert_eq!(collection.total_size, 3000);
        assert!(collection.types.contains(&"file".to_string()));
        assert!(collection.types.contains(&"image".to_string()));
    }

    #[test]
    fn test_verification_report() {
        let mut report = EvidenceVerificationReport::new();

        report.add_result(VerificationDetail {
            evidence_id: "evd_1".to_string(),
            filename: "file1.txt".to_string(),
            status: VerificationStatus::Passed,
            expected_hash: "hash1".to_string(),
            actual_hash: Some("hash1".to_string()),
            error: None,
        });

        report.add_result(VerificationDetail {
            evidence_id: "evd_2".to_string(),
            filename: "file2.txt".to_string(),
            status: VerificationStatus::Failed,
            expected_hash: "hash2".to_string(),
            actual_hash: Some("hash3".to_string()),
            error: Some("mismatch".to_string()),
        });

        assert_eq!(report.total_checked, 2);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 1);
        assert!(!report.all_passed());
        assert_eq!(report.success_rate(), 50.0);
    }

    #[test]
    fn test_verification_report_all_passed() {
        let mut report = EvidenceVerificationReport::new();

        report.add_result(VerificationDetail {
            evidence_id: "evd_1".to_string(),
            filename: "file1.txt".to_string(),
            status: VerificationStatus::Passed,
            expected_hash: "hash1".to_string(),
            actual_hash: Some("hash1".to_string()),
            error: None,
        });

        assert!(report.all_passed());
        assert_eq!(report.success_rate(), 100.0);
    }
}
