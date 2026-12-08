//! Database migrations for mstore.

use crate::database::connection::DatabaseConnection;
use crate::database::schema::{get_schema_version, set_schema_version, SCHEMA_VERSION};
use crate::error::{Error, Result};
use rusqlite::Connection;
use std::collections::HashMap;

/// Migration trait for versioned schema changes.
pub trait Migration: Clone {
    /// Get the version this migration upgrades to.
    fn version(&self) -> u32;

    /// Get a description of this migration.
    fn description(&self) -> &str;

    /// Apply the migration.
    fn apply(&self, conn: &Connection) -> Result<()>;

    /// Rollback the migration (optional).
    fn rollback(&self, _conn: &Connection) -> Result<()> {
        Err(Error::migration("rollback not implemented"))
    }
}

/// Migration manager for handling schema upgrades.
#[derive(Clone)]
pub struct MigrationManager {
    migrations: HashMap<u32, Box<dyn Migration>>,
}

impl MigrationManager {
    /// Create a new migration manager.
    pub fn new() -> Self {
        Self {
            migrations: HashMap::new(),
        }
    }

    /// Register a migration.
    pub fn register<M: Migration + 'static>(&mut self, migration: M) {
        self.migrations.insert(migration.version(), Box::new(migration));
    }

    /// Get all registered migration versions.
    pub fn versions(&self) -> Vec<u32> {
        let mut versions: Vec<u32> = self.migrations.keys().copied().collect();
        versions.sort();
        versions
    }

    /// Run pending migrations up to the current schema version.
    pub fn migrate(&self, db: &DatabaseConnection) -> Result<()> {
        let conn = db.with_connection(|c| Ok(c.clone()))?;
        let current_version = get_schema_version(&conn)?;
        let target_version = SCHEMA_VERSION;

        if current_version >= target_version {
            return Ok(());
        }

        let mut versions = self.versions();
        versions.retain(|&v| v > current_version && v <= target_version);

        for version in versions {
            if let Some(migration) = self.migrations.get(&version) {
                db.with_connection(|conn| {
                    let tx = conn.transaction()?;
                    migration.apply(&tx)?;
                    set_schema_version(&tx, version, migration.description())?;
                    tx.commit()?;
                    Ok::<_, Error>(())
                })?;
            }
        }

        Ok(())
    }

    /// Rollback to a specific version.
    pub fn rollback_to(&self, db: &DatabaseConnection, target_version: u32) -> Result<()> {
        let conn = db.with_connection(|c| Ok(c.clone()))?;
        let current_version = get_schema_version(&conn)?;

        if target_version >= current_version {
            return Err(Error::migration("target version must be less than current version"));
        }

        let mut versions: Vec<u32> = self.migrations.keys().copied().collect();
        versions.sort();
        versions.reverse();

        for version in versions {
            if version <= current_version && version > target_version {
                if let Some(migration) = self.migrations.get(&version) {
                    db.with_connection(|conn| {
                        let tx = conn.transaction()?;
                        migration.rollback(&tx)?;
                        set_schema_version(&tx, version - 1, &format!("Rollback {}", migration.description()))?;
                        tx.commit()?;
                        Ok::<_, Error>(())
                    })?;
                }
            }
        }

        Ok(())
    }

    /// Check if migrations are needed.
    pub fn needs_migration(&self, db: &DatabaseConnection) -> Result<bool> {
        let conn = db.with_connection(|c| Ok(c.clone()))?;
        let current_version = get_schema_version(&conn)?;
        Ok(current_version < SCHEMA_VERSION)
    }
}

impl Clone for MigrationManager {
    fn clone(&self) -> Self {
        Self {
            migrations: self.migrations.iter().map(|(k, v)| (*k, v.clone())).collect(),
        }
    }
}

impl Default for MigrationManager {
    fn default() -> Self {
        let mut manager = Self::new();

        // Register migrations here as they are created
        // manager.register(Migration001::new());

        manager
    }
}

/// Example migration structure for future use.
#[derive(Clone)]
pub struct MigrationTemplate {
    version: u32,
    description: &'static str,
    up_sql: &'static str,
    down_sql: Option<&'static str>,
}

impl MigrationTemplate {
    /// Create a new migration template.
    pub fn new(version: u32, description: &'static str, up_sql: &'static str, down_sql: Option<&'static str>) -> Self {
        Self {
            version,
            description,
            up_sql,
            down_sql,
        }
    }
}

impl Migration for MigrationTemplate {
    fn version(&self) -> u32 {
        self.version
    }

    fn description(&self) -> &str {
        self.description
    }

    fn apply(&self, conn: &Connection) -> Result<()> {
        conn.execute_batch(self.up_sql)?;
        Ok(())
    }

    fn rollback(&self, conn: &Connection) -> Result<()> {
        if let Some(down_sql) = self.down_sql {
            conn.execute_batch(down_sql)?;
            Ok(())
        } else {
            Err(Error::migration("rollback not implemented for this migration"))
        }
    }
}

/// Migration to add full-text search support.
#[derive(Clone)]
pub struct MigrationAddFts;

impl Migration for MigrationAddFts {
    fn version(&self) -> u32 {
        2
    }

    fn description(&self) -> &str {
        "Add full-text search tables"
    }

    fn apply(&self, conn: &Connection) -> Result<()> {
        // Create FTS virtual table for investigations
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS investigations_fts USING fts5(
                id UNINDEXED,
                name,
                description,
                metadata,
                tokenize='porter'
            )",
        )?;

