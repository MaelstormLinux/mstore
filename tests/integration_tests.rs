//! Integration tests for mstore.

use mstore::{
    config::StoreConfig,
    database::Database,
    repositories::{
        investigations::{Investigation, InvestigationFilter, InvestigationStatus},
        entities::{Entity, EntityFilter, EntityRepository},
        relationships::{Relationship, RelationshipFilter, RelationshipRepository},
        observations::{Observation, ObservationFilter, ObservationRepository},
        sources::{Source, SourceFilter, SourceRepository},
        evidence::{EvidenceReference, EvidenceFilter, EvidenceRepository},
    },
    search::{SearchEngine, SearchQuery, SearchResultType},
    utilities::validation::ValidationBuilder,
};
use mcore::{
    intelligence::{
        attribute::{Attribute, AttributeValue},
        entity::{Entity, EntityBuilder, EntityType},
        relationship::{Relationship, RelationshipBuilder, RelationshipType},
        observation::{Observation, ObservationBuilder, ObservationType},
    },
    provenance::source::{Source, SourceBuilder, SourceType, SourceReliability},
    evidence::reference::{EvidenceBuilder, EvidenceReference, EvidenceType},
    evidence::integrity::{HashAlgorithm, IntegrityHash},
    types::identifiers::{EntityId, EvidenceId, InvestigationId, ObservationId, RelationshipId, SourceId},
    types::timestamps::Timestamp,
};
use tempfile::TempDir;

fn setup_store() -> (Database, TempDir) {
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.db");
    let evidence_path = temp_dir.path().join("evidence");

    let config = StoreConfig::new()
        .database_path(&db_path)
        .evidence_path(&evidence_path);

    let db = Database::open(config).unwrap();
    (db, temp_dir)
}

#[test]
fn test_full_investigation_workflow() {
    let (db, _temp_dir) = setup_store();

    // Create investigation
    let inv = Investigation::builder()
        .name("Test Investigation")
        .description("A test investigation")
        .build()
        .unwrap();
    let inv_id = inv.id;

    db.investigations().create(inv).unwrap();

    // Create source
    let source = Source::builder()
        .source_type(SourceType::Web)
        .name("Test Source")
        .url_str("https://example.org")
        .unwrap()
        .reliability(SourceReliability::High)
        .build()
        .unwrap();
    let source_id = source.id;

    db.sources().create(source).unwrap();

    // Create entity
    let entity = Entity::builder()
        .entity_type(EntityType::Domain)
        .name("example.org")
        .source(source_id)
        .attribute(Attribute::new("registrar", AttributeValue::String("Example Registrar".to_string())))
        .build()
        .unwrap();
    let entity_id = entity.id;

    db.entities().create_in_investigation(&inv_id, entity).unwrap();

    // Create observation
    let observation = Observation::builder()
        .observation_type(ObservationType::DnsResolution)
        .subject_entity_id(entity_id)
        .observed_value(serde_json::json!({"ip": "192.0.2.1"}))
        .unwrap()
        .source_id(source_id)
        .build()
        .unwrap();
    let obs_id = observation.id;

    db.observations().create_in_investigation(&inv_id, observation).unwrap();

    // Create relationship
    let target_entity = Entity::builder()
        .entity_type(EntityType::IpAddress)
        .name("192.0.2.1")
        .source(source_id)
        .build()
        .unwrap();
    let target_entity_id = target_entity.id;

    db.entities().create_in_investigation(&inv_id, target_entity).unwrap();

    let relationship = Relationship::builder()
        .relationship_type(RelationshipType::ResolvesTo)
        .source_entity_id(entity_id)
        .target_entity_id(target_entity_id)
        .observation(obs_id)
        .source(source_id)
        .build()
        .unwrap();

    db.relationships().create_in_investigation(&inv_id, relationship).unwrap();

    // Verify all data
    let fetched_inv = db.investigations().get(&inv_id).unwrap().unwrap();
    assert_eq!(fetched_inv.name, "Test Investigation");

    let entities = db.entities().by_investigation(&inv_id, Default::default()).unwrap();
    assert_eq!(entities.items.len(), 2);

    let observations = db.observations().by_investigation(&inv_id, Default::default()).unwrap();
    assert_eq!(observations.items.len(), 1);

    let relationships = db.relationships().by_investigation(&inv_id, Default::default()).unwrap();
    assert_eq!(relationships.items.len(), 1);

    // Test search
    let engine = db.search();
    let results = engine.search(SearchQuery::new()
        .investigation(inv_id)
        .result_types(vec![SearchResultType::Entity])
        .limit(10)
    ).unwrap();
    assert_eq!(results.total, 2);
}

