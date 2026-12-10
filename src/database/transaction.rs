//! Transaction management for mstore.

use crate::database::connection::DatabaseConnection;
use crate::error::{Error, Result};
use rusqlite::Transaction;

/// Batch operations helper for efficient bulk inserts.
pub struct BatchInserter<'a> {
    tx: &'a Transaction<'a>,
    table: String,
    columns: Vec<String>,
    rows: Vec<Vec<Box<dyn rusqlite::ToSql>>>,
    batch_size: usize,
}

impl<'a> BatchInserter<'a> {
    /// Create a new batch inserter.
    pub fn new(tx: &'a Transaction<'a>, table: &str, columns: Vec<&str>) -> Self {
        Self {
            tx,
            table: table.to_string(),
            columns: columns.iter().map(|s| s.to_string()).collect(),
            rows: Vec::new(),
            batch_size: 1000,
        }
    }

    /// Set the batch size.
    pub fn batch_size(mut self, size: usize) -> Self {
        self.batch_size = size.max(1);
        self
    }

    /// Add a row to the batch.
    pub fn add_row(&mut self, values: Vec<Box<dyn rusqlite::ToSql>>) -> Result<()> {
        if values.len() != self.columns.len() {
            return Err(Error::validation(format!(
                "expected {} values, got {}",
                self.columns.len(),
                values.len()
            )));
        }
        self.rows.push(values);

        if self.rows.len() >= self.batch_size {
            self.flush()?;
        }

        Ok(())
    }

    /// Flush pending rows to the database.
    pub fn flush(&mut self) -> Result<()> {
        if self.rows.is_empty() {
            return Ok(());
        }

        let placeholders = self.columns.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            self.table,
            self.columns.join(", "),
            placeholders
        );

        let mut stmt = self.tx.prepare(&sql)?;
        for row in self.rows.drain(..) {
            let params: Vec<&dyn rusqlite::ToSql> = row.iter().map(|v| v.as_ref()).collect();
            stmt.execute(params.as_slice())?;
        }
        Ok(())
    }

    /// Finish and flush any remaining rows.
    pub fn finish(mut self) -> Result<()> {
        self.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::StoreConfig;
    use crate::database::connection::DatabaseConnection;
    use tempfile::TempDir;

    #[test]
    fn test_transaction_commit() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let db = DatabaseConnection::open(config).unwrap();

        let result = db.transaction(|tx| {
            tx.execute(
                "INSERT INTO investigations (id, name, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?)",
                ("tx-test-1", "Transaction Test", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", "0.1.0")
            )?;
            Ok(())
        });
        assert!(result.is_ok());
    }

    #[test]
    fn test_transaction_rollback() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let db = DatabaseConnection::open(config).unwrap();

        let result = db.transaction(|tx| {
            tx.execute(
                "INSERT INTO investigations (id, name, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?)",
                ("tx-test-2", "Will Rollback", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", "0.1.0")
            )?;
            Err::<(), Error>(Error::transaction("intentional rollback"))
        });
        assert!(result.is_err());

        // Verify rollback worked
        let count: i64 = db
            .read_transaction(|tx| {
                tx.query_row(
                    "SELECT COUNT(*) FROM investigations WHERE id = ?",
                    ["tx-test-2"],
                    |row| row.get(0),
                )
                .map_err(Error::from)
            })
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_read_transaction() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let db = DatabaseConnection::open(config).unwrap();

        let count: i64 = db
            .read_transaction(|tx| {
                tx.query_row("SELECT COUNT(*) FROM investigations", [], |row| row.get(0))
                    .map_err(Error::from)
            })
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_batch_inserter() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let db = DatabaseConnection::open(config).unwrap();

        db.transaction(|tx| {
            let mut inserter = BatchInserter::new(
                tx,
                "sources",
                vec![
                    "id",
                    "source_type",
                    "name",
                    "reliability",
                    "created_at",
                    "updated_at",
                    "schema_version",
                ],
            );

            for i in 0..10 {
                let id = format!("src-test-{}", i);
                inserter.add_row(vec![
                    Box::new(id),
                    Box::new("web".to_string()),
                    Box::new(format!("Source {}", i)),
                    Box::new("unknown".to_string()),
                    Box::new("2024-01-01T00:00:00Z"),
                    Box::new("2024-01-01T00:00:00Z"),
                    Box::new("0.1.0"),
                ])?;
            }

            inserter.finish()
        })
        .unwrap();

        // Verify all inserted
        let count: i64 = db
            .read_transaction(|tx| {
                tx.query_row("SELECT COUNT(*) FROM sources WHERE id LIKE 'src-test-%'", [], |row| {
                    row.get(0)
                })
                .map_err(Error::from)
            })
            .unwrap();
        assert_eq!(count, 10);
    }
}
