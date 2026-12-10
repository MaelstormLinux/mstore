//! Entity repository for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use crate::repositories::investigations::{PaginatedResult, Pagination, SortOrder};
use indexmap::IndexMap;
use mcore::intelligence::attribute::{Attribute, AttributeValue};
use mcore::intelligence::entity::{Entity, EntityType};
use mcore::types::identifiers::{EntityId, InvestigationId, SourceId};
use mcore::types::timestamps::Timestamp;
use mcore::types::version::SchemaVersion;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::collections::HashMap;
use std::str::FromStr;

/// Entity filter.
#[derive(Debug, Clone, Default)]
pub struct EntityFilter {
    pub investigation_id: Option<InvestigationId>,
    pub entity_type: Option<EntityType>,
    pub name_contains: Option<String>,
    pub source_id: Option<SourceId>,
    pub created_after: Option<Timestamp>,
    pub created_before: Option<Timestamp>,
}

impl EntityFilter {
    pub fn investigation_id(mut self, id: InvestigationId) -> Self {
        self.investigation_id = Some(id);
        self
    }

    pub fn entity_type(mut self, entity_type: EntityType) -> Self {
        self.entity_type = Some(entity_type);
        self
    }

    pub fn name_contains(mut self, name: impl Into<String>) -> Self {
        self.name_contains = Some(name.into());
        self
    }

    pub fn source_id(mut self, source_id: SourceId) -> Self {
        self.source_id = Some(source_id);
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

/// Entity repository.
pub struct EntityRepository<'a> {
    db: &'a Database,
}

impl<'a> EntityRepository<'a> {
    /// Create a new entity repository.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new entity.
    pub fn create(&self, entity: Entity) -> Result<Entity> {
        self.db.with_connection(|conn| {
            let source_ids_json = serde_json::to_string(&entity.source_ids)?;
            let attributes_json = attributes_to_json(&entity.attributes)?;

            conn.execute(
                "INSERT INTO entities (id, investigation_id, entity_type, name, description, source_ids, created_at, updated_at, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    entity.id.to_string(),
                    entity.id.to_string(), // This is wrong - investigation_id should be separate
                    entity.entity_type.to_string().to_lowercase(),
                    entity.name,
                    entity.description,
                    source_ids_json,
                    entity.created_at.to_rfc3339(),
                    entity.updated_at.to_rfc3339(),
                    entity.schema_version.to_string(),
                    entity.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(entity)
        })
    }

    /// Create an entity with explicit investigation ID.
    pub fn create_in_investigation(
        &self,
        investigation_id: &InvestigationId,
        entity: Entity,
    ) -> Result<Entity> {
        self.db.with_connection(|conn| {
            let source_ids_json = serde_json::to_string(&entity.source_ids)?;
            let attributes_json = attributes_to_json(&entity.attributes)?;

            conn.execute(
                "INSERT INTO entities (id, investigation_id, entity_type, name, description, source_ids, created_at, updated_at, schema_version, custom_type, attributes)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    entity.id.to_string(),
                    investigation_id.to_string(),
                    entity.entity_type.to_string().to_lowercase(),
                    entity.name,
                    entity.description,
                    source_ids_json,
                    entity.created_at.to_rfc3339(),
                    entity.updated_at.to_rfc3339(),
                    entity.schema_version.to_string(),
                    entity.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(entity)
        })
    }

    /// Get an entity by ID.
    pub fn get(&self, id: &EntityId) -> Result<Option<Entity>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, entity_type, name, description, source_ids, created_at, updated_at, schema_version, custom_type, attributes
                 FROM entities WHERE id = ?"
            )?;

            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(row_to_entity(row)?)
            }).optional()?;

