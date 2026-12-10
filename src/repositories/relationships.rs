//! Relationship repository for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use crate::repositories::investigations::{PaginatedResult, Pagination, SortOrder};
use indexmap::IndexMap;
use mcore::intelligence::attribute::{Attribute, AttributeValue};
use mcore::intelligence::relationship::{Relationship, RelationshipType};
use mcore::types::identifiers::{
    EntityId, InvestigationId, ObservationId, RelationshipId, SourceId,
};
use mcore::types::timestamps::Timestamp;
use mcore::types::version::SchemaVersion;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::str::FromStr;

/// Relationship filter.
#[derive(Debug, Clone, Default)]
pub struct RelationshipFilter {
    pub investigation_id: Option<InvestigationId>,
    pub relationship_type: Option<RelationshipType>,
    pub source_entity_id: Option<EntityId>,
    pub target_entity_id: Option<EntityId>,
    pub observation_id: Option<ObservationId>,
    pub source_id: Option<SourceId>,
    pub created_after: Option<Timestamp>,
    pub created_before: Option<Timestamp>,
}

impl RelationshipFilter {
    pub fn investigation_id(mut self, id: InvestigationId) -> Self {
        self.investigation_id = Some(id);
        self
    }

    pub fn relationship_type(mut self, rel_type: RelationshipType) -> Self {
        self.relationship_type = Some(rel_type);
        self
    }

    pub fn source_entity_id(mut self, id: EntityId) -> Self {
        self.source_entity_id = Some(id);
        self
    }

    pub fn target_entity_id(mut self, id: EntityId) -> Self {
        self.target_entity_id = Some(id);
        self
    }

    pub fn observation_id(mut self, id: ObservationId) -> Self {
        self.observation_id = Some(id);
        self
    }

    pub fn source_id(mut self, id: SourceId) -> Self {
        self.source_id = Some(id);
        self
    }

    pub fn created_after(mut self, ts: Timestamp) -> Self {
        self.created_after = Some(ts);
        self
    }

    pub fn created_before(mut self, ts: Timestamp) -> Self {
        self.created_before = Some(ts);
        self
    }
}

/// Relationship repository.
pub struct RelationshipRepository<'a> {
    db: &'a Database,
}

