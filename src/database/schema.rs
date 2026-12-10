//! Database schema definitions for mstore.

use crate::error::{Error, Result};
use rusqlite::Connection;

/// Current schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Minimum compatible schema version.
pub const MIN_COMPATIBLE_VERSION: u32 = 1;

/// Schema version table name.
pub const SCHEMA_VERSION_TABLE: &str = "schema_version";

/// Get all table names in order of dependency.
pub fn table_names() -> Vec<&'static str> {
    vec![
        SCHEMA_VERSION_TABLE,
        "investigations",
        "sources",
        "entities",
        "relationships",
        "observations",
        "evidence",
        "collections",
    ]
}

/// Initialize the database schema.
pub fn initialize_schema(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction()?;

    // Schema version table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS schema_version (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL DEFAULT (datetime('now')),
            description TEXT
        )",
        [],
    )?;

    // Investigations table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS investigations (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT,
            status TEXT NOT NULL DEFAULT 'active',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            archived_at TEXT,
            schema_version TEXT NOT NULL,
            metadata TEXT DEFAULT '{}'
        )",
        [],
    )?;

    // Sources table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS sources (
            id TEXT PRIMARY KEY,
            source_type TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT,
            url TEXT,
            reliability TEXT NOT NULL DEFAULT 'unknown',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            schema_version TEXT NOT NULL,
            custom_type TEXT,
            metadata TEXT DEFAULT '{}'
        )",
        [],
    )?;

    // Entities table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS entities (
            id TEXT PRIMARY KEY,
            investigation_id TEXT NOT NULL,
            entity_type TEXT NOT NULL,
            name TEXT NOT NULL,
            description TEXT,
            source_ids TEXT NOT NULL DEFAULT '[]',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            schema_version TEXT NOT NULL,
            custom_type TEXT,
            attributes TEXT DEFAULT '{}',
            FOREIGN KEY (investigation_id) REFERENCES investigations(id) ON DELETE CASCADE
        )",
        [],
    )?;

    // Relationships table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS relationships (
            id TEXT PRIMARY KEY,
            investigation_id TEXT NOT NULL,
            relationship_type TEXT NOT NULL,
            source_entity_id TEXT NOT NULL,
            target_entity_id TEXT NOT NULL,
            description TEXT,
            observation_ids TEXT NOT NULL DEFAULT '[]',
            source_ids TEXT NOT NULL DEFAULT '[]',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            schema_version TEXT NOT NULL,
            custom_type TEXT,
            attributes TEXT DEFAULT '{}',
            FOREIGN KEY (investigation_id) REFERENCES investigations(id) ON DELETE CASCADE,
            FOREIGN KEY (source_entity_id) REFERENCES entities(id) ON DELETE CASCADE,
            FOREIGN KEY (target_entity_id) REFERENCES entities(id) ON DELETE CASCADE
        )",
        [],
    )?;

    // Observations table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS observations (
            id TEXT PRIMARY KEY,
            investigation_id TEXT NOT NULL,
            observation_type TEXT NOT NULL,
            subject_entity_id TEXT NOT NULL,
            observed_value TEXT NOT NULL,
            description TEXT,
            source_id TEXT NOT NULL,
            collected_at TEXT NOT NULL,
            confidence TEXT,
            schema_version TEXT NOT NULL,
            custom_type TEXT,
            attributes TEXT DEFAULT '{}',
            FOREIGN KEY (investigation_id) REFERENCES investigations(id) ON DELETE CASCADE,
            FOREIGN KEY (subject_entity_id) REFERENCES entities(id) ON DELETE CASCADE,
            FOREIGN KEY (source_id) REFERENCES sources(id) ON DELETE CASCADE
        )",
        [],
    )?;

    // Evidence table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS evidence (
            id TEXT PRIMARY KEY,
            investigation_id TEXT NOT NULL,
            evidence_type TEXT NOT NULL,
            original_filename TEXT NOT NULL,
            media_type TEXT,
            size_bytes INTEGER NOT NULL,
            integrity_hash TEXT NOT NULL,
            hash_algorithm TEXT NOT NULL DEFAULT 'sha256',
            collected_at TEXT NOT NULL,
            source_id TEXT NOT NULL,
            description TEXT,
            storage_path TEXT,
            schema_version TEXT NOT NULL,
            custom_type TEXT,
            attributes TEXT DEFAULT '{}',
            FOREIGN KEY (investigation_id) REFERENCES investigations(id) ON DELETE CASCADE,
            FOREIGN KEY (source_id) REFERENCES sources(id) ON DELETE CASCADE
        )",
        [],
    )?;

    // Collections table
    tx.execute(
        "CREATE TABLE IF NOT EXISTS collections (
            id TEXT PRIMARY KEY,
            investigation_id TEXT NOT NULL,
            method TEXT NOT NULL,
            source_id TEXT NOT NULL,
            collector TEXT,
            collector_version TEXT,
            collected_at TEXT NOT NULL,
            duration_ms INTEGER,
            success INTEGER NOT NULL DEFAULT 1,
            error TEXT,
            schema_version TEXT NOT NULL,
            custom_type TEXT,
            parameters TEXT DEFAULT '{}',
            attributes TEXT DEFAULT '{}',
            FOREIGN KEY (investigation_id) REFERENCES investigations(id) ON DELETE CASCADE,
            FOREIGN KEY (source_id) REFERENCES sources(id) ON DELETE CASCADE
        )",
        [],
    )?;

    // Create indexes
    create_indexes(&tx)?;

    // Insert initial schema version
    tx.execute(
        "INSERT OR REPLACE INTO schema_version (version, description) VALUES (?, ?)",
        (SCHEMA_VERSION, "Initial schema"),
    )?;

    tx.commit()?;
    Ok(())
}

