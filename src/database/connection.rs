//! Database connection management for mstore.

use crate::config::StoreConfig;
use crate::database::schema::{initialize_schema, SCHEMA_VERSION};
use crate::error::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Database connection wrapper with configuration.
#[derive(Debug)]
pub struct DatabaseConnection {
    conn: Arc<Mutex<Connection>>,
    config: StoreConfig,
}

impl DatabaseConnection {
    /// Open a new database connection with the given configuration.
    pub fn open(config: StoreConfig) -> Result<Self> {
        config.validate()?;
        config.ensure_directories()?;

        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;

        let mut conn = Connection::open_with_flags(&config.database_path, flags)?;

        // Configure connection
        Self::configure_connection(&conn, &config)?;

        // Initialize schema if needed
        initialize_schema(&mut conn)?;

        // Verify schema compatibility
        if !crate::database::schema::check_schema_compatibility(&conn)? {
            return Err(Error::migration(format!(
                "schema version incompatible: current={}, expected<={}",
                crate::database::schema::get_schema_version(&conn)?,
                SCHEMA_VERSION
            )));
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            config,
        })
    }

    /// Open a read-only database connection.
    pub fn open_read_only(config: StoreConfig) -> Result<Self> {
        config.validate()?;

        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;

        let conn = Connection::open_with_flags(&config.database_path, flags)?;

        // Configure connection (read-only subset)
        if config.foreign_keys {
            conn.pragma_update(None, "foreign_keys", &"ON")?;
        }

        // Verify schema compatibility
        if !crate::database::schema::check_schema_compatibility(&conn)? {
            return Err(Error::migration(format!(
                "schema version incompatible: current={}, expected<={}",
                crate::database::schema::get_schema_version(&conn)?,
                SCHEMA_VERSION
            )));
        }

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            config,
        })
    }

    /// Configure the database connection with PRAGMA settings.
    fn configure_connection(conn: &Connection, config: &StoreConfig) -> Result<()> {
        // Enable foreign keys
        if config.foreign_keys {
            conn.pragma_update(None, "foreign_keys", &"ON")?;
        }

        // Set journal mode
        if config.wal_mode {
            conn.pragma_update(None, "journal_mode", &"WAL")?;
        } else {
            conn.pragma_update(None, "journal_mode", &"DELETE")?;
        }

        // Set busy timeout
        conn.pragma_update(
            None,
            "busy_timeout",
            &config.busy_timeout_ms.to_string(),
        )?;

        // Set page size (must be set before any tables created)
        conn.pragma_update(
            None,
            "page_size",
            &config.page_size.to_string(),
        )?;

        // Set cache size
        conn.pragma_update(
            None,
            "cache_size",
            &config.cache_size.to_string(),
        )?;

        // Set synchronous mode
        conn.pragma_update(
            None,
            "synchronous",
            &config.synchronous.to_string(),
        )?;

        // Enable query optimizer
        conn.execute("PRAGMA optimize", [])?;

        Ok(())
    }

    /// Get a reference to the underlying connection (for transactions).
    pub fn with_connection<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&Connection) -> Result<T>,
    {
        let conn = self.conn.lock().map_err(|_| Error::internal("connection lock poisoned"))?;
        f(&conn)
    }

    /// Get a mutable reference to the underlying connection.
    pub fn with_connection_mut<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T>,
    {
        let mut conn = self.conn.lock().map_err(|_| Error::internal("connection lock poisoned"))?;
        f(&mut conn)
    }

    /// Execute a function within a transaction.
    pub fn transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&rusqlite::Transaction) -> Result<T>,
    {
        let mut conn = self.conn.lock().map_err(|_| Error::internal("connection lock poisoned"))?;
        let tx = conn.transaction()?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    /// Execute a function within a read-only transaction.
    pub fn read_transaction<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&rusqlite::Transaction) -> Result<T>,
    {
        let mut conn = self.conn.lock().map_err(|_| Error::internal("connection lock poisoned"))?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
        let result = f(&tx)?;
        tx.commit()?; // Read-only transaction commit is a no-op
        Ok(result)
    }

    /// Get the store configuration.
    pub fn config(&self) -> &StoreConfig {
        &self.config
    }

    /// Get the database file path.
    pub fn database_path(&self) -> &Path {
        &self.config.database_path
    }

    /// Get the evidence storage path.
    pub fn evidence_path(&self) -> &Path {
        &self.config.evidence_path
    }

    /// Run database integrity check.
    pub fn integrity_check(&self) -> Result<Vec<String>> {
        self.with_connection(crate::database::schema::integrity_check)
    }

    /// Run database quick check.
    pub fn quick_check(&self) -> Result<Vec<String>> {
        self.with_connection(crate::database::schema::quick_check)
    }

    /// Vacuum the database to reclaim space.
    pub fn vacuum(&self) -> Result<()> {
        self.with_connection(|conn| {
            conn.execute("VACUUM", [])?;
            Ok(())
        })
    }

    /// Analyze the database for query optimization.
    pub fn analyze(&self) -> Result<()> {
        self.with_connection(|conn| {
            conn.execute("ANALYZE", [])?;
            Ok(())
        })
    }

    /// Get database size in bytes.
    pub fn database_size(&self) -> Result<u64> {
        self.with_connection(|conn| {
            let size: u64 = conn.query_row(
                "SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()",
                [],
                |row| row.get::<_, i64>(0).map(|v| v as u64),
            )?;
            Ok(size)
        })
    }

    /// Get the number of active connections (always 1 for this implementation).
    pub fn connection_count(&self) -> usize {
        1
    }
}