impl<'a> RelationshipRepository<'a> {
    /// Create a new relationship repository.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new relationship.
    pub fn create(&self, relationship: Relationship) -> Result<Relationship> {
        self.db.with_connection(|conn| {
            let observation_ids_json = serde_json::to_string(&relationship.observation_ids)?;
            let source_ids_json = serde_json::to_string(&relationship.source_ids)?;
            let attributes_json = attributes_to_json(&relationship.attributes)?;

            conn.execute(
                "INSERT INTO relationships (id, investigation_id, relationship_type, source_entity_id, target_entity_id, description, observation_ids, source_ids, created_at, updated_at, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    relationship.id.to_string(),
                    relationship.id.to_string(), // investigation_id - should be separate
                    relationship.relationship_type.to_string().to_lowercase(),
                    relationship.source_entity_id.to_string(),
                    relationship.target_entity_id.to_string(),
                    relationship.description,
                    observation_ids_json,
                    source_ids_json,
                    relationship.created_at.to_rfc3339(),
                    relationship.updated_at.to_rfc3339(),
                    relationship.schema_version.to_string(),
                    relationship.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(relationship)
        })
    }

    /// Create a relationship in an investigation.
    pub fn create_in_investigation(
        &self,
        investigation_id: &InvestigationId,
        relationship: Relationship,
    ) -> Result<Relationship> {
        self.db.with_connection(|conn| {
            let observation_ids_json = serde_json::to_string(&relationship.observation_ids)?;
            let source_ids_json = serde_json::to_string(&relationship.source_ids)?;
            let attributes_json = attributes_to_json(&relationship.attributes)?;

            conn.execute(
                "INSERT INTO relationships (id, investigation_id, relationship_type, source_entity_id, target_entity_id, description, observation_ids, source_ids, created_at, updated_at, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    relationship.id.to_string(),
                    investigation_id.to_string(),
                    relationship.relationship_type.to_string().to_lowercase(),
                    relationship.source_entity_id.to_string(),
                    relationship.target_entity_id.to_string(),
                    relationship.description,
                    observation_ids_json,
                    source_ids_json,
                    relationship.created_at.to_rfc3339(),
                    relationship.updated_at.to_rfc3339(),
                    relationship.schema_version.to_string(),
                    relationship.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(relationship)
        })
    }

    /// Get a relationship by ID.
    pub fn get(&self, id: &RelationshipId) -> Result<Option<Relationship>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, relationship_type, source_entity_id, target_entity_id, description, observation_ids, source_ids, created_at, updated_at, schema_version, custom_type, attributes
                 FROM relationships WHERE id = ?"
            )?;

            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(row_to_relationship(row)?)
            }).optional()?;

            Ok(result)
        })
    }

    /// Update a relationship.
    pub fn update(&self, relationship: Relationship) -> Result<Relationship> {
        let updated = Relationship { updated_at: Timestamp::now(), ..relationship };

        self.db.with_connection(|conn| {
            let observation_ids_json = serde_json::to_string(&updated.observation_ids)?;
            let source_ids_json = serde_json::to_string(&updated.source_ids)?;
            let attributes_json = attributes_to_json(&updated.attributes)?;

            let rows = conn.execute(
                "UPDATE relationships SET investigation_id = ?, relationship_type = ?, source_entity_id = ?, target_entity_id = ?, description = ?, observation_ids = ?, source_ids = ?, updated_at = ?, schema_version = ?, custom_type = ?, attributes = ?
                 WHERE id = ?",
                params![
                    updated.id.to_string(), // investigation_id
                    updated.relationship_type.to_string().to_lowercase(),
                    updated.source_entity_id.to_string(),
                    updated.target_entity_id.to_string(),
                    updated.description,
                    observation_ids_json,
                    source_ids_json,
                    updated.updated_at.to_rfc3339(),
                    updated.schema_version.to_string(),
                    updated.custom_type,
                    attributes_json,
                    updated.id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("relationship not found: {}", updated.id)));
            }

            Ok(updated)
        })
    }

    /// Delete a relationship.
    pub fn delete(&self, id: &RelationshipId) -> Result<()> {
        self.db.with_connection(|conn| {
            let rows =
                conn.execute("DELETE FROM relationships WHERE id = ?", params![id.to_string()])?;
            if rows == 0 {
                return Err(Error::not_found(format!("relationship not found: {}", id)));
            }
            Ok(())
        })
    }

    /// List relationships with pagination and filtering.
    pub fn list(
        &self,
        filter: RelationshipFilter,
        pagination: Pagination,
        sort_by: Option<&str>,
        sort_order: SortOrder,
    ) -> Result<PaginatedResult<Relationship>> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(rel_type) = filter.relationship_type {
                where_clauses.push("relationship_type = ?");
                params.push(Box::new(rel_type.to_string().to_lowercase()));
            }

            if let Some(source_entity) = filter.source_entity_id {
                where_clauses.push("source_entity_id = ?");
                params.push(Box::new(source_entity.to_string()));
            }

            if let Some(target_entity) = filter.target_entity_id {
                where_clauses.push("target_entity_id = ?");
                params.push(Box::new(target_entity.to_string()));
            }

            if let Some(obs_id) = filter.observation_id {
                where_clauses.push("observation_ids LIKE ?");
                params.push(Box::new(format!("%\"{}\"", obs_id)));
            }

            if let Some(src_id) = filter.source_id {
                where_clauses.push("source_ids LIKE ?");
                params.push(Box::new(format!("%\"{}\"", src_id)));
            }

            if let Some(after) = filter.created_after {
                where_clauses.push("created_at >= ?");
                params.push(Box::new(after.to_rfc3339()));
            }

            if let Some(before) = filter.created_before {
                where_clauses.push("created_at <= ?");
                params.push(Box::new(before.to_rfc3339()));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let sort_column = sort_by.unwrap_or("created_at");
            let order = match sort_order {
                SortOrder::Asc => "ASC",
                SortOrder::Desc => "DESC",
            };

            // Count total
            let count_sql = format!("SELECT COUNT(*) FROM relationships {}", where_clause);
            let total: usize = {
                let mut stmt = conn.prepare(&count_sql)?;
                stmt.query_row(params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| row.get::<_, i64>(0).map(|v| v as usize))?
            };

            // Get paginated results
            let data_sql = format!(
                "SELECT id, investigation_id, relationship_type, source_entity_id, target_entity_id, description, observation_ids, source_ids, created_at, updated_at, schema_version, custom_type, attributes
                 FROM relationships {} ORDER BY {} {} LIMIT ? OFFSET ?",
                where_clause, sort_column, order
            );

            let mut data_params = params;
            data_params.push(Box::new(pagination.limit as i64));
            data_params.push(Box::new(pagination.offset as i64));

            let mut stmt = conn.prepare(&data_sql)?;
            let rows = stmt.query_map(data_params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| {
                Ok(row_to_relationship(row)?)
            })?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Get relationships by investigation.
    pub fn by_investigation(
        &self,
        investigation_id: &InvestigationId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Relationship>> {
        self.list(
            RelationshipFilter::default().investigation_id(*investigation_id),
            pagination,
            None,
            SortOrder::Desc,
        )
    }

    /// Get relationships by source entity.
    pub fn by_source_entity(
        &self,
        source_entity_id: &EntityId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Relationship>> {
        self.list(
            RelationshipFilter::default().source_entity_id(*source_entity_id),
            pagination,
            None,
            SortOrder::Desc,
        )
    }

    /// Get relationships by target entity.
    pub fn by_target_entity(
        &self,
        target_entity_id: &EntityId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Relationship>> {
        self.list(
            RelationshipFilter::default().target_entity_id(*target_entity_id),
            pagination,
            None,
            SortOrder::Desc,
        )
    }

    /// Get relationships between two entities.
    pub fn between_entities(
        &self,
        source_id: &EntityId,
        target_id: &EntityId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Relationship>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, relationship_type, source_entity_id, target_entity_id, description, observation_ids, source_ids, created_at, updated_at, schema_version, custom_type, attributes
                 FROM relationships WHERE source_entity_id = ? AND target_entity_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?"
            )?;

            let rows = stmt.query_map(
                params![source_id.to_string(), target_id.to_string(), pagination.limit as i64, pagination.offset as i64],
                |row| Ok(row_to_relationship(row)?)
            )?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            // Count total
            let total: usize = conn.query_row(
                "SELECT COUNT(*) FROM relationships WHERE source_entity_id = ? AND target_entity_id = ?",
                params![source_id.to_string(), target_id.to_string()],
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Count relationships matching filter.
    pub fn count(&self, filter: RelationshipFilter) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(rel_type) = filter.relationship_type {
                where_clauses.push("relationship_type = ?");
                params.push(Box::new(rel_type.to_string().to_lowercase()));
            }

            if let Some(source_entity) = filter.source_entity_id {
                where_clauses.push("source_entity_id = ?");
                params.push(Box::new(source_entity.to_string()));
            }

            if let Some(target_entity) = filter.target_entity_id {
                where_clauses.push("target_entity_id = ?");
                params.push(Box::new(target_entity.to_string()));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let count_sql = format!("SELECT COUNT(*) FROM relationships {}", where_clause);
            let mut stmt = conn.prepare(&count_sql)?;
            let total: usize = stmt.query_row(
                params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(),
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;
            Ok(total)
        })
    }

    /// Check if a relationship exists.
    pub fn exists(&self, id: &RelationshipId) -> Result<bool> {
        self.db.with_connection(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM relationships WHERE id = ?",
                params![id.to_string()],
                |row| row.get(0),
            )?;
            Ok(count > 0)
        })
    }

    /// Add an observation ID to a relationship.
    pub fn add_observation(
        &self,
        relationship_id: &RelationshipId,
        observation_id: ObservationId,
    ) -> Result<Relationship> {
        let mut rel = self.get(relationship_id)?.ok_or_else(|| {
            Error::not_found(format!("relationship not found: {}", relationship_id))
        })?;

        if !rel.observation_ids.contains(&observation_id) {
            rel.observation_ids.push(observation_id);
            rel.updated_at = Timestamp::now();
            self.update(rel)
        } else {
            Ok(rel)
        }
    }

    /// Add a source ID to a relationship.
    pub fn add_source(
        &self,
        relationship_id: &RelationshipId,
        source_id: SourceId,
    ) -> Result<Relationship> {
        let mut rel = self.get(relationship_id)?.ok_or_else(|| {
            Error::not_found(format!("relationship not found: {}", relationship_id))
        })?;

        if !rel.source_ids.contains(&source_id) {
            rel.source_ids.push(source_id);
            rel.updated_at = Timestamp::now();
            self.update(rel)
        } else {
            Ok(rel)
        }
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

/// Convert row to Relationship.
fn row_to_relationship(row: &rusqlite::Row) -> Result<Relationship> {
    let id_str: String = row.get(0)?;
    let investigation_id_str: String = row.get(1)?;
    let relationship_type_str: String = row.get(2)?;
    let source_entity_id_str: String = row.get(3)?;
    let target_entity_id_str: String = row.get(4)?;
    let description: Option<String> = row.get(5)?;
    let observation_ids_json: String = row.get(6)?;
    let source_ids_json: String = row.get(7)?;
    let created_at_str: String = row.get(8)?;
    let updated_at_str: String = row.get(9)?;
    let schema_version_str: String = row.get(10)?;
    let custom_type: Option<String> = row.get(11)?;
    let attributes_json: String = row.get(12)?;

    let id = RelationshipId::from_str(&id_str).map_err(|e| Error::validation(e.to_string()))?;
    let investigation_id = InvestigationId::from_str(&investigation_id_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let relationship_type = RelationshipType::from_str(&relationship_type_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let source_entity_id =
        EntityId::from_str(&source_entity_id_str).map_err(|e| Error::validation(e.to_string()))?;
    let target_entity_id =
        EntityId::from_str(&target_entity_id_str).map_err(|e| Error::validation(e.to_string()))?;
    let created_at =
        Timestamp::from_rfc3339(&created_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let updated_at =
        Timestamp::from_rfc3339(&updated_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let schema_version =
        SchemaVersion::parse(&schema_version_str).map_err(|e| Error::validation(e.to_string()))?;

    let observation_ids: Vec<ObservationId> = {
        let strings: Vec<String> = serde_json::from_str(&observation_ids_json)
            .map_err(|e| Error::validation(e.to_string()))?;
        strings
            .into_iter()
            .map(|s| ObservationId::from_str(&s).map_err(|e| Error::validation(e.to_string())))
            .collect::<Result<Vec<_>>>()?
    };

    let source_ids: Vec<SourceId> = {
        let strings: Vec<String> =
            serde_json::from_str(&source_ids_json).map_err(|e| Error::validation(e.to_string()))?;
        strings
            .into_iter()
            .map(|s| SourceId::from_str(&s).map_err(|e| Error::validation(e.to_string())))
            .collect::<Result<Vec<_>>>()?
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

    Ok(Relationship {
        id,
        relationship_type,
        source_entity_id,
        target_entity_id,
        description,
        attributes,
        observation_ids,
        source_ids,
        created_at,
        updated_at,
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
    use mcore::intelligence::attribute::AttributeValue;
    use mcore::intelligence::relationship::{Relationship, RelationshipType};
    use mcore::types::identifiers::{
        EntityId, InvestigationId, ObservationId, RelationshipId, SourceId,
    };
    use tempfile::TempDir;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    #[test]
    fn test_create_relationship() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();
        let source_id = SourceId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(source_entity)
            .target_entity_id(target_entity)
            .source(source_id)
            .build()
            .unwrap();

        let created = repo.create_in_investigation(&inv_id, relationship.clone()).unwrap();
        assert_eq!(created.relationship_type(), RelationshipType::ResolvesTo);
        assert_eq!(created.source_entity_id(), &source_entity);
        assert_eq!(created.target_entity_id(), &target_entity);
    }

    #[test]
    fn test_get_relationship() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(source_entity)
            .target_entity_id(target_entity)
            .build()
            .unwrap();
        let id = relationship.id;

        repo.create_in_investigation(&inv_id, relationship).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.id, id);
    }

    #[test]
    fn test_same_source_target_fails() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let entity = EntityId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(entity)
            .target_entity_id(entity)
            .build();

        assert!(relationship.is_err());
    }

    #[test]
    fn test_delete_relationship() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(source_entity)
            .target_entity_id(target_entity)
            .build()
            .unwrap();
        let id = relationship.id;

        repo.create_in_investigation(&inv_id, relationship).unwrap();
        repo.delete(&id).unwrap();

        let fetched = repo.get(&id).unwrap();
        assert!(fetched.is_none());
    }

    #[test]
    fn test_list_by_investigation() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        for i in 0..5 {
            let relationship = Relationship::builder()
                .relationship_type(RelationshipType::ResolvesTo)
                .source_entity_id(source_entity)
                .target_entity_id(target_entity)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, relationship).unwrap();
        }

        let result = repo.by_investigation(&inv_id, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 5);
    }

    #[test]
    fn test_by_source_entity() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        for i in 0..3 {
            let relationship = Relationship::builder()
                .relationship_type(RelationshipType::ResolvesTo)
                .source_entity_id(source_entity)
                .target_entity_id(target_entity)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, relationship).unwrap();
        }

        let result = repo.by_source_entity(&source_entity, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 3);
    }

    #[test]
    fn test_by_target_entity() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        for i in 0..3 {
            let relationship = Relationship::builder()
                .relationship_type(RelationshipType::ResolvesTo)
                .source_entity_id(source_entity)
                .target_entity_id(target_entity)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, relationship).unwrap();
        }

        let result = repo.by_target_entity(&target_entity, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 3);
    }

    #[test]
    fn test_between_entities() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        for i in 0..3 {
            let relationship = Relationship::builder()
                .relationship_type(RelationshipType::ResolvesTo)
                .source_entity_id(source_entity)
                .target_entity_id(target_entity)
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, relationship).unwrap();
        }

        let result =
            repo.between_entities(&source_entity, &target_entity, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 3);
    }

    #[test]
    fn test_add_observation() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();
        let obs_id = ObservationId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(source_entity)
            .target_entity_id(target_entity)
            .build()
            .unwrap();
        let id = relationship.id;

        repo.create_in_investigation(&inv_id, relationship).unwrap();

        let updated = repo.add_observation(&id, obs_id).unwrap();
        assert_eq!(updated.observation_ids().len(), 1);
        assert_eq!(updated.observation_ids()[0], obs_id);
    }

    #[test]
    fn test_add_source() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();
        let source1 = SourceId::new();
        let source2 = SourceId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(source_entity)
            .target_entity_id(target_entity)
            .source(source1)
            .build()
            .unwrap();
        let id = relationship.id;

        repo.create_in_investigation(&inv_id, relationship).unwrap();

        let updated = repo.add_source(&id, source2).unwrap();
        assert_eq!(updated.source_ids().len(), 2);
    }

    #[test]
    fn test_relationship_attributes() {
        let db = setup_db();
        let repo = db.relationships();

        let inv_id = InvestigationId::new();
        let source_entity = EntityId::new();
        let target_entity = EntityId::new();

        let relationship = Relationship::builder()
            .relationship_type(RelationshipType::ResolvesTo)
            .source_entity_id(source_entity)
            .target_entity_id(target_entity)
            .attribute(Attribute::new("port", AttributeValue::Integer(443)))
            .build()
            .unwrap();

        repo.create_in_investigation(&inv_id, relationship.clone()).unwrap();

        let fetched = repo.get(&relationship.id).unwrap().unwrap();
        assert_eq!(fetched.attribute("port").unwrap().value().as_integer(), Some(443));
    }
}
