//! Search and query module for mstore.

use crate::database::Database;
use crate::error::{Error, Result};
use crate::repositories::RepositoryAccess;
use crate::repositories::investigations::{PaginatedResult, Pagination, SortOrder};
use mcore::types::identifiers::{EntityId, InvestigationId, SourceId};
use mcore::types::timestamps::{Timestamp, TimestampRange};
use serde_json::Value;

/// Search result item.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SearchResult {
    /// Type of the result.
    pub result_type: SearchResultType,
    /// Unique identifier.
    pub id: String,
    /// Primary display text.
    pub title: String,
    /// Secondary display text / snippet.
    pub snippet: Option<String>,
    /// Investigation ID this result belongs to.
    pub investigation_id: String,
    /// Relevance score (0.0 - 1.0).
    pub score: f64,
    /// Additional metadata.
    pub metadata: Value,
}

/// Type of search result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchResultType {
    Investigation,
    Entity,
    Relationship,
    Observation,
    Source,
    Evidence,
}

/// Search query builder.
#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub query: Option<String>,
    pub investigation_id: Option<InvestigationId>,
    pub result_types: Vec<SearchResultType>,
    pub entity_types: Vec<String>,
    pub observation_types: Vec<String>,
    pub evidence_types: Vec<String>,
    pub source_types: Vec<String>,
    pub date_range: Option<TimestampRange>,
    pub source_id: Option<SourceId>,
    pub entity_id: Option<EntityId>,
    pub has_confidence: Option<bool>,
    pub min_confidence: Option<f64>,
    pub limit: usize,
    pub offset: usize,
}

impl SearchQuery {
    /// Create a new search query.
    pub fn new() -> Self {
        Self { limit: 50, offset: 0, ..Default::default() }
    }

    /// Set the search query string.
    pub fn query(mut self, query: impl Into<String>) -> Self {
        self.query = Some(query.into());
        self
    }

    /// Limit to a specific investigation.
    pub fn investigation(mut self, id: InvestigationId) -> Self {
        self.investigation_id = Some(id);
        self
    }

    /// Filter by result types.
    pub fn result_types(mut self, types: Vec<SearchResultType>) -> Self {
        self.result_types = types;
        self
    }

    /// Filter by entity types.
    pub fn entity_types(mut self, types: Vec<String>) -> Self {
        self.entity_types = types;
        self
    }

    /// Filter by observation types.
    pub fn observation_types(mut self, types: Vec<String>) -> Self {
        self.observation_types = types;
        self
    }

    /// Filter by evidence types.
    pub fn evidence_types(mut self, types: Vec<String>) -> Self {
        self.evidence_types = types;
        self
    }

    /// Filter by source types.
    pub fn source_types(mut self, types: Vec<String>) -> Self {
        self.source_types = types;
        self
    }

    /// Filter by date range.
    pub fn date_range(mut self, range: TimestampRange) -> Self {
        self.date_range = Some(range);
        self
    }

    /// Filter by source.
    pub fn source(mut self, id: SourceId) -> Self {
        self.source_id = Some(id);
        self
    }

    /// Filter by entity.
    pub fn entity(mut self, id: EntityId) -> Self {
        self.entity_id = Some(id);
        self
    }

    /// Filter by confidence presence.
    pub fn has_confidence(mut self, has: bool) -> Self {
        self.has_confidence = Some(has);
        self
    }

    /// Filter by minimum confidence.
    pub fn min_confidence(mut self, confidence: f64) -> Self {
        self.min_confidence = Some(confidence);
        self
    }

    /// Set pagination limit.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit.min(1000).max(1);
        self
    }

    /// Set pagination offset.
    pub fn offset(mut self, offset: usize) -> Self {
        self.offset = offset;
        self
    }
}

/// Search engine for cross-repository queries.
pub struct SearchEngine<'a> {
    db: &'a Database,
}