/// Create database indexes for performance.
fn create_indexes(conn: &Connection) -> Result<()> {
    let indexes = vec![
        // Investigations
        "CREATE INDEX IF NOT EXISTS idx_investigations_status ON investigations(status)",
        "CREATE INDEX IF NOT EXISTS idx_investigations_created_at ON investigations(created_at)",
        "CREATE INDEX IF NOT EXISTS idx_investigations_updated_at ON investigations(updated_at)",
        // Sources
        "CREATE INDEX IF NOT EXISTS idx_sources_source_type ON sources(source_type)",
        "CREATE INDEX IF NOT EXISTS idx_sources_reliability ON sources(reliability)",
        // Entities
        "CREATE INDEX IF NOT EXISTS idx_entities_investigation_id ON entities(investigation_id)",
        "CREATE INDEX IF NOT EXISTS idx_entities_entity_type ON entities(entity_type)",
        "CREATE INDEX IF NOT EXISTS idx_entities_name ON entities(name)",
        "CREATE INDEX IF NOT EXISTS idx_entities_created_at ON entities(created_at)",
        // Relationships
        "CREATE INDEX IF NOT EXISTS idx_relationships_investigation_id ON relationships(investigation_id)",
        "CREATE INDEX IF NOT EXISTS idx_relationships_source_entity ON relationships(source_entity_id)",
        "CREATE INDEX IF NOT EXISTS idx_relationships_target_entity ON relationships(target_entity_id)",
        "CREATE INDEX IF NOT EXISTS idx_relationships_type ON relationships(relationship_type)",
        // Observations
        "CREATE INDEX IF NOT EXISTS idx_observations_investigation_id ON observations(investigation_id)",
        "CREATE INDEX IF NOT EXISTS idx_observations_subject_entity ON observations(subject_entity_id)",
        "CREATE INDEX IF NOT EXISTS idx_observations_source_id ON observations(source_id)",
        "CREATE INDEX IF NOT EXISTS idx_observations_type ON observations(observation_type)",
        "CREATE INDEX IF NOT EXISTS idx_observations_collected_at ON observations(collected_at)",
        // Evidence
        "CREATE INDEX IF NOT EXISTS idx_evidence_investigation_id ON evidence(investigation_id)",
        "CREATE INDEX IF NOT EXISTS idx_evidence_source_id ON evidence(source_id)",
        "CREATE INDEX IF NOT EXISTS idx_evidence_type ON evidence(evidence_type)",
        "CREATE INDEX IF NOT EXISTS idx_evidence_integrity_hash ON evidence(integrity_hash)",
        "CREATE INDEX IF NOT EXISTS idx_evidence_collected_at ON evidence(collected_at)",
        // Collections
        "CREATE INDEX IF NOT EXISTS idx_collections_investigation_id ON collections(investigation_id)",
        "CREATE INDEX IF NOT EXISTS idx_collections_source_id ON collections(source_id)",
        "CREATE INDEX IF NOT EXISTS idx_collections_method ON collections(method)",
        "CREATE INDEX IF NOT EXISTS idx_collections_collected_at ON collections(collected_at)",
    ];

    for index_sql in indexes {
        conn.execute(index_sql, [])?;
    }

    Ok(())
}

