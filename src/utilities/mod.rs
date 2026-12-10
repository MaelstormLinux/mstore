//! Utility modules for mstore.

pub mod validation;

use crate::error::{Error, Result};
use mcore::types::identifiers::{
    EntityId, EvidenceId, InvestigationId, ObservationId, RelationshipId, SourceId,
};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Validate an investigation ID string.
pub fn validate_investigation_id(id: &str) -> Result<InvestigationId> {
    InvestigationId::from_str(id).map_err(|e| Error::validation(e.to_string()))
}

/// Validate an entity ID string.
pub fn validate_entity_id(id: &str) -> Result<EntityId> {
    EntityId::from_str(id).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a relationship ID string.
pub fn validate_relationship_id(id: &str) -> Result<RelationshipId> {
    RelationshipId::from_str(id).map_err(|e| Error::validation(e.to_string()))
}

/// Validate an observation ID string.
pub fn validate_observation_id(id: &str) -> Result<ObservationId> {
    ObservationId::from_str(id).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a source ID string.
pub fn validate_source_id(id: &str) -> Result<SourceId> {
    SourceId::from_str(id).map_err(|e| Error::validation(e.to_string()))
}

/// Validate an evidence ID string.
pub fn validate_evidence_id(id: &str) -> Result<EvidenceId> {
    EvidenceId::from_str(id).map_err(|e| Error::validation(e.to_string()))
}

/// Sanitize a file path to prevent path traversal.
pub fn sanitize_path(path: &Path, base: &Path) -> Result<PathBuf> {
    let canonical_base = base
        .canonicalize()
        .map_err(|e| Error::path_traversal(format!("cannot canonicalize base path: {}", e)))?;

    let canonical_path = path
        .canonicalize()
        .map_err(|e| Error::path_traversal(format!("cannot canonicalize path: {}", e)))?;

    if !canonical_path.starts_with(&canonical_base) {
        return Err(Error::path_traversal("path traversal attempt detected".to_string()));
    }

    Ok(canonical_path)
}

/// Ensure a directory exists.
pub fn ensure_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}

/// Get file size safely.
pub fn get_file_size(path: &Path) -> Result<u64> {
    let metadata = std::fs::metadata(path)?;
    Ok(metadata.len())
}

/// Check if path is within base directory.
pub fn is_within_base(path: &Path, base: &Path) -> Result<bool> {
    let canonical_base = base.canonicalize()?;
    let canonical_path = path.canonicalize()?;
    Ok(canonical_path.starts_with(&canonical_base))
}

/// Format bytes as human-readable string.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB", "PB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;

    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }

    if unit_idx == 0 {
        format!("{} {}", bytes, UNITS[unit_idx])
    } else {
        format!("{:.2} {}", size, UNITS[unit_idx])
    }
}

/// Parse human-readable bytes string.
pub fn parse_bytes(s: &str) -> Result<u64> {
    let s = s.trim().to_uppercase();
    let (num_str, unit) = if s.ends_with("KB")
        || s.ends_with("MB")
        || s.ends_with("GB")
        || s.ends_with("TB")
        || s.ends_with("PB")
    {
        (&s[..s.len() - 2], &s[s.len() - 2..])
    } else if s.ends_with('B') {
        (&s[..s.len() - 1], "B")
    } else {
        return Err(Error::validation("invalid byte format".to_string()));
    };

    let num: f64 = num_str.trim().parse().map_err(|_| Error::validation("invalid number"))?;
    let multiplier = match unit {
        "B" => 1.0,
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "PB" => 1024.0 * 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return Err(Error::validation("invalid unit")),
    };

    Ok((num * multiplier) as u64)
}

/// Generate a unique filename with timestamp.
pub fn unique_filename(original: &str) -> String {
    let timestamp = chrono::Utc::now().format("%Y%m%d_%H%M%S%.3f");
    let path = Path::new(original);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext =
        path.extension().and_then(|s| s.to_str()).map(|s| format!(".{}", s)).unwrap_or_default();
    format!("{}_{}{}", stem, timestamp, ext)
}

/// Calculate directory size recursively.
pub fn dir_size(path: &Path) -> Result<u64> {
    let mut total = 0u64;
    for entry in walkdir::WalkDir::new(path) {
        let entry = entry?;
        if entry.file_type().is_file() {
            total += entry.metadata()?.len();
        }
    }
    Ok(total)
}

/// Count files in directory recursively.
pub fn count_files(path: &Path) -> Result<usize> {
    let mut count = 0;
    for entry in walkdir::WalkDir::new(path) {
        let entry = entry?;
        if entry.file_type().is_file() {
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcore::types::identifiers::InvestigationId;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_validate_investigation_id() {
        let id = InvestigationId::new();
        let validated = validate_investigation_id(&id.to_string()).unwrap();
        assert_eq!(id, validated);
    }

    #[test]
    fn test_validate_invalid_id() {
        let result = validate_investigation_id("invalid");
        assert!(result.is_err());
    }

    #[test]
    fn test_sanitize_path() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path();
        let file = base.join("test.txt");
        std::fs::write(&file, b"test").unwrap();

        let sanitized = sanitize_path(&file, base).unwrap();
        // On Windows, canonicalize adds \\?\ prefix, so compare canonicalized paths
        assert_eq!(sanitized, file.canonicalize().unwrap());
    }

    #[test]
    fn test_sanitize_path_traversal() {
        let temp_dir = TempDir::new().unwrap();
        let base = temp_dir.path();
        let outside = Path::new("/etc/passwd");

        let result = sanitize_path(outside, base);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), Error::PathTraversal(_)));
    }

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.00 KB");
        assert_eq!(format_bytes(1536), "1.50 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.00 MB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.00 GB");
    }

    #[test]
    fn test_parse_bytes() {
        assert_eq!(parse_bytes("512 B").unwrap(), 512);
        assert_eq!(parse_bytes("1 KB").unwrap(), 1024);
        assert_eq!(parse_bytes("1.5 MB").unwrap(), 1572864); // 1.5 * 1024 * 1024
        assert_eq!(parse_bytes("1 GB").unwrap(), 1073741824);
    }

    #[test]
    fn test_parse_bytes_invalid() {
        assert!(parse_bytes("invalid").is_err());
        assert!(parse_bytes("1 XB").is_err());
    }

    #[test]
    fn test_unique_filename() {
        let name = unique_filename("test.txt");
        assert!(name.starts_with("test_"));
        assert!(name.ends_with(".txt"));
        assert!(name.len() > "test_.txt".len());
    }

    #[test]
    fn test_dir_size() {
        let temp_dir = TempDir::new().unwrap();
        let subdir = temp_dir.path().join("subdir");
        std::fs::create_dir(&subdir).unwrap();

        std::fs::write(subdir.join("file1.txt"), b"hello").unwrap(); // 5 bytes
        std::fs::write(subdir.join("file2.txt"), b"world!").unwrap(); // 6 bytes

        let size = dir_size(&subdir).unwrap();
        assert_eq!(size, 11);
    }

    #[test]
    fn test_count_files() {
        let temp_dir = TempDir::new().unwrap();
        std::fs::write(temp_dir.path().join("file1.txt"), b"1").unwrap();
        std::fs::write(temp_dir.path().join("file2.txt"), b"2").unwrap();
        std::fs::create_dir(temp_dir.path().join("subdir")).unwrap();
        std::fs::write(temp_dir.path().join("subdir").join("file3.txt"), b"3").unwrap();

        let count = count_files(temp_dir.path()).unwrap();
        assert_eq!(count, 3);
    }
}
