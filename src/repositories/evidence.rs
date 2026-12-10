//! Evidence repository for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use crate::repositories::investigations::{PaginatedResult, Pagination, SortOrder};
use indexmap::IndexMap;
use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
use mcore::evidence::reference::{EvidenceBuilder, EvidenceReference, EvidenceType};
use mcore::intelligence::attribute::{Attribute, AttributeValue};
use mcore::types::identifiers::{EvidenceId, InvestigationId, SourceId};
use mcore::types::timestamps::Timestamp;
use mcore::types::version::SchemaVersion;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;

/// Evidence filter.
#[derive(Debug, Clone, Default)]
pub struct EvidenceFilter {
    pub investigation_id: Option<InvestigationId>,
    pub evidence_type: Option<EvidenceType>,
    pub source_id: Option<SourceId>,
    pub filename_contains: Option<String>,
    pub hash_algorithm: Option<HashAlgorithm>,
    pub integrity_hash: Option<String>,
    pub collected_after: Option<Timestamp>,
    pub collected_before: Option<Timestamp>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
}

impl EvidenceFilter {
    pub fn investigation_id(mut self, id: InvestigationId) -> Self {
        self.investigation_id = Some(id);
        self
    }

    pub fn evidence_type(mut self, evidence_type: EvidenceType) -> Self {
        self.evidence_type = Some(evidence_type);
        self
    }

    pub fn source_id(mut self, id: SourceId) -> Self {
        self.source_id = Some(id);
        self
    }

    pub fn filename_contains(mut self, name: impl Into<String>) -> Self {
        self.filename_contains = Some(name.into());
        self
    }

    pub fn hash_algorithm(mut self, algorithm: HashAlgorithm) -> Self {
        self.hash_algorithm = Some(algorithm);
        self
    }

    pub fn integrity_hash(mut self, hash: impl Into<String>) -> Self {
        self.integrity_hash = Some(hash.into());
        self
    }

    pub fn collected_after(mut self, ts: Timestamp) -> Self {
        self.collected_after = Some(ts);
        self
    }

    pub fn collected_before(mut self, ts: Timestamp) -> Self {
        self.collected_before = Some(ts);
        self
    }

    pub fn min_size(mut self, size: u64) -> Self {
        self.min_size = Some(size);
        self
    }

    pub fn max_size(mut self, size: u64) -> Self {
        self.max_size = Some(size);
        self
    }
}

/// Evidence repository.
pub struct EvidenceRepository<'a> {
    db: &'a Database,
}

impl<'a> EvidenceRepository<'a> {
    /// Create a new evidence repository.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new evidence reference.
    pub fn create(&self, evidence: EvidenceReference) -> Result<EvidenceReference> {
        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&evidence.attributes)?;
            let storage_path_str = evidence.storage_path.as_ref().map(|p| p.to_string_lossy().to_string());

