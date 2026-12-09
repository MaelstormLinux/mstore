//! Backup restore functionality.

use crate::config::{BackupConfig, StoreConfig};
use crate::database::Database;
use crate::error::{Error, Result};
use crate::evidence::EvidenceManager;
use crate::repositories::{RepositoryAccess, investigations};
use mcore::types::identifiers::{InvestigationId, SourceId};
use std::path::Path;
use std::fs;
use std::str::FromStr;

/// Restore investigation from a directory.
pub fn restore_investigation(
    db: &Database,
    evidence_manager: Option<&EvidenceManager>,
    input_dir: &Path,
    overwrite: bool,
) -> Result<InvestigationId> {
    // Read investigation metadata
    let inv_json = fs::read_to_string(input_dir.join("investigation.json"))?;
    let investigation: investigations::Investigation = serde_json::from_str(&inv_json)?;

    // Check if exists
    if !overwrite && db.investigations().exists(&investigation.id)? {
        return Err(Error::backup(format!("investigation {} already exists", investigation.id)));
    }

    // Restore investigation
    if overwrite {
        // Delete existing and recreate
        db.investigations().delete(&investigation.id, true)?;
        db.investigations().create(investigation.clone())?;
    } else {
        db.investigations().create(investigation.clone())?;
    }

    // Restore sources
    if input_dir.join("sources.json").exists() {
        let sources_json = fs::read_to_string(input_dir.join("sources.json"))?;
        let sources: Vec<mcore::provenance::source::Source> = serde_json::from_str(&sources_json)?;
        
        for source in sources {
            if !overwrite && db.sources().exists(&source.id)? {
                continue;
            }
            db.sources().create(source)?;
        }
    }

    // Restore entities
    if input_dir.join("entities.json").exists() {
        let entities_json = fs::read_to_string(input_dir.join("entities.json"))?;
        let entities: Vec<mcore::intelligence::entity::Entity> = serde_json::from_str(&entities_json)?;
        
        for entity in entities {
            if !overwrite && db.entities().exists(&entity.id)? {
                continue;
            }
            db.entities().create_in_investigation(&investigation.id, entity)?;
        }
    }

    // Restore observations
    if input_dir.join("observations.json").exists() {
        let observations_json = fs::read_to_string(input_dir.join("observations.json"))?;
        let observations: Vec<mcore::intelligence::observation::Observation> = serde_json::from_str(&observations_json)?;
        
        for obs in observations {
            if !overwrite && db.observations().exists(&obs.id)? {
                continue;
            }
            db.observations().create_in_investigation(&investigation.id, obs)?;
        }
    }

    // Restore relationships
    if input_dir.join("relationships.json").exists() {
        let relationships_json = fs::read_to_string(input_dir.join("relationships.json"))?;
        let relationships: Vec<mcore::intelligence::relationship::Relationship> = serde_json::from_str(&relationships_json)?;
        
        for rel in relationships {
            if !overwrite && db.relationships().exists(&rel.id)? {
                continue;
            }
            db.relationships().create_in_investigation(&investigation.id, rel)?;
        }
    }

    // Restore evidence metadata
    if input_dir.join("evidence.json").exists() {
        let evidence_json = fs::read_to_string(input_dir.join("evidence.json"))?;
        let evidence_items: Vec<mcore::evidence::reference::EvidenceReference> = serde_json::from_str(&evidence_json)?;
        
        for evd in evidence_items {
            if !overwrite && db.evidence().exists(&evd.id)? {
                continue;
            }
            db.evidence().create_in_investigation(&investigation.id, evd)?;
        }
    }

    // Restore evidence files
    if input_dir.join("evidence").exists() {
        if let Some(evidence_mgr) = evidence_manager {
            restore_evidence_files(evidence_mgr, input_dir)?;
        }
    }

    Ok(investigation.id)
}

/// Restore all investigations from a directory.
pub fn restore_all_investigations(
    db: &Database,
    evidence_manager: Option<&EvidenceManager>,
    input_dir: &Path,
    overwrite: bool,
) -> Result<Vec<InvestigationId>> {
    let index_path = input_dir.join("index.json");
    
    let inv_ids: Vec<String> = if index_path.exists() {
        let index_json = fs::read_to_string(&index_path)?;
        let index: Vec<serde_json::Value> = serde_json::from_str(&index_json)?;
        index
            .iter()
            .filter_map(|v| v.get("id").and_then(|id| id.as_str()))
            .map(|s| s.to_string())
            .collect()
    } else {
        // Scan for investigation directories
        fs::read_dir(input_dir)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false))
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    };

    let mut restored = Vec::new();
    for inv_id_str in inv_ids {
        let inv_dir = input_dir.join(&inv_id_str);
        if inv_dir.join("investigation.json").exists() {
            let inv_id = InvestigationId::from_str(&inv_id_str)
                .map_err(|e| Error::validation(e.to_string()))?;
            
            restore_investigation(db, evidence_manager, &inv_dir, overwrite)?;
            restored.push(inv_id);
        }
    }

    Ok(restored)
}

/// Restore evidence files.
fn restore_evidence_files(evidence_mgr: &EvidenceManager, input_dir: &Path) -> Result<()> {
    let evidence_dir = input_dir.join("evidence");
    
    for entry in walkdir::WalkDir::new(&evidence_dir) {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            // Copy to evidence storage
            let dest = evidence_mgr.storage().root_path().join(path.strip_prefix(&evidence_dir).unwrap());
            
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            
            fs::copy(path, &dest)?;
        }
    }

    Ok(())
}