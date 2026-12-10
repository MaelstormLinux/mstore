//! Observation repository for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use crate::repositories::investigations::{PaginatedResult, Pagination, SortOrder};
use indexmap::IndexMap;
    use mcore::intelligence::attribute::{Attribute, AttributeValue};
use mcore::intelligence::entity::{Entity, EntityType};
use mcore::intelligence::observation::{Observation, ObservationType};
use mcore::provenance::confidence::Confidence;
use mcore::provenance::source::{Source, SourceType};
use mcore::types::identifiers::{EntityId, InvestigationId, ObservationId, SourceId};
use mcore::types::timestamps::Timestamp;
use mcore::types::version::SchemaVersion;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::str::FromStr;

/// Observation filter.
#[derive(Debug, Clone, Default)]
pub struct ObservationFilter {
    pub investigation_id: Option<InvestigationId>,
    pub observation_type: Option<ObservationType>,
    pub subject_entity_id: Option<EntityId>,
    pub source_id: Option<SourceId>,
    pub collected_after: Option<Timestamp>,
    pub collected_before: Option<Timestamp>,
    pub has_confidence: Option<bool>,
}

impl ObservationFilter {
    pub fn investigation_id(mut self, id: InvestigationId) -> Self {
        self.investigation_id = Some(id);
        self
    }

    pub fn observation_type(mut self, obs_type: ObservationType) -> Self {
        self.observation_type = Some(obs_type);
        self
    }

    pub fn subject_entity_id(mut self, id: EntityId) -> Self {
        self.subject_entity_id = Some(id);
        self
    }

    pub fn source_id(mut self, id: SourceId) -> Self {
        self.source_id = Some(id);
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

    pub fn has_confidence(mut self, has: bool) -> Self {
        self.has_confidence = Some(has);
        self
    }
}

/// Observation repository.
pub struct ObservationRepository<'a> {
    db: &'a Database,
}

impl<'a> ObservationRepository<'a> {
    /// Create a new observation repository.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new observation in an investigation.
    /// Use create_in_investigation instead.
    pub fn create(&self, _observation: Observation) -> Result<Observation> {
        Err(Error::validation("create requires investigation_id, use create_in_investigation"))
    }

    /// Create an observation in an investigation.
    pub fn create_in_investigation(
        &self,
        investigation_id: &InvestigationId,
        observation: Observation,
    ) -> Result<Observation> {
        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&observation.attributes)?;
            let confidence_json = observation.confidence.as_ref().map(|c| serde_json::to_string(c)).transpose()?;

