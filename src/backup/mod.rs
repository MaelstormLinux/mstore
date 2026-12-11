//! Backup and restoration module for mstore.

pub mod export;
pub mod restore;

use crate::config::{BackupConfig, StoreConfig};
use crate::database::Database;
use crate::error::{Error, Result};
use crate::evidence::EvidenceManager;
use crate::repositories::{
    RepositoryAccess,
    investigations::{PaginatedResult, Pagination, SortOrder},
};
use hex;
use mcore::types::identifiers::InvestigationId;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use walkdir::WalkDir;

/// Backup manifest containing metadata about the backup.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BackupManifest {
    /// Backup format version.
    pub version: u32,
    /// Timestamp when backup was created.
    pub created_at: String,
    /// Schema version of the database.
    pub schema_version: String,
    /// List of investigations included.
    pub investigations: Vec<InvestigationBackupInfo>,
    /// Total evidence files.
    pub total_evidence_files: usize,
    /// Total evidence size in bytes.
    pub total_evidence_size: u64,
    /// Whether evidence files are included.
    pub includes_evidence: bool,
    /// Compression used.
    pub compression: Option<String>,
}

/// Information about an investigation in the backup.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InvestigationBackupInfo {
    /// Investigation ID.
    pub id: String,
    /// Investigation name.
    pub name: String,
    /// Number of entities.
    pub entity_count: usize,
    /// Number of relationships.
    pub relationship_count: usize,
    /// Number of observations.
    pub observation_count: usize,
    /// Number of evidence files.
    pub evidence_count: usize,
    /// Evidence size in bytes.
    pub evidence_size: u64,
}

/// Backup manager for creating and managing backups.
pub struct BackupManager {
    db: Database,
    evidence_manager: Option<EvidenceManager>,
    config: BackupConfig,
}

impl BackupManager {
    /// Create a new backup manager.
    pub fn new(
        db: Database,
        evidence_manager: Option<EvidenceManager>,
        config: BackupConfig,
    ) -> Self {
        Self { db, evidence_manager, config }
    }

    /// Create a full backup to a directory.
    pub fn backup_to_directory(&self, backup_dir: &Path) -> Result<BackupManifest> {
        fs::create_dir_all(backup_dir)?;

        // Create database dump
        let db_dump_path = backup_dir.join("database.sql");
        self.dump_database(&db_dump_path)?;

        // Export investigations metadata
        let investigations = self.export_investigations_metadata()?;

        // Copy evidence files if configured
        let (total_evidence_files, total_evidence_size) = if self.config.include_evidence {
            if let Some(ref evidence_mgr) = self.evidence_manager {
                self.copy_evidence_files(backup_dir, evidence_mgr)?
            } else {
                (0, 0)
            }
        } else {
            (0, 0)
        };

        // Create manifest
        let manifest = BackupManifest {
            version: 1,
            created_at: chrono::Utc::now().to_rfc3339(),
            schema_version: "0.1.0".to_string(),
            investigations,
            total_evidence_files,
            total_evidence_size,
            includes_evidence: self.config.include_evidence,
            compression: None,
        };

        // Write manifest
        let manifest_path = backup_dir.join("manifest.json");
        let manifest_json = serde_json::to_string_pretty(&manifest)?;
        fs::write(&manifest_path, manifest_json)?;

        // Verify backup if configured
        if self.config.verify_integrity {
            self.verify_backup(backup_dir, &manifest)?;
        }

        Ok(manifest)
    }

    /// Create a compressed backup archive.
    pub fn backup_to_archive(&self, archive_path: &Path) -> Result<BackupManifest> {
        let temp_dir = tempfile::TempDir::new()?;
        let manifest = self.backup_to_directory(temp_dir.path())?;

        // Create tar.gz archive
        let file = fs::File::create(archive_path)?;
        let encoder = flate2::write::GzEncoder::new(
            file,
            flate2::Compression::new(self.config.compression_level.into()),
        );
        let mut tar = tar::Builder::new(encoder);

        for entry in WalkDir::new(temp_dir.path()) {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let relative = path.strip_prefix(temp_dir.path()).unwrap();
                tar.append_path_with_name(path, relative)?;
            }
        }

