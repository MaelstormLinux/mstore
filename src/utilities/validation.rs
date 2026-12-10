//! Validation utilities for mstore.

use crate::error::{Error, Result};
use mcore::evidence::reference::EvidenceType;
use mcore::intelligence::entity::EntityType;
use mcore::intelligence::observation::ObservationType;
use mcore::intelligence::relationship::RelationshipType;
use mcore::provenance::source::SourceType;
use mcore::types::timestamps::Timestamp;
use std::str::FromStr;

/// Validate an entity type string.
pub fn validate_entity_type(s: &str) -> Result<EntityType> {
    EntityType::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate an observation type string.
pub fn validate_observation_type(s: &str) -> Result<ObservationType> {
    ObservationType::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a relationship type string.
pub fn validate_relationship_type(s: &str) -> Result<RelationshipType> {
    RelationshipType::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a source type string.
pub fn validate_source_type(s: &str) -> Result<SourceType> {
    SourceType::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate an evidence type string.
pub fn validate_evidence_type(s: &str) -> Result<EvidenceType> {
    EvidenceType::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a timestamp string (RFC3339).
pub fn validate_timestamp(s: &str) -> Result<Timestamp> {
    Timestamp::from_rfc3339(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a timestamp range.
pub fn validate_timestamp_range(start: &str, end: &str) -> Result<(Timestamp, Timestamp)> {
    let start_ts = validate_timestamp(start)?;
    let end_ts = validate_timestamp(end)?;

    if start_ts > end_ts {
        return Err(Error::validation("start timestamp must be before end timestamp"));
    }

    Ok((start_ts, end_ts))
}

/// Validate a UUID string.
pub fn validate_uuid(s: &str) -> Result<uuid::Uuid> {
    uuid::Uuid::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a hex string of specific length.
pub fn validate_hex(s: &str, expected_len: usize) -> Result<Vec<u8>> {
    if s.len() != expected_len {
        return Err(Error::validation(format!("hex string must be {} characters", expected_len)));
    }
    hex::decode(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a SHA-256 hash string.
pub fn validate_sha256(s: &str) -> Result<Vec<u8>> {
    validate_hex(s, 64)
}

/// Validate a SHA-512 hash string.
pub fn validate_sha512(s: &str) -> Result<Vec<u8>> {
    validate_hex(s, 128)
}

/// Validate a URL string.
pub fn validate_url(s: &str) -> Result<url::Url> {
    url::Url::parse(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate an email address (basic).
pub fn validate_email(s: &str) -> Result<String> {
    if s.contains('@') && s.contains('.') && !s.starts_with('@') && !s.ends_with('@') {
        Ok(s.to_string())
    } else {
        Err(Error::validation("invalid email format".to_string()))
    }
}

/// Validate a domain name (basic).
pub fn validate_domain(s: &str) -> Result<String> {
    if s.is_empty() || s.len() > 253 {
        return Err(Error::validation("invalid domain length"));
    }

    for label in s.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(Error::validation("invalid domain label"));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(Error::validation("domain label cannot start or end with hyphen"));
        }
        if !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(Error::validation("domain label contains invalid characters"));
        }
    }

    Ok(s.to_string())
}

/// Validate an IP address (basic).
pub fn validate_ip(s: &str) -> Result<std::net::IpAddr> {
    std::net::IpAddr::from_str(s).map_err(|e| Error::validation(e.to_string()))
}

/// Validate a port number.
pub fn validate_port(s: &str) -> Result<u16> {
    let port: u16 = s.parse().map_err(|_| Error::validation("invalid port number"))?;
    if port == 0 {
        return Err(Error::validation("port cannot be 0"));
    }
    Ok(port)
}

/// Validate a non-empty string.
pub fn validate_non_empty(s: &str, field_name: &str) -> Result<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(Error::validation(format!("{} cannot be empty", field_name)));
    }
    Ok(trimmed.to_string())
}

/// Validate string length.
pub fn validate_length(s: &str, min: usize, max: usize, field_name: &str) -> Result<String> {
    if s.len() < min || s.len() > max {
        return Err(Error::validation(format!(
            "{} must be between {} and {} characters",
            field_name, min, max
        )));
    }
    Ok(s.to_string())
}

/// Validate a positive number.
pub fn validate_positive<T: std::cmp::PartialOrd + Default + Copy>(
    value: T,
    field_name: &str,
) -> Result<T>
where
    T: std::fmt::Display,
{
    if value <= T::default() {
        return Err(Error::validation(format!("{} must be positive", field_name)));
    }
    Ok(value)
}

/// Validate a number in range.
pub fn validate_range<T: std::cmp::PartialOrd + Copy + std::fmt::Display>(
    value: T,
    min: T,
    max: T,
    field_name: &str,
) -> Result<T> {
    if value < min || value > max {
        return Err(Error::validation(format!(
            "{} must be between {} and {}",
            field_name, min, max
        )));
    }
    Ok(value)
}

/// Validation result builder for collecting multiple errors.
#[derive(Debug, Default)]
pub struct ValidationBuilder {
    errors: Vec<String>,
}

impl ValidationBuilder {
    /// Create a new validation builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a validation check.
    pub fn check(mut self, condition: bool, error_msg: impl Into<String>) -> Self {
        if !condition {
            self.errors.push(error_msg.into());
        }
        self
    }

    /// Add a validation check with a closure.
    pub fn check_with<T>(mut self, value: &T, check: impl FnOnce(&T) -> Option<String>) -> Self {
        if let Some(error) = check(value) {
            self.errors.push(error);
        }
        self
    }

    /// Build and return result.
    pub fn build(self) -> Result<()> {
        if self.errors.is_empty() { Ok(()) } else { Err(Error::validation(self.errors.join("; "))) }
    }

    /// Get all errors.
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// Check if there are errors.
    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_entity_type() {
        assert!(validate_entity_type("domain").is_ok());
        assert!(validate_entity_type("ip_address").is_ok());
        assert!(validate_entity_type("invalid").is_err());
    }

    #[test]
    fn test_validate_observation_type() {
        assert!(validate_observation_type("dns_resolution").is_ok());
        assert!(validate_observation_type("invalid").is_err());
    }

    #[test]
    fn test_validate_relationship_type() {
        assert!(validate_relationship_type("resolves_to").is_ok());
        assert!(validate_relationship_type("invalid").is_err());
    }

    #[test]
    fn test_validate_source_type() {
        assert!(validate_source_type("web").is_ok());
        assert!(validate_source_type("invalid").is_err());
    }

    #[test]
    fn test_validate_evidence_type() {
        assert!(validate_evidence_type("file").is_ok());
        assert!(validate_evidence_type("invalid").is_err());
    }

    #[test]
    fn test_validate_timestamp() {
        assert!(validate_timestamp("2024-01-01T00:00:00Z").is_ok());
        assert!(validate_timestamp("invalid").is_err());
    }

    #[test]
    fn test_validate_timestamp_range() {
        let (start, end) =
            validate_timestamp_range("2024-01-01T00:00:00Z", "2024-12-31T23:59:59Z").unwrap();
        assert!(start < end);

        let result = validate_timestamp_range("2024-12-31T23:59:59Z", "2024-01-01T00:00:00Z");
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_uuid() {
        assert!(validate_uuid("550e8400-e29b-41d4-a716-446655440000").is_ok());
        assert!(validate_uuid("invalid").is_err());
    }

    #[test]
    fn test_validate_hex() {
        assert!(validate_hex(&"a".repeat(64), 64).is_ok());
        assert!(validate_hex("abc", 64).is_err());
        assert!(validate_hex(&"g".repeat(64), 64).is_err());
    }

    #[test]
    fn test_validate_sha256() {
        assert!(validate_sha256(&"a".repeat(64)).is_ok());
        assert!(validate_sha256("abc").is_err());
    }

    #[test]
    fn test_validate_sha512() {
        assert!(validate_sha512(&"a".repeat(128)).is_ok());
        assert!(validate_sha512("abc").is_err());
    }

    #[test]
    fn test_validate_url() {
        assert!(validate_url("https://example.org").is_ok());
        assert!(validate_url("http://localhost:8080").is_ok());
        assert!(validate_url("invalid").is_err());
    }

    #[test]
    fn test_validate_email() {
        assert!(validate_email("test@example.org").is_ok());
        assert!(validate_email("invalid").is_err());
        assert!(validate_email("@example.org").is_err());
        assert!(validate_email("test@").is_err());
    }

    #[test]
    fn test_validate_domain() {
        assert!(validate_domain("example.org").is_ok());
        assert!(validate_domain("sub.example.org").is_ok());
        assert!(validate_domain("").is_err());
        assert!(validate_domain("-example.org").is_err());
        assert!(validate_domain("example-.org").is_err());
        assert!(validate_domain("exa_mple.org").is_err());
    }

    #[test]
    fn test_validate_ip() {
        assert!(validate_ip("192.0.2.1").is_ok());
        assert!(validate_ip("2001:db8::1").is_ok());
        assert!(validate_ip("invalid").is_err());
    }

    #[test]
    fn test_validate_port() {
        assert_eq!(validate_port("80").unwrap(), 80);
        assert_eq!(validate_port("443").unwrap(), 443);
        assert_eq!(validate_port("65535").unwrap(), 65535);
        assert!(validate_port("0").is_err());
        assert!(validate_port("65536").is_err());
        assert!(validate_port("invalid").is_err());
    }

    #[test]
    fn test_validate_non_empty() {
        assert!(validate_non_empty("test", "field").is_ok());
        assert!(validate_non_empty("", "field").is_err());
        assert!(validate_non_empty("  ", "field").is_err());
    }

    #[test]
    fn test_validate_length() {
        assert!(validate_length("test", 1, 10, "field").is_ok());
        assert!(validate_length("", 1, 10, "field").is_err());
        assert!(validate_length("toolong", 1, 5, "field").is_err());
    }

    #[test]
    fn test_validate_positive() {
        assert!(validate_positive(5i32, "field").is_ok());
        assert!(validate_positive(-1i32, "field").is_err());
        assert!(validate_positive(0i32, "field").is_err());
    }

    #[test]
    fn test_validate_range() {
        assert!(validate_range(5, 1, 10, "field").is_ok());
        assert!(validate_range(0, 1, 10, "field").is_err());
        assert!(validate_range(11, 1, 10, "field").is_err());
    }

    #[test]
    fn test_validation_builder() {
        let result = ValidationBuilder::new()
            .check(true, "should not error")
            .check(false, "first error")
            .check_with(&10, |v| if *v < 5 { Some("too small".to_string()) } else { None })
            .build();

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("first error"));
        assert!(err.to_string().contains("too small"));
    }

    #[test]
    fn test_validation_builder_success() {
        let result = ValidationBuilder::new()
            .check(true, "ok")
            .check_with(&10, |v| if *v > 5 { None } else { Some("small".to_string()) })
            .build();

        assert!(result.is_ok());
    }
}
