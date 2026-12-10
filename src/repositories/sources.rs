//! Source repository for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use crate::repositories::investigations::{PaginatedResult, Pagination, SortOrder};
use indexmap::IndexMap;
use mcore::intelligence::attribute::{Attribute, AttributeValue};
use mcore::provenance::source::{Source, SourceReliability, SourceType};
use mcore::types::identifiers::SourceId;
use mcore::types::timestamps::Timestamp;
use mcore::types::version::SchemaVersion;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::str::FromStr;
use url::Url;

/// Source filter.
#[derive(Debug, Clone, Default)]
pub struct SourceFilter {
    pub source_type: Option<SourceType>,
    pub reliability: Option<SourceReliability>,
    pub name_contains: Option<String>,
    pub url_contains: Option<String>,
    pub created_after: Option<Timestamp>,
    pub created_before: Option<Timestamp>,
}

impl SourceFilter {
    pub fn source_type(mut self, source_type: SourceType) -> Self {
        self.source_type = Some(source_type);
        self
    }

    pub fn reliability(mut self, reliability: SourceReliability) -> Self {
        self.reliability = Some(reliability);
        self
    }

    pub fn name_contains(mut self, name: impl Into<String>) -> Self {
        self.name_contains = Some(name.into());
        self
    }

    pub fn url_contains(mut self, url: impl Into<String>) -> Self {
        self.url_contains = Some(url.into());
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

/// Source repository.
pub struct SourceRepository<'a> {
    db: &'a Database,
}

impl<'a> SourceRepository<'a> {
    /// Create a new source repository.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new source.
    pub fn create(&self, source: Source) -> Result<Source> {
        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&source.attributes)?;
            let url_str = source.url.as_ref().map(|u| u.to_string());