#[test]
fn test_evidence_workflow() {
    let (db, temp_dir) = setup_store();

    let inv_id = InvestigationId::new();
    let source_id = SourceId::new();

    // Create evidence manager
    let evidence_mgr = mstore::evidence::EvidenceManager::new(
        temp_dir.path().join("evidence"),
        mstore::config::EvidenceConfig::default(),
    ).unwrap();

    // Create a test file
    let test_file = temp_dir.path().join("test_evidence.txt");
    std::fs::write(&test_file, b"Evidence content for testing").unwrap();

    // Import evidence
    let evidence = evidence_mgr.import_file(
        &test_file,
        &inv_id,
        EvidenceType::File,
        source_id,
        Some("evidence.txt".to_string()),
        Some("text/plain".to_string()),
        Some("Test evidence file".to_string()),
    ).unwrap();

    // Store in database
    db.evidence().create_in_investigation(&inv_id, evidence.clone()).unwrap();

    // Verify integrity
    assert!(evidence_mgr.verify(&evidence).unwrap());

    // Read evidence content
    let content = evidence_mgr.read_evidence(&evidence).unwrap();
    assert_eq!(content, b"Evidence content for testing");

    // Get metadata
    let metadata = evidence_mgr.metadata(&evidence).unwrap();
    assert_eq!(metadata.size_bytes, 27);
    assert_eq!(metadata.mime_type, Some("text/plain".to_string()));

    // Test deduplication - import same content again
    let evidence2 = evidence_mgr.import_file(
        &test_file,
        &inv_id,
        EvidenceType::File,
        source_id,
        Some("evidence2.txt".to_string()),
        Some("text/plain".to_string()),
        None,
    ).unwrap();

    // Should have same hash
    assert_eq!(evidence.integrity_hash(), evidence2.integrity_hash());
    // But different filename
    assert_ne!(evidence.original_filename(), evidence2.original_filename());
}

#[test]
fn test_pagination_and_filtering() {
    let (db, _temp_dir) = setup_store();

    let inv_id = InvestigationId::new();
    let inv = Investigation::builder()
        .name("Pagination Test")
        .build()
        .unwrap();
    db.investigations().create(inv).unwrap();

    let source_id = SourceId::new();
    let source = Source::builder()
        .source_type(SourceType::Web)
        .name("Source")
        .url_str("https://example.org")
        .unwrap()
        .build()
        .unwrap();
    db.sources().create(source).unwrap();

    // Create multiple entities
    for i in 0..20 {
        let entity = Entity::builder()
            .entity_type(if i % 2 == 0 { EntityType::Domain } else { EntityType::IpAddress })
            .name(format!("entity{}.org", i))
            .source(source_id)
            .build()
            .unwrap();
        db.entities().create_in_investigation(&inv_id, entity).unwrap();
    }

    // Test pagination
    let page1 = db.entities().by_investigation(&inv_id, mstore::repositories::Pagination::new(0, 5)).unwrap();
    assert_eq!(page1.items.len(), 5);
    assert!(page1.has_more());

    let page2 = db.entities().by_investigation(&inv_id, mstore::repositories::Pagination::new(5, 5)).unwrap();
    assert_eq!(page2.items.len(), 5);
    assert!(page2.has_more());

    let page3 = db.entities().by_investigation(&inv_id, mstore::repositories::Pagination::new(10, 5)).unwrap();
    assert_eq!(page3.items.len(), 5);
    assert!(page3.has_more());

    let page4 = db.entities().by_investigation(&inv_id, mstore::repositories::Pagination::new(15, 5)).unwrap();
    assert_eq!(page4.items.len(), 5);
    assert!(!page4.has_more());

    // Test filtering by type
    let domains = db.entities().by_type(&inv_id, EntityType::Domain, mstore::repositories::Pagination::new(0, 100)).unwrap();
    assert_eq!(domains.items.len(), 10);

    let ips = db.entities().by_type(&inv_id, EntityType::IpAddress, mstore::repositories::Pagination::new(0, 100)).unwrap();
    assert_eq!(ips.items.len(), 10);

    // Test investigation filtering
    let active_filter = InvestigationFilter::default().status(InvestigationStatus::Active);
    let archived_filter = InvestigationFilter::default().status(InvestigationStatus::Archived);

    let active = db.investigations().list(active_filter, Default::default(), None, mstore::repositories::SortOrder::Desc).unwrap();
    assert_eq!(active.total, 1);

    let archived = db.investigations().list(archived_filter, Default::default(), None, mstore::repositories::SortOrder::Desc).unwrap();
    assert_eq!(archived.total, 0);
}