impl<'a> SearchEngine<'a> {
    /// Create a new search engine.
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Execute a search query.
    pub fn search(&self, query: SearchQuery) -> Result<PaginatedResult<SearchResult>> {
        let mut all_results = Vec::new();

        // Search investigations
        if query.result_types.is_empty()
            || query.result_types.contains(&SearchResultType::Investigation)
        {
            all_results.extend(self.search_investigations(&query)?);
        }

        // Search entities
        if query.result_types.is_empty() || query.result_types.contains(&SearchResultType::Entity) {
            all_results.extend(self.search_entities(&query)?);
        }

        // Search relationships
        if query.result_types.is_empty()
            || query.result_types.contains(&SearchResultType::Relationship)
        {
            all_results.extend(self.search_relationships(&query)?);
        }

        // Search observations
        if query.result_types.is_empty()
            || query.result_types.contains(&SearchResultType::Observation)
        {
            all_results.extend(self.search_observations(&query)?);
        }

        // Search sources
        if query.result_types.is_empty() || query.result_types.contains(&SearchResultType::Source) {
            all_results.extend(self.search_sources(&query)?);
        }

        // Search evidence
        if query.result_types.is_empty() || query.result_types.contains(&SearchResultType::Evidence)
        {
            all_results.extend(self.search_evidence(&query)?);
        }

        // Sort by score descending
        all_results
            .sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

        // Apply pagination
        let total = all_results.len();
        let start = query.offset.min(total);
        let end = (query.offset + query.limit).min(total);
        let items = all_results[start..end].to_vec();

        Ok(PaginatedResult::new(items, total, query.offset, query.limit))
    }

    /// Search investigations.
    fn search_investigations(&self, query: &SearchQuery) -> Result<Vec<SearchResult>> {
        let filter = crate::repositories::investigations::InvestigationFilter {
            name_contains: query.query.clone(),
            created_after: query.date_range.as_ref().map(|r| r.start),
            created_before: query.date_range.as_ref().map(|r| r.end),
            ..Default::default()
        };

        let results = self.db.investigations().list(
            filter,
            Pagination::new(0, 1000),
            None,
            SortOrder::Desc,
        )?;
        let mut search_results = Vec::new();

        for inv in results.items {
            let score = if query.query.is_some() { 0.8 } else { 0.5 };
            search_results.push(SearchResult {
                result_type: SearchResultType::Investigation,
                id: inv.id.to_string(),
                title: inv.name,
                snippet: inv.description,
                investigation_id: inv.id.to_string(),
                score,
                metadata: serde_json::json!({
                    "status": inv.status.as_str(),
                    "created_at": inv.created_at.to_rfc3339(),
                }),
            });
        }

        Ok(search_results)
    }

    /// Search entities.
    fn search_entities(&self, query: &SearchQuery) -> Result<Vec<SearchResult>> {
        let filter = crate::repositories::entities::EntityFilter {
            investigation_id: query.investigation_id,
            name_contains: query.query.clone(),
            created_after: query.date_range.as_ref().map(|r| r.start),
            created_before: query.date_range.as_ref().map(|r| r.end),
            ..Default::default()
        };

        let results =
            self.db.entities().list(filter, Pagination::new(0, 1000), None, SortOrder::Desc)?;
        let mut search_results = Vec::new();

        for entity in results.items {
            let score = if query.query.is_some() { 0.9 } else { 0.6 };
            search_results.push(SearchResult {
                result_type: SearchResultType::Entity,
                id: entity.id.to_string(),
                title: entity.name,
                snippet: entity.description,
                investigation_id: entity.id.to_string(), // Would need investigation_id from entity
                score,
                metadata: serde_json::json!({
                    "entity_type": entity.entity_type.to_string(),
                    "created_at": entity.created_at.to_rfc3339(),
                }),
            });
        }

        Ok(search_results)
    }

    /// Search relationships.
    fn search_relationships(&self, query: &SearchQuery) -> Result<Vec<SearchResult>> {
        let filter = crate::repositories::relationships::RelationshipFilter {
            investigation_id: query.investigation_id,
            source_entity_id: query.entity_id,
            target_entity_id: query.entity_id,
            created_after: query.date_range.as_ref().map(|r| r.start),
            created_before: query.date_range.as_ref().map(|r| r.end),
            ..Default::default()
        };

        let results = self.db.relationships().list(
            filter,
            Pagination::new(0, 1000),
            None,
            SortOrder::Desc,
        )?;
        let mut search_results = Vec::new();

        for rel in results.items {
            let score = 0.7;
            search_results.push(SearchResult {
                result_type: SearchResultType::Relationship,
                id: rel.id.to_string(),
                title: format!("{} -> {}", rel.relationship_type.to_string(), rel.target_entity_id),
                snippet: rel.description,
                investigation_id: rel.id.to_string(), // Would need investigation_id
                score,
                metadata: serde_json::json!({
                    "relationship_type": rel.relationship_type.to_string(),
                    "source_entity": rel.source_entity_id.to_string(),
                    "target_entity": rel.target_entity_id.to_string(),
                }),
            });
        }

        Ok(search_results)
    }

