//! Maelstorm Storage Engine (mstore) - Dedicated storage and persistence library for the Maelstorm ecosystem.
//!
//! This crate provides the storage layer for all Maelstorm applications, including:
//!
//! - SQLite-based persistence for intelligence data (investigations, entities, relationships, observations, sources)
//! - Filesystem-backed evidence storage with integrity verification
//! - Backup and restoration capabilities
//! - Search and query interfaces
//!
//! # Modules
//!
//! - [`config`] - Configuration for the storage engine
//! - [`database`] - Database connection, schema, migrations, and transactions
//! - [`repositories`] - Repository pattern for data access
//! - [`evidence`] - Evidence storage, hashing, integrity verification, and metadata
//! - [`backup`] - Backup and restoration
//! - [`search`] - Search and query interfaces
//! - [`utilities`] - Validation and utility functions
//! - [`error`] - Error types
//!
//! # Example
//!
//! ```rust,no_run
//! use mstore::{Store, StoreConfig};
//! use mcore::types::identifiers::InvestigationId;
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let config = StoreConfig::default();
//!
//!     let store = Store::open(config)?;
//!
//!     let investigations = store
//!         .investigations()
//!         .list(mstore::repositories::investigations::InvestigationFilter::default(),
//!               mstore::Pagination::default(),
//!               None,
//!               mstore::SortOrder::Desc)?;
//!
//!     println!("Found {} investigations", investigations.total);
//!     Ok(())
//! }
//! ```

#![warn(missing_docs)]
#![warn(clippy::all)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::return_self_not_must_use)]
#![allow(clippy::uninlined_format_args)]
#![allow(clippy::doc_markdown)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::unnecessary_literal_bound)]
#![allow(clippy::if_same_then_else)]
#![allow(clippy::collapsible_if)]
#![allow(clippy::redundant_closure_for_method_calls)]
#![allow(clippy::unused_self)]
#![allow(missing_docs)]

// Ensure doc tests in README.md get run
#[cfg(any(doc, doctest))]
#[doc = include_str!("../README.md")]
mod test_readme {}

pub mod backup;
pub mod config;
pub mod database;
pub mod error;
pub mod evidence;
pub mod repositories;
pub mod search;
pub mod utilities;

pub use config::{BackupConfig, EvidenceConfig, StoreConfig};
pub use database::Database;
pub use error::{Error, Result};
pub use repositories::{
    RepositoryAccess,
    entities::EntityFilter,
    evidence::EvidenceFilter,
    investigations::{
        Investigation, InvestigationFilter, InvestigationStatus, PaginatedResult, Pagination,
        SortOrder,
    },
    observations::ObservationFilter,
    relationships::RelationshipFilter,
    sources::SourceFilter,
};
pub use search::{SearchEngine, SearchQuery, SearchResult, SearchResultType};
pub use utilities::validation::ValidationBuilder;

// Re-export commonly used mcore types
pub use mcore::evidence::{
    integrity::{HashAlgorithm, IntegrityHash, verify_integrity},
    reference::{EvidenceBuilder, EvidenceReference, EvidenceType},
};
pub use mcore::intelligence::{
    attribute::{Attribute, AttributeBuilder, AttributeValue},
    entity::{Entity, EntityBuilder, EntityType},
    observation::{Observation, ObservationBuilder, ObservationType},
    relationship::{Relationship, RelationshipBuilder, RelationshipType},
};
pub use mcore::provenance::{
    collection::{Collection, CollectionBuilder, CollectionMethod},
    confidence::{Confidence, ConfidenceBuilder, ConfidenceLevel},
    source::{Source, SourceBuilder, SourceReliability, SourceType},
};
pub use mcore::types::identifiers::{
    CollectionId, EntityId, EvidenceId, InvestigationId, ObservationId, RelationshipId, SourceId,
};
pub use mcore::types::timestamps::{Timestamp, TimestampRange};
pub use mcore::types::version::{SchemaCompatibility, SchemaVersion, Versioned};

/// Main store interface providing access to all repositories.
pub struct Store {
    database: Database,
    evidence_manager: Option<crate::evidence::EvidenceManager>,
}