#[test]
fn test_transactions() {
    let (db, _temp_dir) = setup_store();

    let inv_id = InvestigationId::new();

    // Successful transaction
    db.with_transaction(|tx| {
        let inv = Investigation::builder()
            .name("Transaction Test")
            .build()
            .unwrap();
        // We can't directly use repositories in transaction, but we can use raw SQL
        tx.execute(
            "INSERT INTO investigations (id, name, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?)",
            rusqlite::params![inv.id.to_string(), inv.name, inv.created_at.to_rfc3339(), inv.updated_at.to_rfc3339(), "0.1.0"]
        )?;
        Ok(())
    }).unwrap();

    let fetched = db.investigations().get(&inv_id).unwrap();
    assert!(fetched.is_some());

    // Failed transaction (rollback)
    let result = db.with_transaction(|tx| {
        tx.execute(
            "INSERT INTO investigations (id, name, created_at, updated_at, schema_version) VALUES (?, ?, ?, ?, ?)",
            rusqlite::params!["inv_rollback", "Will Rollback", "2024-01-01T00:00:00Z", "2024-01-01T00:00:00Z", "0.1.0"]
        )?;
        Err::<_, mstore::Error>(mstore::Error::transaction("intentional rollback"))
    });

    assert!(result.is_err());

    // Verify rollback worked
    let count: i64 = db.read_transaction(|tx| {
        tx.query_row("SELECT COUNT(*) FROM investigations WHERE id = ?", ["inv_rollback"], |row| row.get(0))
    }).unwrap();
    assert_eq!(count, 0);
}

#[test]
fn test_backup_and_restore() {
    let (db, temp_dir) = setup_store();

    // Create some test data
    let inv = Investigation::builder()
        .name("Backup Test")
        .build()
        .unwrap();
    let inv_id = inv.id;
    db.investigations().create(inv).unwrap();

    let source = Source::builder()
        .source_type(SourceType::Web)
        .name("Backup Source")
        .url_str("https://backup.example.org")
        .unwrap()
        .build()
        .unwrap();
    db.sources().create(source).unwrap();

    // Create backup
    let backup_dir = temp_dir.path().join("backup");
    let backup_mgr = mstore::backup::BackupManager::new(
        db.clone(),
        None,
        mstore::config::BackupConfig::default(),
    );

    let manifest = backup_mgr.backup_to_directory(&backup_dir).unwrap();

    assert_eq!(manifest.investigations.len(), 1);
    assert_eq!(manifest.investigations[0].name, "Backup Test");

    // Create a new database for restore
    let restore_db_path = temp_dir.path().join("restore.db");
    let restore_evidence_path = temp_dir.path().join("restore_evidence");
    let restore_config = StoreConfig::new()
        .database_path(&restore_db_path)
        .evidence_path(&restore_evidence_path);

    let restore_db = Database::open(restore_config).unwrap();

    // Restore
    let restore_mgr = mstore::backup::RestoreManager::new(
        restore_db.clone(),
        None,
        mstore::config::BackupConfig::default(),
    );

    let restored_manifest = restore_mgr.restore_from_directory(&backup_dir, false).unwrap();

    assert_eq!(restored_manifest.investigations.len(), 1);

    // Verify restored data
    let restored_inv = restore_db.investigations().get(&inv_id).unwrap().unwrap();
    assert_eq!(restored_inv.name, "Backup Test");
}

#[test]
fn test_validation_builder() {
    let result = ValidationBuilder::new()
        .check(true, "valid")
        .check(false, "invalid check")
        .check_with(&"test", |s| if s.len() > 10 { Some("too long".to_string()) } else { None })
        .build();

    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(err.contains("invalid check"));
    assert!(err.contains("too long"));
}

#[test]
fn test_concurrent_access() {
    use std::sync::Arc;
    use std::thread;

    let (db, _temp_dir) = setup_store();
    let db = Arc::new(db);

    let mut handles = vec![];

    // Spawn multiple threads doing reads and writes
    for i in 0..10 {
        let db_clone = Arc::clone(&db);
        let handle = thread::spawn(move || {
            let inv_id = InvestigationId::new();
            let inv = Investigation::builder()
                .name(format!("Concurrent Test {}", i))
                .build()
                .unwrap();
            db_clone.investigations().create(inv).unwrap();

            // Read back
            let fetched = db_clone.investigations().get(&inv_id).unwrap();
            assert!(fetched.is_some());
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    // Verify all investigations were created
    let all = db.investigations().list(InvestigationFilter::default(), mstore::repositories::Pagination::new(0, 100), None, mstore::repositories::SortOrder::Desc).unwrap();
    assert_eq!(all.total, 10);
}

#[test]
fn test_database_integrity() {
    let (db, _temp_dir) = setup_store();

    // Run integrity check
    let results = db.integrity_check().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0], "ok");

    // Run quick check
    let results = db.quick_check().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0], "ok");
}

#[test]
fn test_vacuum_and_analyze() {
    let (db, _temp_dir) = setup_store();

    db.vacuum().unwrap();
    db.analyze().unwrap();
}