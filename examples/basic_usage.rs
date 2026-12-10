//! Basic usage example for mstore.

use mcore::{
    intelligence::{
        attribute::{Attribute, AttributeValue},
        entity::{Entity, EntityBuilder, EntityType},
        observation::{Observation, ObservationBuilder, ObservationType},
        relationship::{Relationship, RelationshipBuilder, RelationshipType},
    },
    provenance::source::{Source, SourceBuilder, SourceReliability, SourceType},
    types::identifiers::{EntityId, InvestigationId, SourceId},
};
use mstore::{Store, StoreConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Create store configuration
    let config = StoreConfig::default();

    // Open the store
    let store = Store::open(config)?;

    println!("Store opened successfully!");

    // Create an investigation
    let investigation = mstore::repositories::investigations::Investigation::builder()
        .name("Example Investigation")
        .description("An example investigation for demonstration")
        .build()?;

    let investigation_id = investigation.id;
    store.investigations().create(investigation)?;

    println!("Created investigation: {}", investigation_id);

    // Create a source
    let source = Source::builder()
        .source_type(SourceType::Web)
        .name("Example Source")
        .url_str("https://example.org")?
        .reliability(SourceReliability::High)
        .build()?;

    let source_id = source.id;
    store.sources().create(source)?;

    println!("Created source: {}", source_id);

    // Create an entity
    let entity = Entity::builder()
        .entity_type(EntityType::Domain)
        .name("example.org")
        .description("Example domain")
        .source(source_id)
        .attribute(Attribute::new(
            "registrar",
            AttributeValue::String("Example Registrar".to_string()),
        ))
        .attribute(Attribute::new("created_date", AttributeValue::String("2020-01-01".to_string())))
        .build()?;

    let entity_id = entity.id;
    store.entities().create_in_investigation(&investigation_id, entity)?;

    println!("Created entity: {}", entity_id);

    // Create an observation
    let observation = Observation::builder()
        .observation_type(ObservationType::DnsResolution)
        .subject_entity_id(entity_id)
        .observed_value(serde_json::json!({
            "ip": "192.0.2.1",
            "record_type": "A",
            "ttl": 3600
        }))?
        .source_id(source_id)
        .description("DNS A record for example.org")
        .build()?;

    let observation_id = observation.id;
    store.observations().create_in_investigation(&investigation_id, observation)?;

    println!("Created observation: {}", observation_id);

    // Create another entity for relationship
    let ip_entity = Entity::builder()
        .entity_type(EntityType::IpAddress)
        .name("192.0.2.1")
        .source(source_id)
        .build()?;

    let ip_entity_id = ip_entity.id;
    store.entities().create_in_investigation(&investigation_id, ip_entity)?;

    // Create a relationship
    let relationship = Relationship::builder()
        .relationship_type(RelationshipType::ResolvesTo)
        .source_entity_id(entity_id)
        .target_entity_id(ip_entity_id)
        .observation(observation_id)
        .source(source_id)
        .description("example.org resolves to 192.0.2.1")
        .build()?;

    store.relationships().create_in_investigation(&investigation_id, relationship)?;

    println!("Created relationship");

    // List all entities in the investigation
    let entities = store.entities().by_investigation(&investigation_id, Default::default())?;
    println!("Entities in investigation: {}", entities.total);
    for entity in &entities.items {
        println!("  - {} ({})", entity.name, entity.entity_type);
    }

    // List all observations
    let observations =
        store.observations().by_investigation(&investigation_id, Default::default())?;
    println!("Observations in investigation: {}", observations.total);

    // List all relationships
    let relationships =
        store.relationships().by_investigation(&investigation_id, Default::default())?;
    println!("Relationships in investigation: {}", relationships.total);

    // Search across the investigation
    let engine = store.search();
    let results = engine.search(
        mstore::search::SearchQuery::new()
            .query("example")
            .investigation(investigation_id)
            .limit(10),
    )?;

    println!("Search results for 'example': {}", results.total);
    for result in &results.items {
        println!("  - [{:?}] {} ({})", result.result_type, result.title, result.id);
    }

    // Archive the investigation
    store.investigations().archive(&investigation_id)?;
    println!("Investigation archived");

    println!("\nAll operations completed successfully!");
    Ok(())
}
