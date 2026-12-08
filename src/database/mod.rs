//! Database module for mstore.

pub mod connection;
pub mod migrations;
pub mod schema;
pub mod transaction;

use crate::config::StoreConfig;
use crate::database::connection::DatabaseConnection;
use crate::database::migrations::MigrationManager;
use crate::database::transaction::TransactionExt;
use crate::error::{Error, Result};
use crate::repositories::RepositoryAccess;

/// High-level database interface.
#[derive(Clone)]
pub struct Database {
    connection: DatabaseConnection,
    migration_manager: MigrationManager,
}

impl Database {
    /// Open a new database with the given configuration.
    pub fn open(config: StoreConfig) -> Result<Self> {
        let connection = DatabaseConnection::open(config)?;
        let migration_manager = MigrationManager::default();

        // Run pending migrations
        migration_manager.migrate(&connection)?;

        Ok(Self {
            connection,
            migration_manager,
        })
    }

    /// Open a read-only database.
    pub fn open_read_only(config: StoreConfig) -> Result<Self> {
        let connection = DatabaseConnection::open_read_only(config)?;
        let migration_manager = MigrationManager::default();

        Ok(Self {
            connection,
            migration_manager,
        })
    }

    /// Get the underlying database connection.
    pub fn connection(&self) -> &DatabaseConnection {
        &self.connection
    }

    /// Get the migration manager.
    pub fn migrations(&self) -> &MigrationManager {
        &self.migration_manager
    }

    /// Run pending migrations.
    pub fn migrate(&self) -> Result<()> {
        self.migration_manager.migrate(&self.connection)
    }

    /// Check if migrations are needed.
    pub fn needs_migration(&self) -> Result<bool> {
        self.migration_manager.needs_migration(&self.connection)
    }

    /// Execute a function within a transaction.
    pub fn transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&rusqlite::Transaction) -> Result<T>,
    {
        self.connection.transaction(f)
    }

    /// Execute a function within a read-only transaction.
    pub fn read_transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&rusqlite::Transaction) -> Result<T>,
    {
        self.connection.read_transaction(f)
    }

    /// Run database integrity check.
    pub fn integrity_check(&self) -> Result<Vec<String>> {
        self.connection.integrity_check()
    }

    /// Run database quick check.
    pub fn quick_check(&self) -> Result<Vec<String>> {
        self.connection.quick_check()
    }

    /// Vacuum the database.
    pub fn vacuum(&self) -> Result<()> {
        self.connection.vacuum()
    }

    /// Analyze the database.
    pub fn analyze(&self) -> Result<()> {
        self.connection.analyze()
    }

    /// Get database size in bytes.
    pub fn database_size(&self) -> Result<u64> {
        self.connection.database_size()
    }

    /// Get the store configuration.
    pub fn config(&self) -> &StoreConfig {
        self.connection.config()
    }

    /// Get a reference to the underlying connection.
    pub fn with_connection<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&rusqlite::Connection) -> Result<T>,
    {
        self.connection.with_connection(f)
    }

    /// Get a mutable reference to the underlying connection.
    pub fn with_connection_mut<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut rusqlite::Connection) -> Result<T>,
    {
        self.connection.with_connection_mut(f)
    }
}

impl RepositoryAccess for Database {
    fn investigations(&self) -> &crate::repositories::investigations::InvestigationRepository {
        crate::repositories::investigations::InvestigationRepository::new(self)
    }

    fn entities(&self) -> &crate::repositories::entities::EntityRepository {
        crate::repositories::entities::EntityRepository::new(self)
    }

    fn relationships(&self) -> &crate::repositories::relationships::RelationshipRepository {
        crate::repositories::relationships::RelationshipRepository::new(self)
    }

    fn observations(&self) -> &crate::repositories::observations::ObservationRepository {
        crate::repositories::observations::ObservationRepository::new(self)
    }

    fn sources(&self) -> &crate::repositories::sources::SourceRepository {
        crate::repositories::sources::SourceRepository::new(self)
    }

    fn evidence(&self) -> &crate::repositories::evidence::EvidenceRepository {
        crate::repositories::evidence::EvidenceRepository::new(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use tempfile::TempDir;

    #[test]
    fn test_database_open() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let db = Database::open(config).unwrap();
        assert!(db.connection().database_path().exists());
    }

    #[test]
    fn test_database_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let db = Database::open(config).unwrap();

        let result = db.transaction(|tx| {
            tx.execute(
                "INSERT INTO investigations (id, name, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?)",
                ("db-test-1", "Database Test", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", "0.1.0")
            )?;
            Ok(())
        });
        assert!(result.is_ok());
    }
}