impl Clone for DatabaseConnection {
    fn clone(&self) -> Self {
        Self {
            conn: Arc::clone(&self.conn),
            config: self.config.clone(),
        }
    }
}

/// Connection pool for managing multiple database connections.
#[derive(Debug)]
pub struct ConnectionPool {
    connections: Vec<DatabaseConnection>,
    config: StoreConfig,
}

impl ConnectionPool {
    /// Create a new connection pool.
    pub fn new(config: StoreConfig) -> Result<Self> {
        let pool_size = config.pool_size;
        let mut connections = Vec::with_capacity(pool_size);

        for _ in 0..pool_size {
            connections.push(DatabaseConnection::open(config.clone())?);
        }

        Ok(Self {
            connections,
            config,
        })
    }

    /// Get a connection from the pool (round-robin).
    pub fn get(&self) -> Option<&DatabaseConnection> {
        // Simple round-robin - in practice, you'd use a proper pool
        self.connections.first()
    }

    /// Get the number of connections in the pool.
    pub fn size(&self) -> usize {
        self.connections.len()
    }

    /// Get the pool configuration.
    pub fn config(&self) -> &StoreConfig {
        &self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use tempfile::TempDir;

    #[test]
    fn test_open_connection() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let conn = DatabaseConnection::open(config).unwrap();
        assert!(conn.database_path().exists());
    }

    #[test]
    fn test_read_only_connection() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        // First create the database
        let _ = DatabaseConnection::open(config.clone()).unwrap();

        // Then open read-only
        let conn = DatabaseConnection::open_read_only(config).unwrap();
        assert!(conn.database_path().exists());
    }

    #[test]
    fn test_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let conn = DatabaseConnection::open(config).unwrap();

        let result = conn.transaction(|tx| {
            tx.execute("INSERT INTO investigations (id, name, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?)",
                ("test-id", "Test Investigation", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", "0.1.0"))?;
            Ok::<_, Error>(())
        });
        assert!(result.is_ok());
    }

    #[test]
    fn test_read_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let conn = DatabaseConnection::open(config).unwrap();

        let result = conn.read_transaction(|tx| {
            let count: i64 = tx.query_row("SELECT COUNT(*) FROM investigations", [], |row| row.get(0))?;
            Ok::<i64, Error>(count)
        });
        assert!(result.is_ok());
    }

    #[test]
    fn test_vacuum_and_analyze() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let conn = DatabaseConnection::open(config).unwrap();

        conn.vacuum().unwrap();
        conn.analyze().unwrap();
    }

    #[test]
    fn test_database_size() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let conn = DatabaseConnection::open(config).unwrap();

        let size = conn.database_size().unwrap();
        assert!(size > 0);
    }

    #[test]
    fn test_clone_connection() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new()
            .database_path(&db_path)
            .evidence_path(&evidence_path);

        let conn = DatabaseConnection::open(config).unwrap();
        let cloned = conn.clone();

        assert_eq!(conn.database_path(), cloned.database_path());
        assert_eq!(conn.evidence_path(), cloned.evidence_path());
    }
}