impl Store {
    /// Open a new store with the given configuration.
    pub fn open(config: StoreConfig) -> Result<Self> {
        let database = Database::open(config.clone())?;

        let evidence_manager = if config.evidence_path.exists()
            || std::fs::create_dir_all(&config.evidence_path).is_ok()
        {
            Some(crate::evidence::EvidenceManager::new(
                config.evidence_path.clone(),
                config.evidence.clone(),
            )?)
        } else {
            None
        };

        Ok(Self { database, evidence_manager })
    }

    /// Get the underlying database.
    pub fn database(&self) -> &Database {
        &self.database
    }

    /// Get the evidence manager.
    pub fn evidence_manager(&self) -> Option<&crate::evidence::EvidenceManager> {
        self.evidence_manager.as_ref()
    }

    /// Get the investigation repository.
    pub fn investigations(&self) -> crate::repositories::investigations::InvestigationRepository {
        self.database.investigations()
    }

    /// Get the entity repository.
    pub fn entities(&self) -> crate::repositories::entities::EntityRepository {
        self.database.entities()
    }

    /// Get the relationship repository.
    pub fn relationships(&self) -> crate::repositories::relationships::RelationshipRepository {
        self.database.relationships()
    }

    /// Get the observation repository.
    pub fn observations(&self) -> crate::repositories::observations::ObservationRepository {
        self.database.observations()
    }

    /// Get the source repository.
    pub fn sources(&self) -> crate::repositories::sources::SourceRepository {
        self.database.sources()
    }

    /// Get the evidence repository.
    pub fn evidence(&self) -> crate::repositories::evidence::EvidenceRepository {
        self.database.evidence()
    }

    /// Get the search engine.
    pub fn search(&self) -> SearchEngine {
        SearchEngine::new(&self.database)
    }

    /// Create a backup manager.
    pub fn backup_manager(&self) -> crate::backup::BackupManager {
        crate::backup::BackupManager::new(
            self.database.clone(),
            self.evidence_manager.clone(),
            self.database.config().backup.clone(),
        )
    }

    /// Create a restore manager.
    pub fn restore_manager(&self) -> crate::backup::RestoreManager {
        crate::backup::RestoreManager::new(
            self.database.clone(),
            self.evidence_manager.clone(),
            self.database.config().backup.clone(),
        )
    }

    /// Run database integrity check.
    pub fn integrity_check(&self) -> Result<Vec<String>> {
        self.database.integrity_check()
    }

    /// Vacuum the database.
    pub fn vacuum(&self) -> Result<()> {
        self.database.vacuum()
    }

    /// Get database size.
    pub fn database_size(&self) -> Result<u64> {
        self.database.database_size()
    }

    /// Get the store configuration.
    pub fn config(&self) -> &StoreConfig {
        self.database.config()
    }
}

impl Clone for Store {
    fn clone(&self) -> Self {
        Self { database: self.database.clone(), evidence_manager: self.evidence_manager.clone() }
    }
}

    #[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use tempfile::TempDir;

    #[test]
    fn test_store_open() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let store = Store::open(config).unwrap();
        assert!(store.database().connection().database_path().exists());
        assert!(store.evidence_manager().is_some());
    }

    #[test]
    fn test_store_repositories() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let store = Store::open(config).unwrap();

        // Test that all repositories are accessible
        let _inv_repo = store.investigations();
        let _ent_repo = store.entities();
        let _rel_repo = store.relationships();
        let _obs_repo = store.observations();
        let _src_repo = store.sources();
        let _evd_repo = store.evidence();
    }

    #[test]
    fn test_store_search() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let store = Store::open(config).unwrap();
        let _engine = store.search();
    }

    #[test]
    fn test_store_backup_manager() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let store = Store::open(config).unwrap();
        let _backup_mgr = store.backup_manager();
    }

    #[test]
    fn test_store_restore_manager() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let store = Store::open(config).unwrap();
        let _restore_mgr = store.restore_manager();
    }

    #[test]
    fn test_store_clone() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let store = Store::open(config).unwrap();
        let cloned = store.clone();
        assert_eq!(store.config().database_path, cloned.config().database_path);
    }
}