            conn.execute(
                "INSERT INTO evidence (id, investigation_id, evidence_type, original_filename, media_type, size_bytes, integrity_hash, hash_algorithm, collected_at, source_id, description, storage_path, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    evidence.id.to_string(),
                    evidence.id.to_string(), // investigation_id - should be separate
                    evidence.evidence_type.to_string().to_lowercase(),
                    evidence.original_filename,
                    evidence.media_type,
                    evidence.size_bytes as i64,
                    evidence.integrity_hash.to_hex(),
                    evidence.integrity_hash.algorithm().to_string().to_lowercase(),
                    evidence.collected_at.to_rfc3339(),
                    evidence.source_id.to_string(),
                    evidence.description,
                    storage_path_str,
                    evidence.schema_version.to_string(),
                    evidence.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(evidence)
        })
    }

    /// Create an evidence reference in an investigation.
    pub fn create_in_investigation(
        &self,
        investigation_id: &InvestigationId,
        evidence: EvidenceReference,
    ) -> Result<EvidenceReference> {
        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&evidence.attributes)?;
            let storage_path_str = evidence.storage_path.as_ref().map(|p| p.to_string_lossy().to_string());

            conn.execute(
                "INSERT INTO evidence (id, investigation_id, evidence_type, original_filename, media_type, size_bytes, integrity_hash, hash_algorithm, collected_at, source_id, description, storage_path, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    evidence.id.to_string(),
                    investigation_id.to_string(),
                    evidence.evidence_type.to_string().to_lowercase(),
                    evidence.original_filename,
                    evidence.media_type,
                    evidence.size_bytes as i64,
                    evidence.integrity_hash.to_hex(),
                    evidence.integrity_hash.algorithm().to_string().to_lowercase(),
                    evidence.collected_at.to_rfc3339(),
                    evidence.source_id.to_string(),
                    evidence.description,
                    storage_path_str,
                    evidence.schema_version.to_string(),
                    evidence.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(evidence)
        })
    }

    /// Get an evidence reference by ID.
    pub fn get(&self, id: &EvidenceId) -> Result<Option<EvidenceReference>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, evidence_type, original_filename, media_type, size_bytes, integrity_hash, hash_algorithm, collected_at, source_id, description, storage_path, schema_version, custom_type, attributes
                 FROM evidence WHERE id = ?"
            )?;

            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(row_to_evidence(row)?)
            }).optional()?;

            Ok(result)
        })
    }

    /// Update an evidence reference.
    pub fn update(&self, evidence: EvidenceReference) -> Result<EvidenceReference> {
        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&evidence.attributes)?;
            let storage_path_str = evidence.storage_path.as_ref().map(|p| p.to_string_lossy().to_string());

            let rows = conn.execute(
                "UPDATE evidence SET investigation_id = ?, evidence_type = ?, original_filename = ?, media_type = ?, size_bytes = ?, integrity_hash = ?, hash_algorithm = ?, collected_at = ?, source_id = ?, description = ?, storage_path = ?, schema_version = ?, custom_type = ?, attributes = ?
                 WHERE id = ?",
                params![
                    evidence.id.to_string(), // investigation_id
                    evidence.evidence_type.to_string().to_lowercase(),
                    evidence.original_filename,
                    evidence.media_type,
                    evidence.size_bytes as i64,
                    evidence.integrity_hash.to_hex(),
                    evidence.integrity_hash.algorithm().to_string().to_lowercase(),
                    evidence.collected_at.to_rfc3339(),
                    evidence.source_id.to_string(),
                    evidence.description,
                    storage_path_str,
                    evidence.schema_version.to_string(),
                    evidence.custom_type,
                    attributes_json,
                    evidence.id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("evidence not found: {}", evidence.id)));
            }

            Ok(evidence)
        })
    }

    /// Delete an evidence reference.
    pub fn delete(&self, id: &EvidenceId) -> Result<()> {
        self.db.with_connection(|conn| {
            let rows =
                conn.execute("DELETE FROM evidence WHERE id = ?", params![id.to_string()])?;
            if rows == 0 {
                return Err(Error::not_found(format!("evidence not found: {}", id)));
            }
            Ok(())
        })
    }

    /// List evidence with pagination and filtering.
    pub fn list(
        &self,
        filter: EvidenceFilter,
        pagination: Pagination,
        sort_by: Option<&str>,
        sort_order: SortOrder,
    ) -> Result<PaginatedResult<EvidenceReference>> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(evd_type) = filter.evidence_type {
                where_clauses.push("evidence_type = ?");
                params.push(Box::new(evd_type.to_string().to_lowercase()));
            }

            if let Some(src_id) = filter.source_id {
                where_clauses.push("source_id = ?");
                params.push(Box::new(src_id.to_string()));
            }

            if let Some(filename) = filter.filename_contains {
                where_clauses.push("original_filename LIKE ?");
                params.push(Box::new(format!("%{}%", filename)));
            }

            if let Some(algo) = filter.hash_algorithm {
                where_clauses.push("hash_algorithm = ?");
                params.push(Box::new(algo.to_string().to_lowercase()));
            }

            if let Some(hash) = filter.integrity_hash {
                where_clauses.push("integrity_hash = ?");
                params.push(Box::new(hash));
            }

            if let Some(after) = filter.collected_after {
                where_clauses.push("collected_at >= ?");
                params.push(Box::new(after.to_rfc3339()));
            }

            if let Some(before) = filter.collected_before {
                where_clauses.push("collected_at <= ?");
                params.push(Box::new(before.to_rfc3339()));
            }

            if let Some(min_size) = filter.min_size {
                where_clauses.push("size_bytes >= ?");
                params.push(Box::new(min_size as i64));
            }

            if let Some(max_size) = filter.max_size {
                where_clauses.push("size_bytes <= ?");
                params.push(Box::new(max_size as i64));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let sort_column = sort_by.unwrap_or("collected_at");
            let order = match sort_order {
                SortOrder::Asc => "ASC",
                SortOrder::Desc => "DESC",
            };

            // Count total
            let count_sql = format!("SELECT COUNT(*) FROM evidence {}", where_clause);
            let total: usize = {
                let mut stmt = conn.prepare(&count_sql)?;
                stmt.query_row(params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| row.get::<_, i64>(0).map(|v| v as usize))?
            };

            // Get paginated results
            let data_sql = format!(
                "SELECT id, investigation_id, evidence_type, original_filename, media_type, size_bytes, integrity_hash, hash_algorithm, collected_at, source_id, description, storage_path, schema_version, custom_type, attributes
                 FROM evidence {} ORDER BY {} {} LIMIT ? OFFSET ?",
                where_clause, sort_column, order
            );

            let mut data_params = params;
            data_params.push(Box::new(pagination.limit as i64));
            data_params.push(Box::new(pagination.offset as i64));

            let mut stmt = conn.prepare(&data_sql)?;
            let rows = stmt.query_map(data_params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| {
                Ok(row_to_evidence(row)?)
            })?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Get evidence by investigation.
    pub fn by_investigation(
        &self,
        investigation_id: &InvestigationId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<EvidenceReference>> {
        self.list(
            EvidenceFilter::default().investigation_id(*investigation_id),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Get evidence by source.
    pub fn by_source(
        &self,
        source_id: &SourceId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<EvidenceReference>> {
        self.list(
            EvidenceFilter::default().source_id(*source_id),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Get evidence by type.
    pub fn by_type(
        &self,
        investigation_id: &InvestigationId,
        evidence_type: EvidenceType,
        pagination: Pagination,
    ) -> Result<PaginatedResult<EvidenceReference>> {
        self.list(
            EvidenceFilter::default()
                .investigation_id(*investigation_id)
                .evidence_type(evidence_type),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Find evidence by integrity hash.
    pub fn find_by_hash(
        &self,
        hash: &str,
        algorithm: HashAlgorithm,
    ) -> Result<Option<EvidenceReference>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, evidence_type, original_filename, media_type, size_bytes, integrity_hash, hash_algorithm, collected_at, source_id, description, storage_path, schema_version, custom_type, attributes
                 FROM evidence WHERE integrity_hash = ? AND hash_algorithm = ? LIMIT 1"
            )?;

            let result = stmt.query_row(
                params![hash, algorithm.to_string().to_lowercase()],
                |row| Ok(row_to_evidence(row)?)
            ).optional()?;

            Ok(result)
        })
    }

    /// Count evidence matching filter.
    pub fn count(&self, filter: EvidenceFilter) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(evd_type) = filter.evidence_type {
                where_clauses.push("evidence_type = ?");
                params.push(Box::new(evd_type.to_string().to_lowercase()));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let count_sql = format!("SELECT COUNT(*) FROM evidence {}", where_clause);
            let mut stmt = conn.prepare(&count_sql)?;
            let total: usize = stmt.query_row(
                params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(),
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;
            Ok(total)
        })
    }

    /// Check if evidence exists.
    pub fn exists(&self, id: &EvidenceId) -> Result<bool> {
        self.db.with_connection(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM evidence WHERE id = ?",
                params![id.to_string()],
                |row| row.get(0),
            )?;
            Ok(count > 0)
        })
    }

    /// Get total evidence size for an investigation.
    pub fn total_size(&self, investigation_id: &InvestigationId) -> Result<u64> {
        self.db.with_connection(|conn| {
            let size: Option<i64> = conn
                .query_row(
                    "SELECT SUM(size_bytes) FROM evidence WHERE investigation_id = ?",
                    params![investigation_id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;

            Ok(size.unwrap_or(0) as u64)
        })
    }

    /// Get evidence count by type for an investigation.
    pub fn count_by_type(
        &self,
        investigation_id: &InvestigationId,
    ) -> Result<HashMap<EvidenceType, usize>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT evidence_type, COUNT(*) FROM evidence WHERE investigation_id = ? GROUP BY evidence_type"
            )?;

            let rows = stmt.query_map(params![investigation_id.to_string()], |row| {
                let evd_type_str: String = row.get(0)?;
                let count: usize = row.get::<_, i64>(1).map(|v| v as usize)?;
                let evd_type = EvidenceType::from_str(&evd_type_str).map_err(|e| Error::validation(e.to_string()))?;
                Ok((evd_type, count))
            })?;

            let mut map = HashMap::new();
            for row in rows {
                let (evd_type, count) = row?;
                map.insert(evd_type, count);
            }

            Ok(map)
        })
    }
}