            conn.execute(
                "INSERT INTO observations (id, investigation_id, observation_type, subject_entity_id, observed_value, description, source_id, collected_at, confidence, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    observation.id.to_string(),
                    investigation_id.to_string(),
                    observation.observation_type.to_string().to_lowercase(),
                    observation.subject_entity_id.to_string(),
                    serde_json::to_string(&observation.observed_value)?,
                    observation.description,
                    observation.source_id.to_string(),
                    observation.collected_at.to_rfc3339(),
                    confidence_json,
                    observation.schema_version.to_string(),
                    observation.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(observation)
        })
    }

    /// Get an observation by ID.
    pub fn get(&self, id: &ObservationId) -> Result<Option<Observation>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, observation_type, subject_entity_id, observed_value, description, source_id, collected_at, confidence, schema_version, custom_type, attributes
                 FROM observations WHERE id = ?"
            )?;

            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(row_to_observation(row)?)
            }).optional()?;

            Ok(result)
        })
    }

    /// Update an observation.
    pub fn update(&self, observation: Observation) -> Result<Observation> {
        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&observation.attributes)?;
            let confidence_json = observation.confidence.as_ref().map(|c| serde_json::to_string(c)).transpose()?;

            let rows = conn.execute(
                "UPDATE observations SET observation_type = ?, subject_entity_id = ?, observed_value = ?, description = ?, source_id = ?, collected_at = ?, confidence = ?, schema_version = ?, custom_type = ?, attributes = ?
                 WHERE id = ?",
                params![
                    observation.observation_type.to_string().to_lowercase(),
                    observation.subject_entity_id.to_string(),
                    serde_json::to_string(&observation.observed_value)?,
                    observation.description,
                    observation.source_id.to_string(),
                    observation.collected_at.to_rfc3339(),
                    confidence_json,
                    observation.schema_version.to_string(),
                    observation.custom_type,
                    attributes_json,
                    observation.id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("observation not found: {}", observation.id)));
            }

            Ok(observation)
        })
    }

    /// Delete an observation.
    pub fn delete(&self, id: &ObservationId) -> Result<()> {
        self.db.with_connection(|conn| {
            let rows =
                conn.execute("DELETE FROM observations WHERE id = ?", params![id.to_string()])?;
            if rows == 0 {
                return Err(Error::not_found(format!("observation not found: {}", id)));
            }
            Ok(())
        })
    }

    /// List observations with pagination and filtering.
    pub fn list(
        &self,
        filter: ObservationFilter,
        pagination: Pagination,
        sort_by: Option<&str>,
        sort_order: SortOrder,
    ) -> Result<PaginatedResult<Observation>> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(obs_type) = filter.observation_type {
                where_clauses.push("observation_type = ?");
                params.push(Box::new(obs_type.to_string().to_lowercase()));
            }

            if let Some(subject_entity) = filter.subject_entity_id {
                where_clauses.push("subject_entity_id = ?");
                params.push(Box::new(subject_entity.to_string()));
            }

            if let Some(source_id) = filter.source_id {
                where_clauses.push("source_id = ?");
                params.push(Box::new(source_id.to_string()));
            }

            if let Some(after) = filter.collected_after {
                where_clauses.push("collected_at >= ?");
                params.push(Box::new(after.to_rfc3339()));
            }

            if let Some(before) = filter.collected_before {
                where_clauses.push("collected_at <= ?");
                params.push(Box::new(before.to_rfc3339()));
            }

            if let Some(has_confidence) = filter.has_confidence {
                if has_confidence {
                    where_clauses.push("confidence IS NOT NULL");
                } else {
                    where_clauses.push("confidence IS NULL");
                }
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
            let count_sql = format!("SELECT COUNT(*) FROM observations {}", where_clause);
            let total: usize = {
                let mut stmt = conn.prepare(&count_sql)?;
                stmt.query_row(params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| row.get::<_, i64>(0).map(|v| v as usize))?
            };

            // Get paginated results
            let data_sql = format!(
                "SELECT id, investigation_id, observation_type, subject_entity_id, observed_value, description, source_id, collected_at, confidence, schema_version, custom_type, attributes
                 FROM observations {} ORDER BY {} {} LIMIT ? OFFSET ?",
                where_clause, sort_column, order
            );

            let mut data_params = params;
            data_params.push(Box::new(pagination.limit as i64));
            data_params.push(Box::new(pagination.offset as i64));

            let mut stmt = conn.prepare(&data_sql)?;
            let rows = stmt.query_map(data_params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| {
                Ok(row_to_observation(row)?)
            })?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Get observations by investigation.
    pub fn by_investigation(
        &self,
        investigation_id: &InvestigationId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Observation>> {
        self.list(
            ObservationFilter::default().investigation_id(*investigation_id),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Get observations by subject entity.
    pub fn by_subject_entity(
        &self,
        subject_entity_id: &EntityId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Observation>> {
        self.list(
            ObservationFilter::default().subject_entity_id(*subject_entity_id),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Get observations by source.
    pub fn by_source(
        &self,
        source_id: &SourceId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Observation>> {
        self.list(
            ObservationFilter::default().source_id(*source_id),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Get observations by type.
    pub fn by_type(
        &self,
        investigation_id: &InvestigationId,
        observation_type: ObservationType,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Observation>> {
        self.list(
            ObservationFilter::default()
                .investigation_id(*investigation_id)
                .observation_type(observation_type),
            pagination,
            Some("collected_at"),
            SortOrder::Desc,
        )
    }

    /// Count observations matching filter.
    pub fn count(&self, filter: ObservationFilter) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(obs_type) = filter.observation_type {
                where_clauses.push("observation_type = ?");
                params.push(Box::new(obs_type.to_string().to_lowercase()));
            }

            if let Some(subject_entity) = filter.subject_entity_id {
                where_clauses.push("subject_entity_id = ?");
                params.push(Box::new(subject_entity.to_string()));
            }

            if let Some(source_id) = filter.source_id {
                where_clauses.push("source_id = ?");
                params.push(Box::new(source_id.to_string()));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let count_sql = format!("SELECT COUNT(*) FROM observations {}", where_clause);
            let mut stmt = conn.prepare(&count_sql)?;
            let total: usize = stmt.query_row(
                params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(),
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;
            Ok(total)
        })
    }

    /// Check if an observation exists.
    pub fn exists(&self, id: &ObservationId) -> Result<bool> {
        self.db.with_connection(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM observations WHERE id = ?",
                params![id.to_string()],
                |row| row.get(0),
            )?;
            Ok(count > 0)
        })
    }

    /// Set confidence on an observation.
    pub fn set_confidence(
        &self,
        observation_id: &ObservationId,
        confidence: Confidence,
    ) -> Result<Observation> {
        let mut obs = self.get(observation_id)?.ok_or_else(|| {
            Error::not_found(format!("observation not found: {}", observation_id))
        })?;
        obs.confidence = Some(confidence);
        self.update(obs)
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

/// Convert row to Observation.
fn row_to_observation(row: &rusqlite::Row) -> Result<Observation> {
    let id_str: String = row.get(0)?;
    let investigation_id_str: String = row.get(1)?;
    let observation_type_str: String = row.get(2)?;
    let subject_entity_id_str: String = row.get(3)?;
    let observed_value_json: String = row.get(4)?;
    let description: Option<String> = row.get(5)?;
    let source_id_str: String = row.get(6)?;
    let collected_at_str: String = row.get(7)?;
    let confidence_json: Option<String> = row.get(8)?;
    let schema_version_str: String = row.get(9)?;
    let custom_type: Option<String> = row.get(10)?;
    let attributes_json: String = row.get(11)?;

    let id = ObservationId::from_str(&id_str).map_err(|e| Error::validation(e.to_string()))?;
    let investigation_id = InvestigationId::from_str(&investigation_id_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let observation_type = ObservationType::from_str(&observation_type_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let subject_entity_id =
        EntityId::from_str(&subject_entity_id_str).map_err(|e| Error::validation(e.to_string()))?;
    let observed_value: Value =
        serde_json::from_str(&observed_value_json).map_err(|e| Error::validation(e.to_string()))?;
    let source_id =
        SourceId::from_str(&source_id_str).map_err(|e| Error::validation(e.to_string()))?;
    let collected_at =
        Timestamp::from_rfc3339(&collected_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let schema_version =
        SchemaVersion::parse(&schema_version_str).map_err(|e| Error::validation(e.to_string()))?;

    let confidence = if let Some(json) = confidence_json {
        Some(serde_json::from_str(&json).map_err(|e| Error::validation(e.to_string()))?)
    } else {
        None
    };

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

    Ok(Observation {
        id,
        observation_type,
        subject_entity_id,
        observed_value,
        description,
        attributes,
        source_id,
        collected_at,
        confidence,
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
    use crate::repositories::{investigations::Investigation, RepositoryAccess};
    use mcore::intelligence::attribute::AttributeValue;
    use mcore::intelligence::entity::{Entity, EntityType};
    use mcore::intelligence::observation::{Observation, ObservationType};
    use mcore::provenance::confidence::{Confidence, ConfidenceLevel};
    use mcore::provenance::source::{Source, SourceType};
    use mcore::types::identifiers::{EntityId, InvestigationId, ObservationId, SourceId};
    use tempfile::TempDir;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    fn setup_db_with_investigation() -> (Database, InvestigationId, EntityId, SourceId) {
        let db = setup_db();
        let inv_id = InvestigationId::new();
        let entity_id = EntityId::new();
        let source_id = SourceId::new();

        let inv = Investigation::builder()
            .id(inv_id)
            .name("Test Investigation")
            .build()
            .unwrap();
        db.investigations().create(inv).unwrap();

        let entity = Entity::builder()
            .id(entity_id)
            .entity_type(EntityType::Domain)
            .name("test.example.org")
            .source(source_id)
            .build()
            .unwrap();
        db.entities().create_in_investigation(&inv_id, entity).unwrap();

        let source = Source::builder()
            .id(source_id)
            .source_type(SourceType::Web)
            .name("Test Source")
            .build()
            .unwrap();
        db.sources().create(source).unwrap();

        (db, inv_id, entity_id, source_id)
    }

    #[test]
    fn test_create_observation() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let observation = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .build()
            .unwrap();

        let created = repo.create_in_investigation(&inv_id, observation.clone()).unwrap();
        assert_eq!(created.observation_type(), ObservationType::DnsResolution);
        assert_eq!(created.subject_entity_id(), &entity_id);
        assert_eq!(created.source_id(), &source_id);
    }

    #[test]
    fn test_get_observation() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let observation = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .build()
            .unwrap();
        let id = observation.id;

        repo.create_in_investigation(&inv_id, observation).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.id, id);
    }

    #[test]
    fn test_delete_observation() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let observation = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .build()
            .unwrap();
        let id = observation.id;

        repo.create_in_investigation(&inv_id, observation).unwrap();
        repo.delete(&id).unwrap();

        let fetched = repo.get(&id).unwrap();
        assert!(fetched.is_none());
    }

    #[test]
    fn test_list_by_investigation() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        for i in 0..5 {
            let observation = Observation::builder()
                .observation_type(ObservationType::DnsResolution)
                .subject_entity_id(entity_id)
                .observed_value(serde_json::json!({"ip": format!("192.0.2.{}", i)}))
                .unwrap()
                .source_id(source_id)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, observation).unwrap();
        }

        let result = repo.by_investigation(&inv_id, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 5);
    }

    #[test]
    fn test_by_subject_entity() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        for i in 0..3 {
            let observation = Observation::builder()
                .observation_type(ObservationType::DnsResolution)
                .subject_entity_id(entity_id)
                .observed_value(serde_json::json!({"ip": format!("192.0.2.{}", i)}))
                .unwrap()
                .source_id(source_id)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, observation).unwrap();
        }

        let result = repo.by_subject_entity(&entity_id, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 3);
    }

    #[test]
    fn test_by_type() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let observation = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, observation).unwrap();

        let observation = Observation::builder()
            .observation_type(ObservationType::WhoisRecord)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"registrar": "Example"}))
            .unwrap()
            .source_id(source_id)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, observation).unwrap();

        let dns_result =
            repo.by_type(&inv_id, ObservationType::DnsResolution, Pagination::new(0, 10)).unwrap();
        assert_eq!(dns_result.items.len(), 1);

        let whois_result =
            repo.by_type(&inv_id, ObservationType::WhoisRecord, Pagination::new(0, 10)).unwrap();
        assert_eq!(whois_result.items.len(), 1);
    }

    #[test]
    fn test_set_confidence() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let observation = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .build()
            .unwrap();
        let id = observation.id;

        repo.create_in_investigation(&inv_id, observation).unwrap();

        let confidence =
            Confidence::builder().level(ConfidenceLevel::High).score(0.9).build().unwrap();

        let updated = repo.set_confidence(&id, confidence).unwrap();
        assert!(updated.has_confidence());
        assert_eq!(updated.confidence_level(), Some(ConfidenceLevel::High));
    }

    #[test]
    fn test_observation_attributes() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let observation = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .attribute(Attribute::new("resolver", AttributeValue::String("8.8.8.8".to_string())))
            .build()
            .unwrap();

        repo.create_in_investigation(&inv_id, observation.clone()).unwrap();

        let fetched = repo.get(&observation.id).unwrap().unwrap();
        assert_eq!(fetched.attribute("resolver").unwrap().value().as_string(), Some("8.8.8.8"));
    }

    #[test]
    fn test_filter_by_date_range() {
        let (db, inv_id, entity_id, source_id) = setup_db_with_investigation();
        let repo = db.observations();

        let now = Timestamp::now();
        let one_hour_ago = now - std::time::Duration::from_secs(3600);
        let one_hour_future = now + std::time::Duration::from_secs(3600);
        let yesterday = now - std::time::Duration::from_secs(86400);
        let tomorrow = now + std::time::Duration::from_secs(86400);

        // Create observation with past timestamp (outside range)
        let mut obs1 = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
            .unwrap()
            .source_id(source_id)
            .collected_at(yesterday)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, obs1).unwrap();

        // Create observation with recent timestamp (within range)
        let mut obs2 = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.2"}))
            .unwrap()
            .source_id(source_id)
            .collected_at(one_hour_ago)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, obs2).unwrap();

        // Create observation with future timestamp (outside range)
        let mut obs3 = Observation::builder()
            .observation_type(ObservationType::DnsResolution)
            .subject_entity_id(entity_id)
            .observed_value(serde_json::json!({"ip": "192.0.2.3"}))
            .unwrap()
            .source_id(source_id)
            .collected_at(tomorrow)
            .build()
            .unwrap();
        repo.create_in_investigation(&inv_id, obs3).unwrap();

        // Filter by date range - last 12 hours to next 12 hours
        let filter = ObservationFilter::default()
            .investigation_id(inv_id)
            .collected_after(now - std::time::Duration::from_secs(43200)) // 12 hours ago
            .collected_before(now + std::time::Duration::from_secs(43200)); // 12 hours from now

        let result = repo
            .list(filter, Pagination::default(), Some("collected_at"), SortOrder::Desc)
            .unwrap();
        assert_eq!(result.items.len(), 1); // Only the recent one (1 hour ago)
        assert_eq!(result.items[0].collected_at(), one_hour_ago);
    }
}