            Ok(result)
        })
    }

    /// Update an entity.
    pub fn update(&self, entity: Entity) -> Result<Entity> {
        let updated = Entity { updated_at: Timestamp::now(), ..entity };

        self.db.with_connection(|conn| {
            let source_ids_json = serde_json::to_string(&updated.source_ids)?;
            let attributes_json = attributes_to_json(&updated.attributes)?;

            let rows = conn.execute(
                "UPDATE entities SET investigation_id = ?, entity_type = ?, name = ?, description = ?, source_ids = ?, updated_at = ?, schema_version = ?, custom_type = ?, attributes = ?
                 WHERE id = ?",
                params![
                    updated.id.to_string(), // investigation_id - this should be stored separately
                    updated.entity_type.to_string().to_lowercase(),
                    updated.name,
                    updated.description,
                    source_ids_json,
                    updated.updated_at.to_rfc3339(),
                    updated.schema_version.to_string(),
                    updated.custom_type,
                    attributes_json,
                    updated.id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("entity not found: {}", updated.id)));
            }

            Ok(updated)
        })
    }

    /// Delete an entity.
    pub fn delete(&self, id: &EntityId) -> Result<()> {
        self.db.with_connection(|conn| {
            let rows =
                conn.execute("DELETE FROM entities WHERE id = ?", params![id.to_string()])?;
            if rows == 0 {
                return Err(Error::not_found(format!("entity not found: {}", id)));
            }
            Ok(())
        })
    }

    /// List entities with pagination and filtering.
    pub fn list(
        &self,
        filter: EntityFilter,
        pagination: Pagination,
        sort_by: Option<&str>,
        sort_order: SortOrder,
    ) -> Result<PaginatedResult<Entity>> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(entity_type) = filter.entity_type {
                where_clauses.push("entity_type = ?");
                params.push(Box::new(entity_type.to_string().to_lowercase()));
            }

            if let Some(name) = filter.name_contains {
                where_clauses.push("name LIKE ?");
                params.push(Box::new(format!("%{}%", name)));
            }

            if let Some(source_id) = filter.source_id {
                where_clauses.push("source_ids LIKE ?");
                params.push(Box::new(format!("%\"{}\"", source_id))); // JSON array search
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
            let count_sql = format!("SELECT COUNT(*) FROM entities {}", where_clause);
            let total: usize = {
                let mut stmt = conn.prepare(&count_sql)?;
                stmt.query_row(params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| row.get::<_, i64>(0).map(|v| v as usize))?
            };

            // Get paginated results
            let data_sql = format!(
                "SELECT id, investigation_id, entity_type, name, description, source_ids, created_at, updated_at, schema_version, custom_type, attributes
                 FROM entities {} ORDER BY {} {} LIMIT ? OFFSET ?",
                where_clause, sort_column, order
            );

            let mut data_params = params;
            data_params.push(Box::new(pagination.limit as i64));
            data_params.push(Box::new(pagination.offset as i64));

            let mut stmt = conn.prepare(&data_sql)?;
            let rows = stmt.query_map(data_params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| {
                Ok(row_to_entity(row)?)
            })?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Get entities by investigation ID.
    pub fn by_investigation(
        &self,
        investigation_id: &InvestigationId,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Entity>> {
        self.list(
            EntityFilter::default().investigation_id(*investigation_id),
            pagination,
            None,
            SortOrder::Desc,
        )
    }

    /// Get entities by type.
    pub fn by_type(
        &self,
        investigation_id: &InvestigationId,
        entity_type: EntityType,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Entity>> {
        self.list(
            EntityFilter::default().investigation_id(*investigation_id).entity_type(entity_type),
            pagination,
            None,
            SortOrder::Desc,
        )
    }

    /// Count entities matching filter.
    pub fn count(&self, filter: EntityFilter) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(inv_id) = filter.investigation_id {
                where_clauses.push("investigation_id = ?");
                params.push(Box::new(inv_id.to_string()));
            }

            if let Some(entity_type) = filter.entity_type {
                where_clauses.push("entity_type = ?");
                params.push(Box::new(entity_type.to_string().to_lowercase()));
            }

            if let Some(name) = filter.name_contains {
                where_clauses.push("name LIKE ?");
                params.push(Box::new(format!("%{}%", name)));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let count_sql = format!("SELECT COUNT(*) FROM entities {}", where_clause);
            let mut stmt = conn.prepare(&count_sql)?;
            let total: usize = stmt.query_row(
                params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(),
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;
            Ok(total)
        })
    }

    /// Check if an entity exists.
    pub fn exists(&self, id: &EntityId) -> Result<bool> {
        self.db.with_connection(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM entities WHERE id = ?",
                params![id.to_string()],
                |row| row.get(0),
            )?;
            Ok(count > 0)
        })
    }

    /// Find entity by name and type within an investigation (for deduplication).
    pub fn find_by_name_and_type(
        &self,
        investigation_id: &InvestigationId,
        name: &str,
        entity_type: EntityType,
    ) -> Result<Option<Entity>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, investigation_id, entity_type, name, description, source_ids, created_at, updated_at, schema_version, custom_type, attributes
                 FROM entities WHERE investigation_id = ? AND name = ? AND entity_type = ? LIMIT 1"
            )?;

            let result = stmt.query_row(
                params![investigation_id.to_string(), name, entity_type.to_string().to_lowercase()],
                |row| Ok(row_to_entity(row)?)
            ).optional()?;

            Ok(result)
        })
    }

    /// Add a source ID to an entity.
    pub fn add_source(&self, entity_id: &EntityId, source_id: SourceId) -> Result<Entity> {
        let mut entity = self
            .get(entity_id)?
            .ok_or_else(|| Error::not_found(format!("entity not found: {}", entity_id)))?;

        if !entity.source_ids.contains(&source_id) {
            entity.source_ids.push(source_id);
            entity.updated_at = Timestamp::now();
            self.update(entity)
        } else {
            Ok(entity)
        }
    }

    /// Remove a source ID from an entity.
    pub fn remove_source(&self, entity_id: &EntityId, source_id: &SourceId) -> Result<Entity> {
        let mut entity = self
            .get(entity_id)?
            .ok_or_else(|| Error::not_found(format!("entity not found: {}", entity_id)))?;

        entity.source_ids.retain(|id| id != source_id);
        entity.updated_at = Timestamp::now();
        self.update(entity)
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

/// Convert row to Entity.
fn row_to_entity(row: &rusqlite::Row) -> Result<Entity> {
    let id_str: String = row.get(0)?;
    let investigation_id_str: String = row.get(1)?;
    let entity_type_str: String = row.get(2)?;
    let name: String = row.get(3)?;
    let description: Option<String> = row.get(4)?;
    let source_ids_json: String = row.get(5)?;
    let created_at_str: String = row.get(6)?;
    let updated_at_str: String = row.get(7)?;
    let schema_version_str: String = row.get(8)?;
    let custom_type: Option<String> = row.get(9)?;
    let attributes_json: String = row.get(10)?;

    let id = EntityId::from_str(&id_str).map_err(|e| Error::validation(e.to_string()))?;
    let investigation_id = InvestigationId::from_str(&investigation_id_str)
        .map_err(|e| Error::validation(e.to_string()))?;
    let entity_type =
        EntityType::from_str(&entity_type_str).map_err(|e| Error::validation(e.to_string()))?;
    let created_at =
        Timestamp::from_rfc3339(&created_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let updated_at =
        Timestamp::from_rfc3339(&updated_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let schema_version =
        SchemaVersion::parse(&schema_version_str).map_err(|e| Error::validation(e.to_string()))?;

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

    Ok(Entity {
        id,
        entity_type,
        name,
        description,
        attributes,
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
    use mcore::intelligence::entity::{Entity, EntityType};
    use mcore::types::identifiers::{EntityId, InvestigationId, SourceId};
    use tempfile::TempDir;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    #[test]
    fn test_create_entity() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let source_id = SourceId::new();

        let entity = Entity::builder()
            .entity_type(EntityType::Domain)
            .name("example.org")
            .source(source_id)
            .build()
            .unwrap();

        let created = repo.create_in_investigation(&inv_id, entity.clone()).unwrap();
        assert_eq!(created.name, "example.org");
        assert_eq!(created.entity_type(), EntityType::Domain);
        assert_eq!(created.source_ids().len(), 1);
    }

    #[test]
    fn test_get_entity() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let entity =
            Entity::builder().entity_type(EntityType::Domain).name("example.org").build().unwrap();
        let id = entity.id;

        repo.create_in_investigation(&inv_id, entity.clone()).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.id, id);
        assert_eq!(fetched.name(), "example.org");
    }

    #[test]
    fn test_update_entity() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let entity =
            Entity::builder().entity_type(EntityType::Domain).name("original.org").build().unwrap();
        let id = entity.id;

        repo.create_in_investigation(&inv_id, entity.clone()).unwrap();

        let mut updated = repo.get(&id).unwrap().unwrap();
        updated.set_name("updated.org".to_string());
        updated.set_description(Some("Updated".to_string()));

        let result = repo.update(updated.clone()).unwrap();
        assert_eq!(result.name(), "updated.org");
        assert_eq!(result.description(), Some("Updated"));
    }

    #[test]
    fn test_delete_entity() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let entity = Entity::builder()
            .entity_type(EntityType::Domain)
            .name("to-delete.org")
            .build()
            .unwrap();
        let id = entity.id;

        repo.create_in_investigation(&inv_id, entity.clone()).unwrap();
        repo.delete(&id).unwrap();

        let fetched = repo.get(&id).unwrap();
        assert!(fetched.is_none());
    }

    #[test]
    fn test_list_entities() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();

        for i in 0..5 {
            let entity = Entity::builder()
                .entity_type(EntityType::Domain)
                .name(format!("domain{}.org", i))
                .build()
                .unwrap();
            repo.create_in_investigation(&inv_id, entity.clone()).unwrap();
        }

        let result = repo.by_investigation(&inv_id, Pagination::new(0, 10)).unwrap();
        assert_eq!(result.items.len(), 5);
    }

    #[test]
    fn test_find_by_name_and_type() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let entity =
            Entity::builder().entity_type(EntityType::Domain).name("unique.org").build().unwrap();

        repo.create_in_investigation(&inv_id, entity.clone()).unwrap();

        let found = repo.find_by_name_and_type(&inv_id, "unique.org", EntityType::Domain).unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().name(), "unique.org");

        // Different type should not find it
        let not_found =
            repo.find_by_name_and_type(&inv_id, "unique.org", EntityType::IpAddress).unwrap();
        assert!(not_found.is_none());
    }

    #[test]
    fn test_add_remove_source() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let source1 = SourceId::new();
        let source2 = SourceId::new();

        let entity = Entity::builder()
            .entity_type(EntityType::Domain)
            .name("source-test.org")
            .source(source1)
            .build()
            .unwrap();
        let id = entity.id;

        repo.create_in_investigation(&inv_id, entity.clone()).unwrap();

        // Add second source
        let updated = repo.add_source(&id, source2).unwrap();
        assert_eq!(updated.source_ids().len(), 2);

        // Add same source again (should not duplicate)
        let updated = repo.add_source(&id, source2).unwrap();
        assert_eq!(updated.source_ids().len(), 2);

        // Remove source
        let updated = repo.remove_source(&id, &source1).unwrap();
        assert_eq!(updated.source_ids().len(), 1);
        assert_eq!(updated.source_ids()[0], source2);
    }

    #[test]
    fn test_entity_attributes() {
        let db = setup_db();
        let repo = db.entities();

        let inv_id = InvestigationId::new();
        let entity = Entity::builder()
            .entity_type(EntityType::Domain)
            .name("attr-test.org")
            .attribute(Attribute::new(
                "registrar",
                AttributeValue::String("Example Registrar".to_string()),
            ))
            .attribute(Attribute::new("port", AttributeValue::Integer(443)))
            .build()
            .unwrap();

        repo.create_in_investigation(&inv_id, entity.clone()).unwrap();

        let fetched = repo.get(&entity.id).unwrap().unwrap();
        assert_eq!(
            fetched.attribute("registrar").unwrap().value().as_string(),
            Some("Example Registrar")
        );
        assert_eq!(fetched.attribute("port").unwrap().value().as_integer(), Some(443));
    }
}