        // Create triggers to keep FTS in sync
        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS investigations_fts_insert AFTER INSERT ON investigations BEGIN
                INSERT INTO investigations_fts (id, name, description, metadata)
                VALUES (new.id, new.name, new.description, new.metadata);
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS investigations_fts_update AFTER UPDATE ON investigations BEGIN
                UPDATE investigations_fts SET name=new.name, description=new.description, metadata=new.metadata WHERE id=new.id;
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS investigations_fts_delete AFTER DELETE ON investigations BEGIN
                DELETE FROM investigations_fts WHERE id=old.id;
            END",
        )?;

        // Create FTS for entities
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS entities_fts USING fts5(
                id UNINDEXED,
                investigation_id UNINDEXED,
                name,
                description,
                attributes,
                tokenize='porter'
            )",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS entities_fts_insert AFTER INSERT ON entities BEGIN
                INSERT INTO entities_fts (id, investigation_id, name, description, attributes)
                VALUES (new.id, new.investigation_id, new.name, new.description, new.attributes);
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS entities_fts_update AFTER UPDATE ON entities BEGIN
                UPDATE entities_fts SET name=new.name, description=new.description, attributes=new.attributes WHERE id=new.id;
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS entities_fts_delete AFTER DELETE ON entities BEGIN
                DELETE FROM entities_fts WHERE id=old.id;
            END",
        )?;

        // Create FTS for observations
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS observations_fts USING fts5(
                id UNINDEXED,
                investigation_id UNINDEXED,
                subject_entity_id UNINDEXED,
                observed_value,
                description,
                tokenize='porter'
            )",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS observations_fts_insert AFTER INSERT ON observations BEGIN
                INSERT INTO observations_fts (id, investigation_id, subject_entity_id, observed_value, description)
                VALUES (new.id, new.investigation_id, new.subject_entity_id, new.observed_value, new.description);
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS observations_fts_update AFTER UPDATE ON observations BEGIN
                UPDATE observations_fts SET observed_value=new.observed_value, description=new.description WHERE id=new.id;
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS observations_fts_delete AFTER DELETE ON observations BEGIN
                DELETE FROM observations_fts WHERE id=old.id;
            END",
        )?;

        // Create FTS for evidence
        conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS evidence_fts USING fts5(
                id UNINDEXED,
                investigation_id UNINDEXED,
                original_filename,
                description,
                attributes,
                tokenize='porter'
            )",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS evidence_fts_insert AFTER INSERT ON evidence BEGIN
                INSERT INTO evidence_fts (id, investigation_id, original_filename, description, attributes)
                VALUES (new.id, new.investigation_id, new.original_filename, new.description, new.attributes);
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS evidence_fts_update AFTER UPDATE ON evidence BEGIN
                UPDATE evidence_fts SET original_filename=new.original_filename, description=new.description, attributes=new.attributes WHERE id=new.id;
            END",
        )?;

        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS evidence_fts_delete AFTER DELETE ON evidence BEGIN
                DELETE FROM evidence_fts WHERE id=old.id;
            END",
        )?;

        Ok(())
    }

    fn rollback(&self, conn: &Connection) -> Result<()> {
        conn.execute_batch("DROP TABLE IF EXISTS investigations_fts")?;
        conn.execute_batch("DROP TABLE IF EXISTS entities_fts")?;
        conn.execute_batch("DROP TABLE IF EXISTS observations_fts")?;
        conn.execute_batch("DROP TABLE IF EXISTS evidence_fts")?;
        Ok(())
    }
}

/// Migration to add audit log table.
#[derive(Clone)]
pub struct MigrationAddAuditLog;

impl Migration for MigrationAddAuditLog {
    fn version(&self) -> u32 {
        3
    }

    fn description(&self) -> &str {
        "Add audit log table"
    }

    fn apply(&self, conn: &Connection) -> Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL DEFAULT (datetime('now')),
                operation TEXT NOT NULL,
                table_name TEXT NOT NULL,
                record_id TEXT NOT NULL,
                old_data TEXT,
                new_data TEXT,
                user TEXT
            )",
        )?;

        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_audit_log_timestamp ON audit_log(timestamp)",
        )?;
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_audit_log_table_record ON audit_log(table_name, record_id)",
        )?;

        Ok(())
    }

    fn rollback(&self, conn: &Connection) -> Result<()> {
        conn.execute_batch("DROP TABLE IF EXISTS audit_log")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use crate::database::connection::DatabaseConnection;
    use tempfile::TempDir;

    #[test]
    fn test_migration_manager() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let db = DatabaseConnection::open(config).unwrap();
        let manager = MigrationManager::new();

        // No migrations registered, should not need migration
        let needs = manager.needs_migration(&db).unwrap();
        assert!(!needs);
    }

    #[test]
    fn test_migration_template() {
        let migration = MigrationTemplate::new(
            999,
            "Test migration",
            "CREATE TABLE test (id INTEGER PRIMARY KEY)",
            Some("DROP TABLE test"),
        );

        assert_eq!(migration.version(), 999);
        assert_eq!(migration.description(), "Test migration");
    }

    #[test]
    fn test_migration_add_fts() {
        let migration = MigrationAddFts;
        assert_eq!(migration.version(), 2);
        assert_eq!(migration.description(), "Add full-text search tables");
    }

    #[test]
    fn test_migration_add_audit_log() {
        let migration = MigrationAddAuditLog;
        assert_eq!(migration.version(), 3);
        assert_eq!(migration.description(), "Add audit log table");
    }
}