/// Convert attributes to JSON string.
fn attributes_to_json(attributes: &IndexMap<String, Attribute>) -> Result<String> {
    let mut map = serde_json::Map::new();
    for (key, attr) in attributes {
        map.insert(key.clone(), attribute_value_to_json(&attr.value));
    }
    Ok(serde_json::to_string(&map)?)
}

/// Convert AttributeValue to JSON.
fn attribute_value_to_json(value: &AttributeValue) -> Value {
    match value {
        AttributeValue::String(s) => Value::String(s.clone()),
        AttributeValue::Integer(i) => Value::Number((*i).into()),
        AttributeValue::Float(f) => {
            Value::Number(serde_json::Number::from_f64(*f).unwrap_or(serde_json::Number::from(0)))
        }
        AttributeValue::Boolean(b) => Value::Bool(*b),
        AttributeValue::Array(arr) => {
            Value::Array(arr.iter().map(attribute_value_to_json).collect())
        }
        AttributeValue::Object(obj) => {
            let mut map = serde_json::Map::new();
            for (k, v) in obj {
                map.insert(k.clone(), attribute_value_to_json(v));
            }
            Value::Object(map)
        }
        AttributeValue::Timestamp(ts) => Value::String(ts.to_rfc3339()),
        AttributeValue::Null => Value::Null,
    }
}

