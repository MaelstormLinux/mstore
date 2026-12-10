//! Investigation repository for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use mcore::types::identifiers::InvestigationId;
use mcore::types::timestamps::Timestamp;
use mcore::types::version::SchemaVersion;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::collections::HashMap;
use std::str::FromStr;

/// Investigation status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum InvestigationStatus {
    Active,
    Archived,
    Deleted,
}

impl InvestigationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            InvestigationStatus::Active => "active",
            InvestigationStatus::Archived => "archived",
            InvestigationStatus::Deleted => "deleted",
        }
    }

    pub fn from_str(s: &str) -> Result<Self> {
        match s.to_lowercase().as_str() {
            "active" => Ok(InvestigationStatus::Active),
            "archived" => Ok(InvestigationStatus::Archived),
            "deleted" => Ok(InvestigationStatus::Deleted),
            _ => Err(Error::validation(format!("invalid investigation status: {}", s))),
        }
    }
}

/// Investigation record.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Investigation {
    pub id: InvestigationId,
    pub name: String,
    pub description: Option<String>,
    pub status: InvestigationStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub archived_at: Option<Timestamp>,
    pub schema_version: SchemaVersion,
    pub metadata: Value,
}

impl Investigation {
    /// Create a new investigation builder.
    pub fn builder() -> InvestigationBuilder {
        InvestigationBuilder::default()
    }
}

/// Builder for Investigation.
#[derive(Debug, Default, Clone)]
pub struct InvestigationBuilder {
    id: Option<InvestigationId>,
    name: Option<String>,
    description: Option<String>,
    status: Option<InvestigationStatus>,
    created_at: Option<Timestamp>,
    updated_at: Option<Timestamp>,
    archived_at: Option<Timestamp>,
    metadata: Option<Value>,
}

impl InvestigationBuilder {
    pub fn id(mut self, id: InvestigationId) -> Self {
        self.id = Some(id);
        self
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn status(mut self, status: InvestigationStatus) -> Self {
        self.status = Some(status);
        self
    }

    pub fn created_at(mut self, created_at: Timestamp) -> Self {
        self.created_at = Some(created_at);
        self
    }

    pub fn updated_at(mut self, updated_at: Timestamp) -> Self {
        self.updated_at = Some(updated_at);
        self
    }

    pub fn archived_at(mut self, archived_at: Timestamp) -> Self {
        self.archived_at = Some(archived_at);
        self
    }

    pub fn metadata(mut self, metadata: Value) -> Self {
        self.metadata = Some(metadata);
        self
    }

    pub fn build(self) -> Result<Investigation> {
        let id = self.id.unwrap_or_default();
        let name = self.name.ok_or_else(|| Error::validation("name is required"))?;
        let now = Timestamp::now();

        Ok(Investigation {
            id,
            name,
            description: self.description,
            status: self.status.unwrap_or(InvestigationStatus::Active),
            created_at: self.created_at.unwrap_or(now),
            updated_at: self.updated_at.unwrap_or(now),
            archived_at: self.archived_at,
            schema_version: SchemaVersion::CURRENT,
            metadata: self.metadata.unwrap_or(Value::Object(serde_json::Map::new())),
        })
    }
}

/// Pagination parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pagination {
    pub offset: usize,
    pub limit: usize,
}

impl Default for Pagination {
    fn default() -> Self {
        Self { offset: 0, limit: 50 }
    }
}

impl Pagination {
    pub fn new(offset: usize, limit: usize) -> Self {
        Self { offset, limit: limit.min(1000).max(1) }
    }

    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit.min(1000).max(1);
        self
    }

    pub fn offset(mut self, offset: usize) -> Self {
        self.offset = offset;
        self
    }
}

/// Sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

/// Investigation filter.
#[derive(Debug, Clone, Default)]
pub struct InvestigationFilter {
    pub status: Option<InvestigationStatus>,
    pub name_contains: Option<String>,
    pub created_after: Option<Timestamp>,
    pub created_before: Option<Timestamp>,
}

impl InvestigationFilter {
    pub fn status(mut self, status: InvestigationStatus) -> Self {
        self.status = Some(status);
        self
    }