            conn.execute(
                "INSERT INTO sources (id, source_type, name, description, url, reliability, created_at, updated_at, schema_version, custom_type, metadata)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    source.id.to_string(),
                    source.source_type.to_string().to_lowercase(),
                    source.name,
                    source.description,
                    url_str,
                    source.reliability.to_string().to_lowercase(),
                    source.created_at.to_rfc3339(),
                    source.updated_at.to_rfc3339(),
                    source.schema_version.to_string(),
                    source.custom_type,
                    attributes_json,
                ],
            )?;
            Ok(source)
        })
    }

    /// Get a source by ID.
    pub fn get(&self, id: &SourceId) -> Result<Option<Source>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, source_type, name, description, url, reliability, created_at, updated_at, schema_version, custom_type, metadata
                 FROM sources WHERE id = ?"
            )?;

            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(row_to_source(row)?)
            }).optional()?;

            Ok(result)
        })
    }

    /// Update a source.
    pub fn update(&self, source: Source) -> Result<Source> {
        let updated = Source { updated_at: Timestamp::now(), ..source };

        self.db.with_connection(|conn| {
            let attributes_json = attributes_to_json(&updated.attributes)?;
            let url_str = updated.url.as_ref().map(|u| u.to_string());

            let rows = conn.execute(
                "UPDATE sources SET source_type = ?, name = ?, description = ?, url = ?, reliability = ?, updated_at = ?, schema_version = ?, custom_type = ?, metadata = ?
                 WHERE id = ?",
                params![
                    updated.source_type.to_string().to_lowercase(),
                    updated.name,
                    updated.description,
                    url_str,
                    updated.reliability.to_string().to_lowercase(),
                    updated.updated_at.to_rfc3339(),
                    updated.schema_version.to_string(),
                    updated.custom_type,
                    attributes_json,
                    updated.id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("source not found: {}", updated.id)));
            }

            Ok(updated)
        })
    }

    /// Delete a source.
    pub fn delete(&self, id: &SourceId) -> Result<()> {
        self.db.with_connection(|conn| {
            let rows = conn.execute("DELETE FROM sources WHERE id = ?", params![id.to_string()])?;
            if rows == 0 {
                return Err(Error::not_found(format!("source not found: {}", id)));
            }
            Ok(())
        })
    }

    /// List sources with pagination and filtering.
    pub fn list(
        &self,
        filter: SourceFilter,
        pagination: Pagination,
        sort_by: Option<&str>,
        sort_order: SortOrder,
    ) -> Result<PaginatedResult<Source>> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(source_type) = filter.source_type {
                where_clauses.push("source_type = ?");
                params.push(Box::new(source_type.to_string().to_lowercase()));
            }

            if let Some(reliability) = filter.reliability {
                where_clauses.push("reliability = ?");
                params.push(Box::new(reliability.to_string().to_lowercase()));
            }

            if let Some(name) = filter.name_contains {
                where_clauses.push("name LIKE ?");
                params.push(Box::new(format!("%{}%", name)));
            }

            if let Some(url) = filter.url_contains {
                where_clauses.push("url LIKE ?");
                params.push(Box::new(format!("%{}%", url)));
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
            let count_sql = format!("SELECT COUNT(*) FROM sources {}", where_clause);
            let total: usize = {
                let mut stmt = conn.prepare(&count_sql)?;
                stmt.query_row(params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| row.get::<_, i64>(0).map(|v| v as usize))?
            };

            // Get paginated results
            let data_sql = format!(
                "SELECT id, source_type, name, description, url, reliability, created_at, updated_at, schema_version, custom_type, metadata
                 FROM sources {} ORDER BY {} {} LIMIT ? OFFSET ?",
                where_clause, sort_column, order
            );

            let mut data_params = params;
            data_params.push(Box::new(pagination.limit as i64));
            data_params.push(Box::new(pagination.offset as i64));

            let mut stmt = conn.prepare(&data_sql)?;
            let rows = stmt.query_map(data_params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| {
                Ok(row_to_source(row)?)
            })?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Get sources by type.
    pub fn by_type(
        &self,
        source_type: SourceType,
        pagination: Pagination,
    ) -> Result<PaginatedResult<Source>> {
        self.list(
            SourceFilter::default().source_type(source_type),
            pagination,
            None,
            SortOrder::Desc,
        )
    }

    /// Count sources matching filter.
    pub fn count(&self, filter: SourceFilter) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(source_type) = filter.source_type {
                where_clauses.push("source_type = ?");
                params.push(Box::new(source_type.to_string().to_lowercase()));
            }

            if let Some(reliability) = filter.reliability {
                where_clauses.push("reliability = ?");
                params.push(Box::new(reliability.to_string().to_lowercase()));
            }

            let where_clause = if where_clauses.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", where_clauses.join(" AND "))
            };

            let count_sql = format!("SELECT COUNT(*) FROM sources {}", where_clause);
            let mut stmt = conn.prepare(&count_sql)?;
            let total: usize = stmt.query_row(
                params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(),
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;
            Ok(total)
        })
    }

    /// Check if a source exists.
    pub fn exists(&self, id: &SourceId) -> Result<bool> {
        self.db.with_connection(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sources WHERE id = ?",
                params![id.to_string()],
                |row| row.get(0),
            )?;
            Ok(count > 0)
        })
    }

    /// Find source by URL.
    pub fn find_by_url(&self, url: &Url) -> Result<Option<Source>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, source_type, name, description, url, reliability, created_at, updated_at, schema_version, custom_type, metadata
                 FROM sources WHERE url = ? LIMIT 1"
            )?;

            let result = stmt.query_row(params![url.to_string()], |row| {
                Ok(row_to_source(row)?)
            }).optional()?;

            Ok(result)
        })
    }

    /// Set source reliability.
    pub fn set_reliability(
        &self,
        source_id: &SourceId,
        reliability: SourceReliability,
    ) -> Result<Source> {
        let mut source = self
            .get(source_id)?
            .ok_or_else(|| Error::not_found(format!("source not found: {}", source_id)))?;
        source.reliability = reliability;
        source.updated_at = Timestamp::now();
        self.update(source)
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

/// Convert row to Source.
fn row_to_source(row: &rusqlite::Row) -> Result<Source> {
    let id_str: String = row.get(0)?;
    let source_type_str: String = row.get(1)?;
    let name: String = row.get(2)?;
    let description: Option<String> = row.get(3)?;
    let url_str: Option<String> = row.get(4)?;
    let reliability_str: String = row.get(5)?;
    let created_at_str: String = row.get(6)?;
    let updated_at_str: String = row.get(7)?;
    let schema_version_str: String = row.get(8)?;
    let custom_type: Option<String> = row.get(9)?;
    let attributes_json: String = row.get(10)?;

    let id = SourceId::from_str(&id_str).map_err(|e| Error::validation(e.to_string()))?;
    let source_type =
        SourceType::from_str(&source_type_str).map_err(|e| Error::validation(e.to_string()))?;
    let reliability = match reliability_str.to_lowercase().as_str() {
        "high" => SourceReliability::High,
        "medium" => SourceReliability::Medium,
        "unknown" => SourceReliability::Unknown,
        "low" => SourceReliability::Low,
        _ => {
            return Err(Error::validation(format!(
                "invalid source reliability: {}",
                reliability_str
            )));
        }
    };
    let created_at =
        Timestamp::from_rfc3339(&created_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let updated_at =
        Timestamp::from_rfc3339(&updated_at_str).map_err(|e| Error::validation(e.to_string()))?;
    let schema_version =
        SchemaVersion::parse(&schema_version_str).map_err(|e| Error::validation(e.to_string()))?;

    let url = if let Some(s) = url_str {
        Some(Url::parse(&s).map_err(|e| Error::validation(e.to_string()))?)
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

    Ok(Source {
        id,
        source_type,
        name,
        description,
        url,
        reliability,
        attributes,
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
    use mcore::provenance::source::{Source, SourceReliability, SourceType};
    use mcore::types::identifiers::SourceId;
    use std::str::FromStr;
    use tempfile::TempDir;
    use url::Url;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    #[test]
    fn test_create_source() {
        let db = setup_db();
        let repo = db.sources();

        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("Example Site")
            .url_str("https://example.org")
            .unwrap()
            .reliability(SourceReliability::High)
            .build()
            .unwrap();

        let created = repo.create(source.clone()).unwrap();
        assert_eq!(created.source_type(), SourceType::Web);
        assert_eq!(created.name(), "Example Site");
        assert_eq!(created.reliability(), SourceReliability::High);
    }

    #[test]
    fn test_get_source() {
        let db = setup_db();
        let repo = db.sources();

        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("Test Source")
            .url_str("https://test.org")
            .unwrap()
            .build()
            .unwrap();
        let id = source.id;

        repo.create(source.clone()).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.id, id);
    }

    #[test]
    fn test_update_source() {
        let db = setup_db();
        let repo = db.sources();

        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("Original")
            .url_str("https://original.org")
            .unwrap()
            .reliability(SourceReliability::Medium)
            .build()
            .unwrap();
        let id = source.id;

        repo.create(source.clone()).unwrap();

        let mut updated = repo.get(&id).unwrap().unwrap();
        updated.name = "Updated".to_string();
        updated.reliability = SourceReliability::High;

        let result = repo.update(updated.clone()).unwrap();
        assert_eq!(result.name(), "Updated");
        assert_eq!(result.reliability(), SourceReliability::High);
    }

    #[test]
    fn test_delete_source() {
        let db = setup_db();
        let repo = db.sources();

        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("To Delete")
            .url_str("https://delete.org")
            .unwrap()
            .build()
            .unwrap();
        let id = source.id;

        repo.create(source.clone()).unwrap();
        repo.delete(&id).unwrap();

        let fetched = repo.get(&id).unwrap();
        assert!(fetched.is_none());
    }

    #[test]
    fn test_list_sources() {
        let db = setup_db();
        let repo = db.sources();

        for i in 0..5 {
            let source = Source::builder()
                .source_type(SourceType::Web)
                .name(format!("Source {}", i))
                .url_str(format!("https://source{}.org", i))
                .unwrap()
                .build()
                .unwrap();
            repo.create(source.clone()).unwrap();
        }

        let result = repo
            .list(SourceFilter::default(), Pagination::new(0, 10), None, SortOrder::Desc)
            .unwrap();
        assert_eq!(result.items.len(), 5);
    }

    #[test]
    fn test_by_type() {
        let db = setup_db();
        let repo = db.sources();

        let web_source = Source::builder()
            .source_type(SourceType::Web)
            .name("Web Source")
            .url_str("https://web.org")
            .unwrap()
            .build()
            .unwrap();
        repo.create(web_source).unwrap();

        let doc_source =
            Source::builder().source_type(SourceType::Document).name("Doc Source").build().unwrap();
        repo.create(doc_source).unwrap();

        let web_result = repo.by_type(SourceType::Web, Pagination::new(0, 10)).unwrap();
        assert_eq!(web_result.items.len(), 1);

        let doc_result = repo.by_type(SourceType::Document, Pagination::new(0, 10)).unwrap();
        assert_eq!(doc_result.items.len(), 1);
    }

    #[test]
    fn test_find_by_url() {
        let db = setup_db();
        let repo = db.sources();

        let url = Url::parse("https://unique.example.org").unwrap();
        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("Unique Source")
            .url(url.clone())
            .build()
            .unwrap();
        repo.create(source.clone()).unwrap();

        let found = repo.find_by_url(&url).unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().url().unwrap().as_str(), "https://unique.example.org/");

        let not_found = repo.find_by_url(&Url::parse("https://nonexistent.org").unwrap()).unwrap();
        assert!(not_found.is_none());
    }

    #[test]
    fn test_set_reliability() {
        let db = setup_db();
        let repo = db.sources();

        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("Reliability Test")
            .url_str("https://reliability.org")
            .unwrap()
            .build()
            .unwrap();
        let id = source.id;

        repo.create(source.clone()).unwrap();

        let updated = repo.set_reliability(&id, SourceReliability::High).unwrap();
        assert_eq!(updated.reliability(), SourceReliability::High);
    }

    #[test]
    fn test_source_attributes() {
        let db = setup_db();
        let repo = db.sources();

        let source = Source::builder()
            .source_type(SourceType::Web)
            .name("Attr Test")
            .url_str("https://attr.org")
            .unwrap()
            .attribute(Attribute::new("author", AttributeValue::String("John Doe".to_string())))
            .build()
            .unwrap();

        repo.create(source.clone()).unwrap();

        let fetched = repo.get(&source.id).unwrap().unwrap();
        assert_eq!(fetched.attribute("author").unwrap().value().as_string(), Some("John Doe"));
    }
}
