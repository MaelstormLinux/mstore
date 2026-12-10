//! Backup export functionality.

use crate::config::{BackupConfig, StoreConfig};
use crate::database::Database;
use crate::error::{Error, Result};
use crate::evidence::EvidenceManager;
use crate::{Pagination, RepositoryAccess, SortOrder};
use mcore::types::identifiers::InvestigationId;
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

/// Export investigation data to a directory.
pub fn export_investigation(
    db: &Database,
    evidence_manager: Option<&EvidenceManager>,
    investigation_id: &InvestigationId,
    output_dir: &Path,
    config: &BackupConfig,
) -> Result<()> {
    fs::create_dir_all(output_dir)?;

    // Export investigation metadata
    let investigation = db.investigations().get(investigation_id)?.ok_or_else(|| {
        Error::not_found(format!("investigation not found: {}", investigation_id))
    })?;

    let inv_json = serde_json::to_string_pretty(&investigation)?;
    fs::write(output_dir.join("investigation.json"), inv_json)?;

    // Export entities
    let entities = db.entities().by_investigation(investigation_id, Pagination::new(0, 10000))?;
    let entities_json = serde_json::to_string_pretty(&entities.items)?;
    fs::write(output_dir.join("entities.json"), entities_json)?;

    // Export relationships
    let relationships =
        db.relationships().by_investigation(investigation_id, Pagination::new(0, 10000))?;
    let relationships_json = serde_json::to_string_pretty(&relationships.items)?;
    fs::write(output_dir.join("relationships.json"), relationships_json)?;

    // Export observations
    let observations =
        db.observations().by_investigation(investigation_id, Pagination::new(0, 10000))?;
    let observations_json = serde_json::to_string_pretty(&observations.items)?;
    fs::write(output_dir.join("observations.json"), observations_json)?;

    // Export evidence metadata
    let evidence = db.evidence().by_investigation(investigation_id, Pagination::new(0, 10000))?;
    let evidence_json = serde_json::to_string_pretty(&evidence.items)?;
    fs::write(output_dir.join("evidence.json"), evidence_json)?;

    // Export sources (referenced by this investigation)
    let source_ids = collect_source_ids(
        &entities.items,
        &relationships.items,
        &observations.items,
        &evidence.items,
    );
    let sources = export_sources(db, &source_ids)?;
    let sources_json = serde_json::to_string_pretty(&sources)?;
    fs::write(output_dir.join("sources.json"), sources_json)?;

    // Export evidence files if configured
    if config.include_evidence {
        if let Some(evidence_mgr) = evidence_manager {
            export_evidence_files(evidence_mgr, &evidence.items, output_dir)?;
        }
    }

    Ok(())
}

/// Export all investigations.
pub fn export_all_investigations(
    db: &Database,
    evidence_manager: Option<&EvidenceManager>,
    output_dir: &Path,
    config: &BackupConfig,
) -> Result<()> {
    fs::create_dir_all(output_dir)?;

    let investigations = db.investigations().list(
        crate::repositories::investigations::InvestigationFilter::default(),
        Pagination::new(0, 10000),
        None,
        SortOrder::Desc,
    )?;

    for inv in &investigations.items {
        let inv_dir = output_dir.join(&inv.id.to_string());
        export_investigation(db, evidence_manager, &inv.id, &inv_dir, config)?;
    }

    // Create index
    let index = investigations
        .items
        .iter()
        .map(|inv| {
            serde_json::json!({
                "id": inv.id.to_string(),
                "name": inv.name,
                "status": inv.status.as_str(),
            })
        })
        .collect::<Vec<_>>();

    let index_json = serde_json::to_string_pretty(&index)?;
    fs::write(output_dir.join("index.json"), index_json)?;

    Ok(())
}

/// Collect source IDs from investigation data.
fn collect_source_ids(
    entities: &[mcore::intelligence::entity::Entity],
    relationships: &[mcore::intelligence::relationship::Relationship],
    observations: &[mcore::intelligence::observation::Observation],
    evidence: &[mcore::evidence::reference::EvidenceReference],
) -> Vec<mcore::types::identifiers::SourceId> {
    let mut source_ids = Vec::new();

    for entity in entities {
        source_ids.extend(entity.source_ids.clone());
    }

    for rel in relationships {
        source_ids.extend(rel.source_ids.clone());
    }

    for obs in observations {
        source_ids.push(obs.source_id);
    }

    for evd in evidence {
        source_ids.push(evd.source_id);
    }

    source_ids.sort();
    source_ids.dedup();
    source_ids
}

/// Export sources by IDs.
fn export_sources(
    db: &Database,
    source_ids: &[mcore::types::identifiers::SourceId],
) -> Result<Vec<mcore::provenance::source::Source>> {
    let mut sources = Vec::new();
    for source_id in source_ids {
        if let Some(source) = db.sources().get(source_id)? {
            sources.push(source);
        }
    }
    Ok(sources)
}

/// Export evidence files.
fn export_evidence_files(
    evidence_mgr: &EvidenceManager,
    evidence_items: &[mcore::evidence::reference::EvidenceReference],
    output_dir: &Path,
) -> Result<()> {
    let evidence_dir = output_dir.join("evidence");
    fs::create_dir_all(&evidence_dir)?;

    for evd in evidence_items {
        if evidence_mgr.file_exists(evd) {
            let src_path = evidence_mgr.get_storage_path(evd)?;
            let dest_name = format!("{}_{}", evd.id.to_string(), evd.original_filename);
            let dest_path = evidence_dir.join(&dest_name);

            fs::copy(&src_path, &dest_path)?;
        }
    }

    Ok(())
}