    pub fn name_contains(mut self, name: impl Into<String>) -> Self {
        self.name_contains = Some(name.into());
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

/// Paginated result.
#[derive(Debug, Clone)]
pub struct PaginatedResult<T> {
    pub items: Vec<T>,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
}

impl<T> PaginatedResult<T> {
    pub fn new(items: Vec<T>, total: usize, offset: usize, limit: usize) -> Self {
        Self { items, total, offset, limit }
    }

    pub fn has_more(&self) -> bool {
        self.offset + self.items.len() < self.total
    }

    pub fn next_offset(&self) -> Option<usize> {
        if self.has_more() { Some(self.offset + self.limit) } else { None }
    }
}

/// Investigation repository.
pub struct InvestigationRepository<'a> {
    db: &'a Database,
}

impl<'a> InvestigationRepository<'a> {
    /// Create a new investigation repository.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new investigation.
    pub fn create(&self, investigation: Investigation) -> Result<Investigation> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO investigations (id, name, description, status, created_at, updated_at, archived_at, schema_version, metadata)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    investigation.id.to_string(),
                    investigation.name,
                    investigation.description,
                    investigation.status.as_str(),
                    investigation.created_at.to_rfc3339(),
                    investigation.updated_at.to_rfc3339(),
                    investigation.archived_at.map(|t| t.to_rfc3339()),
                    investigation.schema_version.to_string(),
                    investigation.metadata.to_string(),
                ],
            )?;
            Ok(investigation)
        })
    }

    /// Get an investigation by ID.
    pub fn get(&self, id: &InvestigationId) -> Result<Option<Investigation>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, description, status, created_at, updated_at, archived_at, schema_version, metadata
                 FROM investigations WHERE id = ?"
            )?;

            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(Investigation {
                    id: InvestigationId::from_str(&row.get::<_, String>(0)?).unwrap(),
                    name: row.get(1)?,
                    description: row.get(2)?,
                    status: InvestigationStatus::from_str(&row.get::<_, String>(3)?).unwrap(),
                    created_at: Timestamp::from_rfc3339(&row.get::<_, String>(4)?).unwrap(),
                    updated_at: Timestamp::from_rfc3339(&row.get::<_, String>(5)?).unwrap(),
                    archived_at: row.get::<_, Option<String>>(6)?.map(|s| Timestamp::from_rfc3339(&s).unwrap()),
                    schema_version: SchemaVersion::parse(&row.get::<_, String>(7)?).unwrap(),
                    metadata: serde_json::from_str(&row.get::<_, String>(8)?).unwrap(),
                })
            }).optional()?;

            Ok(result)
        })
    }

    /// Update an investigation.
    pub fn update(&self, investigation: Investigation) -> Result<Investigation> {
        let updated = Investigation { updated_at: Timestamp::now(), ..investigation };

        self.db.with_connection(|conn| {
            let rows = conn.execute(
                "UPDATE investigations SET name = ?, description = ?, status = ?, updated_at = ?, archived_at = ?, metadata = ?
                 WHERE id = ?",
                params![
                    updated.name,
                    updated.description,
                    updated.status.as_str(),
                    updated.updated_at.to_rfc3339(),
                    updated.archived_at.map(|t| t.to_rfc3339()),
                    updated.metadata.to_string(),
                    updated.id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("investigation not found: {}", updated.id)));
            }

            Ok(updated)
        })
    }

    /// Archive an investigation.
    pub fn archive(&self, id: &InvestigationId) -> Result<Investigation> {
        let now = Timestamp::now();
        self.db.with_connection(|conn| {
            let rows = conn.execute(
                "UPDATE investigations SET status = ?, updated_at = ?, archived_at = ? WHERE id = ?",
                params![
                    InvestigationStatus::Archived.as_str(),
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                    id.to_string(),
                ],
            )?;

            if rows == 0 {
                return Err(Error::not_found(format!("investigation not found: {}", id)));
            }

            // Fetch the updated investigation within the same connection
            let mut stmt = conn.prepare(
                "SELECT id, name, description, status, created_at, updated_at, archived_at, schema_version, metadata
                 FROM investigations WHERE id = ?"
            )?;
            let result = stmt.query_row(params![id.to_string()], |row| {
                Ok(Investigation {
                    id: InvestigationId::from_str(&row.get::<_, String>(0)?).unwrap(),
                    name: row.get(1)?,
                    description: row.get(2)?,
                    status: InvestigationStatus::from_str(&row.get::<_, String>(3)?).unwrap(),
                    created_at: Timestamp::from_rfc3339(&row.get::<_, String>(4)?).unwrap(),
                    updated_at: Timestamp::from_rfc3339(&row.get::<_, String>(5)?).unwrap(),
                    archived_at: row.get::<_, Option<String>>(6)?.map(|s| Timestamp::from_rfc3339(&s).unwrap()),
                    schema_version: SchemaVersion::parse(&row.get::<_, String>(7)?).unwrap(),
                    metadata: serde_json::from_str(&row.get::<_, String>(8)?).unwrap(),
                })
            })?;

            Ok(result)
        })
    }

    /// Delete an investigation (soft delete by default).
    pub fn delete(&self, id: &InvestigationId, hard: bool) -> Result<()> {
        if hard {
            self.db.with_connection(|conn| {
                let rows = conn
                    .execute("DELETE FROM investigations WHERE id = ?", params![id.to_string()])?;
                if rows == 0 {
                    return Err(Error::not_found(format!("investigation not found: {}", id)));
                }
                Ok(())
            })
        } else {
            self.archive(id).map(|_| ())
        }
    }

    /// List investigations with pagination and filtering.
    pub fn list(
        &self,
        filter: InvestigationFilter,
        pagination: Pagination,
        sort_by: Option<&str>,
        sort_order: SortOrder,
    ) -> Result<PaginatedResult<Investigation>> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(status) = filter.status {
                where_clauses.push("status = ?");
                params.push(Box::new(status.as_str().to_string()));
            }

            if let Some(name) = filter.name_contains {
                where_clauses.push("name LIKE ?");
                params.push(Box::new(format!("%{}%", name)));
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
            let count_sql = format!("SELECT COUNT(*) FROM investigations {}", where_clause);
            let total: usize = {
                let mut stmt = conn.prepare(&count_sql)?;
                stmt.query_row(params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| row.get::<_, i64>(0).map(|v| v as usize))?
            };

            // Get paginated results
            let data_sql = format!(
                "SELECT id, name, description, status, created_at, updated_at, archived_at, schema_version, metadata
                 FROM investigations {} ORDER BY {} {} LIMIT ? OFFSET ?",
                where_clause, sort_column, order
            );

            let mut data_params = params;
            data_params.push(Box::new(pagination.limit as i64));
            data_params.push(Box::new(pagination.offset as i64));

            let mut stmt = conn.prepare(&data_sql)?;
            let rows = stmt.query_map(data_params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(), |row| {
                Ok(Investigation {
                    id: InvestigationId::from_str(&row.get::<_, String>(0)?).unwrap(),
                    name: row.get(1)?,
                    description: row.get(2)?,
                    status: InvestigationStatus::from_str(&row.get::<_, String>(3)?).unwrap(),
                    created_at: Timestamp::from_rfc3339(&row.get::<_, String>(4)?).unwrap(),
                    updated_at: Timestamp::from_rfc3339(&row.get::<_, String>(5)?).unwrap(),
                    archived_at: row.get::<_, Option<String>>(6)?.map(|s| Timestamp::from_rfc3339(&s).unwrap()),
                    schema_version: SchemaVersion::parse(&row.get::<_, String>(7)?).unwrap(),
                    metadata: serde_json::from_str(&row.get::<_, String>(8)?).unwrap(),
                })
            })?;

            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }

            Ok(PaginatedResult::new(items, total, pagination.offset, pagination.limit))
        })
    }

    /// Count investigations matching filter.
    pub fn count(&self, filter: InvestigationFilter) -> Result<usize> {
        self.db.with_connection(|conn| {
            let mut where_clauses = Vec::new();
            let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(status) = filter.status {
                where_clauses.push("status = ?");
                params.push(Box::new(status.as_str().to_string()));
            }

            if let Some(name) = filter.name_contains {
                where_clauses.push("name LIKE ?");
                params.push(Box::new(format!("%{}%", name)));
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

            let count_sql = format!("SELECT COUNT(*) FROM investigations {}", where_clause);
            let mut stmt = conn.prepare(&count_sql)?;
            let total: usize = stmt.query_row(
                params.iter().map(|p| p.as_ref()).collect::<Vec<_>>().as_slice(),
                |row| row.get::<_, i64>(0).map(|v| v as usize),
            )?;
            Ok(total)
        })
    }

    /// Check if an investigation exists.
    pub fn exists(&self, id: &InvestigationId) -> Result<bool> {
        self.db.with_connection(|conn| {
            let count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM investigations WHERE id = ?",
                params![id.to_string()],
                |row| row.get(0),
            )?;
            Ok(count > 0)
        })
    }

    /// Get all investigation IDs.
    pub fn all_ids(&self) -> Result<Vec<InvestigationId>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare("SELECT id FROM investigations")?;
            let rows = stmt.query_map([], |row| {
                let id_str: String = row.get(0)?;
                Ok(InvestigationId::from_str(&id_str).unwrap())
            })?;

            let mut ids = Vec::new();
            for row in rows {
                ids.push(row?);
            }
            Ok(ids)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use crate::database::Database;
    use crate::repositories::RepositoryAccess;
    use mcore::types::identifiers::InvestigationId;
    use tempfile::TempDir;

    fn setup_db() -> Database {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        Database::open(config).unwrap()
    }

    #[test]
    fn test_create_investigation() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder()
            .name("Test Investigation")
            .description("A test investigation")
            .build()
            .unwrap();

        let created = repo.create(inv.clone()).unwrap();
        assert_eq!(created.name, "Test Investigation");
        assert_eq!(created.description, Some("A test investigation".to_string()));
        assert_eq!(created.status, InvestigationStatus::Active);
    }

    #[test]
    fn test_get_investigation() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder().name("Test Investigation").build().unwrap();
        let id = inv.id;

        repo.create(inv).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.id, id);
        assert_eq!(fetched.name, "Test Investigation");
    }

    #[test]
    fn test_get_nonexistent() {
        let db = setup_db();
        let repo = db.investigations();

        let id = InvestigationId::new();
        let result = repo.get(&id).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_update_investigation() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder().name("Original Name").build().unwrap();
        let id = inv.id;

        repo.create(inv).unwrap();

        let mut updated = repo.get(&id).unwrap().unwrap();
        updated.name = "Updated Name".to_string();
        updated.description = Some("Updated description".to_string());

        let result = repo.update(updated.clone()).unwrap();
        assert_eq!(result.name, "Updated Name");
        assert_eq!(result.description, Some("Updated description".to_string()));
        assert!(result.updated_at > updated.updated_at);
    }

    #[test]
    fn test_archive_investigation() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder().name("To Archive").build().unwrap();
        let id = inv.id;

        repo.create(inv).unwrap();

        let archived = repo.archive(&id).unwrap();
        assert_eq!(archived.status, InvestigationStatus::Archived);
        assert!(archived.archived_at.is_some());
    }

    #[test]
    fn test_soft_delete() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder().name("To Delete").build().unwrap();
        let id = inv.id;

        repo.create(inv).unwrap();

        repo.delete(&id, false).unwrap();

        let fetched = repo.get(&id).unwrap().unwrap();
        assert_eq!(fetched.status, InvestigationStatus::Archived);
    }

    #[test]
    fn test_hard_delete() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder().name("To Hard Delete").build().unwrap();
        let id = inv.id;

        repo.create(inv).unwrap();

        repo.delete(&id, true).unwrap();

        let fetched = repo.get(&id).unwrap();
        assert!(fetched.is_none());
    }

    #[test]
    fn test_list_investigations() {
        let db = setup_db();
        let repo = db.investigations();

        for i in 0..5 {
            let inv =
                Investigation::builder().name(format!("Investigation {}", i)).build().unwrap();
            repo.create(inv).unwrap();
        }

        let result = repo
            .list(InvestigationFilter::default(), Pagination::new(0, 10), None, SortOrder::Desc)
            .unwrap();

        assert_eq!(result.items.len(), 5);
        assert_eq!(result.total, 5);
    }

    #[test]
    fn test_list_with_filter() {
        let db = setup_db();
        let repo = db.investigations();

        for i in 0..3 {
            let inv = Investigation::builder()
                .name(format!("Active {}", i))
                .status(InvestigationStatus::Active)
                .build()
                .unwrap();
            repo.create(inv).unwrap();
        }

        for i in 0..2 {
            let inv = Investigation::builder()
                .name(format!("Archived {}", i))
                .status(InvestigationStatus::Archived)
                .build()
                .unwrap();
            repo.create(inv).unwrap();
        }

        let result = repo
            .list(
                InvestigationFilter::default().status(InvestigationStatus::Active),
                Pagination::new(0, 10),
                None,
                SortOrder::Desc,
            )
            .unwrap();

        assert_eq!(result.items.len(), 3);
        assert_eq!(result.total, 3);
    }

    #[test]
    fn test_pagination() {
        let db = setup_db();
        let repo = db.investigations();

        for i in 0..15 {
            let inv = Investigation::builder().name(format!("Inv {}", i)).build().unwrap();
            repo.create(inv).unwrap();
        }

        let page1 = repo
            .list(InvestigationFilter::default(), Pagination::new(0, 5), None, SortOrder::Desc)
            .unwrap();

        assert_eq!(page1.items.len(), 5);
        assert!(page1.has_more());

        let page2 = repo
            .list(InvestigationFilter::default(), Pagination::new(5, 5), None, SortOrder::Desc)
            .unwrap();

        assert_eq!(page2.items.len(), 5);
        assert!(page2.has_more());

        let page3 = repo
            .list(InvestigationFilter::default(), Pagination::new(10, 5), None, SortOrder::Desc)
            .unwrap();

        assert_eq!(page3.items.len(), 5);
        assert!(!page3.has_more());
    }

    #[test]
    fn test_exists() {
        let db = setup_db();
        let repo = db.investigations();

        let inv = Investigation::builder().name("Exists Test").build().unwrap();
        let id = inv.id;

        assert!(!repo.exists(&id).unwrap());

        repo.create(inv).unwrap();

        assert!(repo.exists(&id).unwrap());
    }

    #[test]
    fn test_count() {
        let db = setup_db();
        let repo = db.investigations();

        assert_eq!(repo.count(InvestigationFilter::default()).unwrap(), 0);

        for i in 0..3 {
            let inv = Investigation::builder().name(format!("Inv {}", i)).build().unwrap();
            repo.create(inv).unwrap();
        }

        assert_eq!(repo.count(InvestigationFilter::default()).unwrap(), 3);
    }
}