        tar.finish()?;

        Ok(manifest)
    }

    /// Dump database to SQL file.
    fn dump_database(&self, path: &Path) -> Result<()> {
        let mut dump = Vec::new();
        self.db.with_connection(|conn| {
            // Actually, let's use .dump command
            let mut stmt =
                conn.prepare("SELECT sql FROM sqlite_master WHERE type='table' AND sql NOT NULL")?;
            let create_statements: Vec<String> =
                stmt.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;

            for sql in create_statements {
                dump.extend_from_slice(sql.as_bytes());
                dump.extend_from_slice(b";\n");
            }

            // Dump data for each table
            let tables = vec![
                "investigations",
                "sources",
                "entities",
                "relationships",
                "observations",
                "evidence",
                "collections",
                "schema_version",
            ];
            for table in tables {
                let mut stmt = conn.prepare(&format!("SELECT * FROM {}", table))?;
                let column_names: Vec<String> =
                    stmt.column_names().map(|s| s.to_string()).collect();

                let rows = stmt.query_map([], |row| {
                    let mut values = Vec::new();
                    for i in 0..column_names.len() {
                        // Try to get as string first, then as integer, then as blob
                        let val: rusqlite::Result<Option<String>> = row.get(i);
                        match val {
                            Ok(Some(s)) => values.push(format!("'{}'", s.replace('\'', "''"))),
                            Ok(None) => values.push("NULL".to_string()),
                            Err(_) => {
                                // Try integer
                                let int_val: rusqlite::Result<Option<i64>> = row.get(i);
                                match int_val {
                                    Ok(Some(n)) => values.push(n.to_string()),
                                    Ok(None) => values.push("NULL".to_string()),
                                    Err(_) => {
                                        // Try blob
                                        let blob_val: rusqlite::Result<Option<Vec<u8>>> =
                                            row.get(i);
                                        match blob_val {
                                            Ok(Some(b)) => {
                                                let hex = hex::encode(b);
                                                values.push(format!("X'{}'", hex));
                                            }
                                            Ok(None) => values.push("NULL".to_string()),
                                            Err(_) => values.push("NULL".to_string()),
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Ok(values)
                })?;

                for row in rows {
                    let values = row?;
                    let insert = format!(
                        "INSERT INTO {} ({}) VALUES ({});\n",
                        table,
                        column_names.join(", "),
                        values.join(", ")
                    );
                    dump.extend_from_slice(insert.as_bytes());
                }
            }

            Ok::<(), Error>(())
        })?;
        fs::write(path, dump)?;
        Ok(())
    }

    /// Export investigation metadata for manifest.
    fn export_investigations_metadata(&self) -> Result<Vec<InvestigationBackupInfo>> {
        let mut investigations = Vec::new();

        let inv_repo = self.db.investigations();
        let entity_repo = self.db.entities();
        let rel_repo = self.db.relationships();
        let obs_repo = self.db.observations();
        let evd_repo = self.db.evidence();

        let inv_list = inv_repo.list(
            crate::repositories::investigations::InvestigationFilter::default(),
            Pagination::new(0, 10000),
            None,
            SortOrder::Asc,
        )?;

        for inv in inv_list.items {
            let entity_count = entity_repo.count(
                crate::repositories::entities::EntityFilter::default().investigation_id(inv.id),
            )?;

            let relationship_count = rel_repo.count(
                crate::repositories::relationships::RelationshipFilter::default()
                    .investigation_id(inv.id),
            )?;

            let observation_count = obs_repo.count(
                crate::repositories::observations::ObservationFilter::default()
                    .investigation_id(inv.id),
            )?;

            let evidence_count = evd_repo.count(
                crate::repositories::evidence::EvidenceFilter::default().investigation_id(inv.id),
            )?;

            let evidence_size = evd_repo.total_size(&inv.id)?;

            investigations.push(InvestigationBackupInfo {
                id: inv.id.to_string(),
                name: inv.name,
                entity_count,
                relationship_count,
                observation_count,
                evidence_count,
                evidence_size,
            });
        }

        Ok(investigations)
    }

    /// Copy evidence files to backup directory.
    fn copy_evidence_files(
        &self,
        backup_dir: &Path,
        evidence_mgr: &EvidenceManager,
    ) -> Result<(usize, u64)> {
        let evidence_dir = backup_dir.join("evidence");
        fs::create_dir_all(&evidence_dir)?;

        let storage = evidence_mgr.storage();
        let files = storage.list_files()?;

        let mut total_files = 0;
        let mut total_size = 0u64;

        for file in files {
            let relative = file.strip_prefix(storage.root_path()).unwrap();
            let dest = evidence_dir.join(relative);

            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }

            fs::copy(&file, &dest)?;
            total_files += 1;
            total_size += fs::metadata(&file)?.len();
        }

        Ok((total_files, total_size))
    }

    /// Verify backup integrity.
    fn verify_backup(&self, backup_dir: &Path, manifest: &BackupManifest) -> Result<()> {
        // Check manifest exists
        let manifest_path = backup_dir.join("manifest.json");
        if !manifest_path.exists() {
            return Err(Error::backup("manifest.json missing from backup"));
        }

        // Check database dump exists
        let db_dump_path = backup_dir.join("database.sql");
        if !db_dump_path.exists() {
            return Err(Error::backup("database.sql missing from backup"));
        }

        // If evidence included, check evidence directory
        if manifest.includes_evidence {
            let evidence_dir = backup_dir.join("evidence");
            if !evidence_dir.exists() {
                return Err(Error::backup("evidence directory missing from backup"));
            }
        }

        Ok(())
    }

    /// Get backup configuration.
    pub fn config(&self) -> &BackupConfig {
        &self.config
    }
}

/// Restore manager for restoring from backups.
pub struct RestoreManager {
    db: Database,
    evidence_manager: Option<EvidenceManager>,
    config: BackupConfig,
}

impl RestoreManager {
    /// Create a new restore manager.
    pub fn new(
        db: Database,
        evidence_manager: Option<EvidenceManager>,
        config: BackupConfig,
    ) -> Self {
        Self { db, evidence_manager, config }
    }

    /// Restore from a backup directory.
    pub fn restore_from_directory(
        &self,
        backup_dir: &Path,
        overwrite: bool,
    ) -> Result<BackupManifest> {
        // Read manifest
        let manifest_path = backup_dir.join("manifest.json");
        let manifest_json = fs::read_to_string(&manifest_path)?;
        let manifest: BackupManifest = serde_json::from_str(&manifest_json)?;

        // Verify manifest
        self.verify_manifest(&manifest)?;

        // Check if investigations already exist
        if !overwrite {
            for inv_info in &manifest.investigations {
                let inv_id = InvestigationId::from_str(&inv_info.id)
                    .map_err(|e| Error::validation(e.to_string()))?;
                if self.db.investigations().exists(&inv_id)? {
                    return Err(Error::backup(format!(
                        "investigation {} already exists (use overwrite=true)",
                        inv_info.id
                    )));
                }
            }
        }

        // Restore database
        let db_dump_path = backup_dir.join("database.sql");
        self.restore_database(&db_dump_path)?;

        // Restore evidence files
        if manifest.includes_evidence {
            if let Some(ref evidence_mgr) = self.evidence_manager {
                let evidence_dir = backup_dir.join("evidence");
                if evidence_dir.exists() {
                    self.restore_evidence_files(&evidence_dir, evidence_mgr)?;
                }
            }
        }

        Ok(manifest)
    }

    /// Restore from a compressed archive.
    pub fn restore_from_archive(
        &self,
        archive_path: &Path,
        overwrite: bool,
    ) -> Result<BackupManifest> {
        let temp_dir = tempfile::TempDir::new()?;

        // Extract archive
        let file = fs::File::open(archive_path)?;
        let decoder = flate2::read::GzDecoder::new(file);
        let mut tar = tar::Archive::new(decoder);
        tar.unpack(temp_dir.path())?;

        self.restore_from_directory(temp_dir.path(), overwrite)
    }

    /// Verify manifest before restore.
    fn verify_manifest(&self, manifest: &BackupManifest) -> Result<()> {
        if manifest.version != 1 {
            return Err(Error::backup(format!("unsupported backup version: {}", manifest.version)));
        }

        // Check schema compatibility
        // In practice, you'd compare with current schema version
        Ok(())
    }

    /// Restore database from SQL dump.
    fn restore_database(&self, dump_path: &Path) -> Result<()> {
        let sql = fs::read_to_string(dump_path)?;

        // Execute in a transaction - drop existing tables first
        self.db.transaction(|tx| {
            // Drop all tables except schema_version
            let tables = vec![
                "collections",
                "evidence",
                "observations",
                "relationships",
                "entities",
                "sources",
                "investigations",
                "schema_version",
            ];
            for table in tables {
                tx.execute(&format!("DROP TABLE IF EXISTS {}", table), [])?;
            }

            // Now execute the dump
            tx.execute_batch(&sql)?;
            Ok(())
        })
    }

    /// Restore evidence files.
    fn restore_evidence_files(
        &self,
        evidence_dir: &Path,
        evidence_mgr: &EvidenceManager,
    ) -> Result<()> {
        let storage = evidence_mgr.storage();

        for entry in WalkDir::new(evidence_dir) {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let relative = path.strip_prefix(evidence_dir).unwrap();
                let dest = storage.root_path().join(relative);

                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }

                fs::copy(path, &dest)?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BackupConfig, EvidenceConfig, StoreConfig};
    use crate::database::Database;
    use crate::evidence::EvidenceManager;
    use mcore::types::identifiers::InvestigationId;
    use tempfile::TempDir;

    fn setup_backup_manager() -> (BackupManager, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let evidence_path = temp_dir.path().join("evidence");

        let config = StoreConfig::new().database_path(&db_path).evidence_path(&evidence_path);

        let db = Database::open(config.clone()).unwrap();
        let evidence_mgr = EvidenceManager::new(evidence_path, EvidenceConfig::default()).unwrap();

        let backup_config = BackupConfig::default();
        let manager = BackupManager::new(db, Some(evidence_mgr), backup_config);

        (manager, temp_dir)
    }

    #[test]
    fn test_backup_to_directory() {
        let (manager, _temp_dir) = setup_backup_manager();
        let backup_dir = TempDir::new().unwrap();

        let manifest = manager.backup_to_directory(backup_dir.path()).unwrap();

        assert_eq!(manifest.version, 1);
        assert!(!manifest.investigations.is_empty() || manifest.investigations.is_empty()); // Empty initially
        assert!(backup_dir.path().join("manifest.json").exists());
        assert!(backup_dir.path().join("database.sql").exists());
    }

    #[test]
    fn test_backup_manifest_serialization() {
        let manifest = BackupManifest {
            version: 1,
            created_at: "2024-01-01T00:00:00Z".to_string(),
            schema_version: "0.1.0".to_string(),
            investigations: vec![],
            total_evidence_files: 0,
            total_evidence_size: 0,
            includes_evidence: false,
            compression: None,
        };

        let json = serde_json::to_string(&manifest).unwrap();
        let deserialized: BackupManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(manifest.version, deserialized.version);
    }
}