/// Get the current schema version from the database.
pub fn get_schema_version(conn: &Connection) -> Result<u32> {
    let version: Option<u32> = conn.query_row(
        "SELECT version FROM schema_version ORDER BY version DESC LIMIT 1",
        [],
        |row| row.get(0),
    )?;

    Ok(version.unwrap_or(0))
}

/// Set the schema version in the database.
pub fn set_schema_version(conn: &Connection, version: u32, description: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO schema_version (version, description) VALUES (?, ?)",
        (version, description),
    )?;
    Ok(())
}

/// Check if the database schema is compatible with the current version.
pub fn check_schema_compatibility(conn: &Connection) -> Result<bool> {
    let version = get_schema_version(conn)?;
    Ok(version >= MIN_COMPATIBLE_VERSION && version <= SCHEMA_VERSION)
}

/// Run database integrity check.
pub fn integrity_check(conn: &Connection) -> Result<Vec<String>> {
    let mut results = Vec::new();
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;

    for row in rows {
        results.push(row?);
    }

    Ok(results)
}

/// Run database quick check (faster but less thorough).
pub fn quick_check(conn: &Connection) -> Result<Vec<String>> {
    let mut results = Vec::new();
    let mut stmt = conn.prepare("PRAGMA quick_check")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;

    for row in rows {
        results.push(row?);
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use tempfile::TempDir;

    #[test]
    fn test_initialize_schema() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mut conn = rusqlite::Connection::open(&db_path).unwrap();

        let result = initialize_schema(&mut conn);
        assert!(result.is_ok());

        // Verify tables exist
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<String>>>()
            .unwrap();

        assert!(tables.contains(&"investigations".to_string()));
        assert!(tables.contains(&"sources".to_string()));
        assert!(tables.contains(&"entities".to_string()));
        assert!(tables.contains(&"relationships".to_string()));
        assert!(tables.contains(&"observations".to_string()));
        assert!(tables.contains(&"evidence".to_string()));
        assert!(tables.contains(&"collections".to_string()));
        assert!(tables.contains(&"schema_version".to_string()));
    }

    #[test]
    fn test_schema_version() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mut conn = rusqlite::Connection::open(&db_path).unwrap();

        initialize_schema(&mut conn).unwrap();

        let version = get_schema_version(&conn).unwrap();
        assert_eq!(version, SCHEMA_VERSION);

        let compat = check_schema_compatibility(&conn).unwrap();
        assert!(compat);
    }

    #[test]
    fn test_integrity_check() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mut conn = rusqlite::Connection::open(&db_path).unwrap();

        initialize_schema(&mut conn).unwrap();

        let results = integrity_check(&conn).unwrap();
        assert!(!results.is_empty());
        assert_eq!(results[0], "ok");
    }
}