/// Convert row to EvidenceReference.
fn row_to_evidence(row: &rusqlite::Row) -> Result<EvidenceReference> {
    let id_str: String = row.get(0)?;
    let investigation_id_str: String = row.get(1)?;
    let evidence_type_str: String = row.get(2)?;
    let original_filename: String = row.get(3)?;
    let media_type: Option<String> = row.get(4)?;
    let size_bytes: i64 = row.get(5)?;
    let integrity_hash_hex: String = row.get(6)?;
    let hash_algorithm_str: String = row.get(7)?;
    let collected_at_str: String = row.get(8)?;
    let source_id_str: String = row.get(9)?;
    let description: Option<String> = row.get(10)?;
    let storage_path_str: Option<String> = row.get(11)?;
    let schema_version_str: String = row.get(12)?;
    let custom_type: Option<String> = row.get(13)?;
    let attributes_json: String = row.get(14)?;

    let id = EvidenceId::from_str(&id_str).map_err(|e| Error::validation(e.to_string()))?;
    let investigation_id = InvestigationId::from_str(&investigation_id_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let evidence_type =
        EvidenceType::from_str(&evidence_type_str).map_err(|e| Error::validation(e.to_string()))?;
    let hash_algorithm = HashAlgorithm::from_str(&hash_algorithm_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let collected_at =
        Timestamp::from_rfc3339(&collected_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let source_id =
        SourceId::from_str(&source_id_str).map_err(|e| Error::validation(e.to_string()))?;
    let schema_version =
        SchemaVersion::parse(&schema_version_str).map_err(|e| Error::validation(e.to_string()))?;

    let integrity_hash = IntegrityHash::new(hash_algorithm, &integrity_hash_hex)
        .map_err(|e| Error::validation(e.to_string()))?;

    let storage_path = storage_path_str.map(PathBuf::from);

    let attributes_map: serde_json::Value =
        serde_json::from_str(&attributes_json).map_err(|e| Error::validation(e.to_string()))?;

    let mut attributes = IndexMap::new();
    if let Value::Object(obj) = attributes_map {
        for (key, value) in obj {
            if let Some(attr_value) = json_to_attribute_value(&value) {
                attributes.insert(key.clone(), Attribute::new(key, attr_value));
            }
        }
    }

    Ok(EvidenceReference {
        id,
        evidence_type,
        original_filename,
        media_type,
        size_bytes: size_bytes as u64,
        integrity_hash,
        collected_at,
        source_id,
        description,
        storage_path,
        attributes,
        schema_version,
        custom_type,
    })
}

/// Convert JSON value to AttributeValue.
fn json_to_attribute_value(value: &Value) -> Option<AttributeValue> {
    match value {
        Value::String(s) => Some(AttributeValue::String(s.clone())),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(AttributeValue::Integer(i))
            } else if let Some(f) = n.as_f64() {
                Some(AttributeValue::Float(f))
            } else {
                None
            }
        }
        Value::Bool(b) => Some(AttributeValue::Boolean(*b)),
        Value::Array(arr) => {
            let values: Vec<AttributeValue> =
                arr.iter().filter_map(json_to_attribute_value).collect();
            Some(AttributeValue::Array(values))
        }
        Value::Object(obj) => {
            let mut map = IndexMap::new();
            for (k, v) in obj {
                if let Some(attr_value) = json_to_attribute_value(v) {
                    map.insert(k.clone(), attr_value);
                }
            }
            Some(AttributeValue::Object(map))
        }
        Value::Null => Some(AttributeValue::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use crate::database::Database;
    use crate::repositories::RepositoryAccess;
    use mcore::evidence::integrity::{HashAlgorithm, IntegrityHash};
    use mcore::evidence::reference::{EvidenceBuilder, EvidenceType};
    use mcore::intelligence::attribute::AttributeValue;
    use mcore::types::identifiers::{EvidenceId, InvestigationId, SourceId};
    use tempfile::TempDir;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    #[test]
    fn test_create_evidence() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();

        let evidence = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("test.txt")
            .size_bytes(1024)
            .integrity_hash(hash)
            .source_id(source_id)
            .media_type("text/plain")
            .build()
            .unwrap();

        let created = repo.create_in_investigation(&inv_id, evidence.clone()).unwrap();
        assert_eq!(created.evidence_type(), EvidenceType::File);
        assert_eq!(created.original_filename(), "test.txt");
        assert_eq!(created.size_bytes(), 1024);
    }

    #[test]
    fn test_get_evidence() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();

        let evidence = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("test.txt")
            .size_bytes(1024)
            .integrity_hash(hash)
            .source_id(source_id)
            .build()
            .unwrap();
        let id = evidence.id;

        repo.create_in_investigation(&inv_id, evidence.clone()).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.id, id);
    }

    #[test]
    fn test_delete_evidence() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();

        let evidence = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("test.txt")
            .size_bytes(1024)
            .integrity_hash(hash)
            .source_id(source_id)
            .build()
            .unwrap();
        let id = evidence.id;

        repo.create_in_investigation(&inv_id, evidence.clone()).unwrap();
        repo.delete(&id).unwrap();

        let fetched = repo.get(&id).unwrap();
        assert!(fetched.is_none());
    }

    #[test]
    fn test_list_by_investigation() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        for i in 0..3 {
            let hash = IntegrityHash::new(HashAlgorithm::Sha256, format!("{:064x}", i)).unwrap();
            let evidence = EvidenceBuilder::default()
                .evidence_type(EvidenceType::File)
                .original_filename(format!("file{}.txt", i))
                .size_bytes(1024 * (i + 1) as u64)
                .integrity_hash(hash)
                .source_id(source_id)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, evidence.clone()).unwrap();
        }

        let result = repo.by_investigation(&inv_id, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 3);
    }

    #[test]
    fn test_find_by_hash() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "deadbeef".repeat(8)).unwrap();

        let evidence = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("unique.txt")
            .size_bytes(1024)
            .integrity_hash(hash.clone())
            .source_id(source_id)
            .build()
            .unwrap();

        repo.create_in_investigation(&inv_id, evidence.clone()).unwrap();

        let found = repo.find_by_hash(&hash.to_hex(), HashAlgorithm::Sha256).unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().integrity_hash().to_hex(), hash.to_hex());

        let wrong_hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();
        let not_found = repo.find_by_hash(&wrong_hash.to_hex(), HashAlgorithm::Sha256).unwrap();
        assert!(not_found.is_none());
    }

    #[test]
    fn test_total_size() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let hash1 = IntegrityHash::new(HashAlgorithm::Sha256, "1".repeat(64)).unwrap();
        let evidence1 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("file1.txt")
            .size_bytes(1000)
            .integrity_hash(hash1)
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, evidence1).unwrap();

        let hash2 = IntegrityHash::new(HashAlgorithm::Sha256, "2".repeat(64)).unwrap();
        let evidence2 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("file2.txt")
            .size_bytes(2000)
            .integrity_hash(hash2)
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, evidence2).unwrap();

        let total = repo.total_size(&inv_id).unwrap();
        assert_eq!(total, 3000);
    }

    #[test]
    fn test_count_by_type() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let hash1 = IntegrityHash::new(HashAlgorithm::Sha256, "1".repeat(64)).unwrap();
        let evidence1 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("file1.txt")
            .size_bytes(1000)
            .integrity_hash(hash1)
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, evidence1).unwrap();

        let hash2 = IntegrityHash::new(HashAlgorithm::Sha256, "2".repeat(64)).unwrap();
        let evidence2 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::Image)
            .original_filename("image1.png")
            .size_bytes(2000)
            .integrity_hash(hash2)
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, evidence2).unwrap();

        let counts = repo.count_by_type(&inv_id).unwrap();
        assert_eq!(counts.get(&EvidenceType::File), Some(&1));
        assert_eq!(counts.get(&EvidenceType::Image), Some(&1));
    }

    #[test]
    fn test_filter_by_size() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let hash1 = IntegrityHash::new(HashAlgorithm::Sha256, "1".repeat(64)).unwrap();
        let evidence1 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("small.txt")
            .size_bytes(500)
            .integrity_hash(hash1)
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, evidence1).unwrap();

        let hash2 = IntegrityHash::new(HashAlgorithm::Sha256, "2".repeat(64)).unwrap();
        let evidence2 = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("large.txt")
            .size_bytes(5000)
            .integrity_hash(hash2)
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, evidence2).unwrap();

        let filter = EvidenceFilter::default().investigation_id(inv_id).min_size(1000);

        let result =
            repo.list(filter, Pagination::default(), Some("size_bytes"), SortOrder::Asc).unwrap();
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].size_bytes(), 5000);
    }

    #[test]
    fn test_evidence_attributes() {
        let db = setup_db();
        let repo = db.evidence();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();
        let hash = IntegrityHash::new(HashAlgorithm::Sha256, "a".repeat(64)).unwrap();

        let evidence = EvidenceBuilder::default()
            .evidence_type(EvidenceType::File)
            .original_filename("attr.txt")
            .size_bytes(1024)
            .integrity_hash(hash)
            .source_id(source_id)
            .attribute(Attribute::new("case_id", AttributeValue::String("CASE-001".to_string())))
            .build()
            .unwrap();

        repo.create_in_investigation(&inv_id, evidence.clone()).unwrap();

        let fetched = repo.get(&evidence.id).unwrap().unwrap();
        let attr = fetched.attributes().get("case_id").unwrap();
        assert_eq!(attr.value().as_string(), Some("CASE-001"));
    }
}