    /// Search observations.
    fn search_observations(&self, query: &SearchQuery) -> Result<Vec<SearchResult>> {
        let filter = crate::repositories::observations::ObservationFilter {
            investigation_id: query.investigation_id,
            subject_entity_id: query.entity_id,
            source_id: query.source_id,
            collected_after: query.date_range.as_ref().map(|r| r.start),
            collected_before: query.date_range.as_ref().map(|r| r.end),
            has_confidence: query.has_confidence,
            ..Default::default()
        };

        let results = self.db.observations().list(
            filter,
            Pagination::new(0, 1000),
            Some("collected_at"),
            SortOrder::Desc,
        )?;
        let mut search_results = Vec::new();

        for obs in results.items {
            let score = if query.query.is_some() { 0.85 } else { 0.65 };
            let has_confidence = obs.has_confidence();
            search_results.push(SearchResult {
                result_type: SearchResultType::Observation,
                id: obs.id.to_string(),
                title: obs.observation_type.to_string(),
                snippet: obs.description,
                investigation_id: obs.id.to_string(), // Would need investigation_id
                score,
                metadata: serde_json::json!({
                    "observation_type": obs.observation_type.to_string(),
                    "subject_entity": obs.subject_entity_id.to_string(),
                    "collected_at": obs.collected_at.to_rfc3339(),
                    "has_confidence": has_confidence,
                }),
            });
        }

        Ok(search_results)
    }

    /// Search sources.
    fn search_sources(&self, query: &SearchQuery) -> Result<Vec<SearchResult>> {
        let filter = crate::repositories::sources::SourceFilter {
            name_contains: query.query.clone(),
            created_after: query.date_range.as_ref().map(|r| r.start),
            created_before: query.date_range.as_ref().map(|r| r.end),
            ..Default::default()
        };

        let results =
            self.db.sources().list(filter, Pagination::new(0, 1000), None, SortOrder::Desc)?;
        let mut search_results = Vec::new();

        for source in results.items {
            let score = if query.query.is_some() { 0.75 } else { 0.55 };
            search_results.push(SearchResult {
                result_type: SearchResultType::Source,
                id: source.id.to_string(),
                title: source.name,
                snippet: source.description,
                investigation_id: "".to_string(), // Sources are global
                score,
                metadata: serde_json::json!({
                    "source_type": source.source_type.to_string(),
                    "reliability": source.reliability.to_string(),
                    "url": source.url.map(|u| u.to_string()),
                }),
            });
        }

        Ok(search_results)
    }

    /// Search evidence.
    fn search_evidence(&self, query: &SearchQuery) -> Result<Vec<SearchResult>> {
        let filter = crate::repositories::evidence::EvidenceFilter {
            investigation_id: query.investigation_id,
            source_id: query.source_id,
            filename_contains: query.query.clone(),
            collected_after: query.date_range.as_ref().map(|r| r.start),
            collected_before: query.date_range.as_ref().map(|r| r.end),
            ..Default::default()
        };

        let results = self.db.evidence().list(
            filter,
            Pagination::new(0, 1000),
            Some("collected_at"),
            SortOrder::Desc,
        )?;
        let mut search_results = Vec::new();

        for evd in results.items {
            let score = if query.query.is_some() { 0.8 } else { 0.6 };
            search_results.push(SearchResult {
                result_type: SearchResultType::Evidence,
                id: evd.id.to_string(),
                title: evd.original_filename,
                snippet: evd.description,
                investigation_id: evd.id.to_string(), // Would need investigation_id
                score,
                metadata: serde_json::json!({
                    "evidence_type": evd.evidence_type.to_string(),
                    "size_bytes": evd.size_bytes,
                    "media_type": evd.media_type,
                    "collected_at": evd.collected_at.to_rfc3339(),
                }),
            });
        }

        Ok(search_results)
    }

    /// Quick search across all types.
    pub fn quick_search(
        &self,
        query: &str,
        investigation_id: Option<InvestigationId>,
        limit: usize,
    ) -> Result<Vec<SearchResult>> {
        let search_query = SearchQuery::new()
            .query(query)
            .investigation(investigation_id.unwrap_or_else(InvestigationId::new))
            .limit(limit);

        let results = self.search(search_query)?;
        Ok(results.items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use crate::database::Database;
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
    fn test_search_query_builder() {
        let query = SearchQuery::new().query("test").limit(10).offset(0);

        assert_eq!(query.query, Some("test".to_string()));
        assert_eq!(query.limit, 10);
    }

    #[test]
    fn test_search_engine() {
        let db = setup_db();
        let engine = SearchEngine::new(&db);

        let query = SearchQuery::new().limit(10);
        let results = engine.search(query).unwrap();

        // Empty database should return empty results
        assert_eq!(results.total, 0);
    }

    #[test]
    fn test_structured_query() {
        // Test removed - StructuredQuery moved to query.rs
    }

    #[test]
    fn test_condition_builders() {
        // Test removed - Condition moved to query.rs
    }
}
