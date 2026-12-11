# Maelstorm Storage Engine (mstore)

[![Crates.io](https://img.shields.io/crates/v/mstore.svg)](https://crates.io/crates/mstore)
[![Documentation](https://docs.rs/mstore/badge.svg)](https://docs.rs/mstore)
[![License](https://img.shields.io/crates/l/mstore.svg)](https://github.com/MaelstormLinux/mstore/blob/main/LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.75%2B-blue.svg)](https://www.rust-lang.org)
[![CI](https://github.com/MaelstormLinux/mstore/actions/workflows/ci.yml/badge.svg)](https://github.com/MaelstormLinux/mstore/actions/workflows/ci.yml)

**mstore** is the dedicated storage and persistence library for the Maelstorm ecosystem. It provides a reliable, modular, and extensible persistence layer for all Maelstorm applications including `mcore`, `mint`, `dart`, `echo`, `tide`, `sift`, `vera`, and `osir`.

## Features

- **SQLite-based persistence** - Robust relational storage for intelligence data
- **Filesystem-backed evidence storage** - Content-addressed storage with SHA-256 integrity verification
- **Full CRUD operations** - Create, read, update, delete for all data types
- **Transaction support** - ACID transactions with automatic rollback
- **Database migrations** - Versioned schema with automatic migration
- **Backup and restoration** - Full database and evidence backup with integrity verification
- **Search and query** - Cross-repository search with filtering and pagination
- **Data integrity** - SHA-256 hashing, path traversal protection, atomic file operations
- **Modular architecture** - Clean repository pattern with strongly-typed interfaces

## Architecture

```text
mstore/
├── src/
│   ├── lib.rs                 # Main library entry point
│   ├── error.rs               # Error types
│   ├── config.rs              # Configuration
│   ├── database/              # Database layer
│   │   ├── mod.rs             # Database interface
│   │   ├── connection.rs      # Connection management
│   │   ├── schema.rs          # Schema definitions
│   │   ├── migrations.rs      # Migration system
│   │   └── transaction.rs     # Transaction management
│   ├── repositories/          # Data repositories
│   │   ├── mod.rs             # Repository access trait
│   │   ├── investigations.rs  # Investigation repository
│   │   ├── entities.rs        # Entity repository
│   │   ├── relationships.rs   # Relationship repository
│   │   ├── observations.rs    # Observation repository
│   │   ├── sources.rs         # Source repository
│   │   └── evidence.rs        # Evidence repository
│   ├── evidence/              # Evidence storage
│   │   ├── mod.rs             # Evidence manager
│   │   ├── storage.rs         # Filesystem storage
│   │   ├── hashing.rs         # Hash computation
│   │   ├── integrity.rs       # Integrity verification
│   │   └── metadata.rs        # Metadata extraction
│   ├── backup/                # Backup and restoration
│   │   ├── mod.rs             # Backup/restore managers
│   │   ├── export.rs          # Export functionality
│   │   └── restore.rs         # Restore functionality
│   ├── search/                # Search and query
│   │   ├── mod.rs             # Search engine
│   │   └── query.rs           # Query builder
│   └── utilities/             # Utilities
│       ├── mod.rs             # General utilities
│       └── validation.rs      # Validation helpers
├── migrations/                # SQL migration files
├── tests/                     # Integration tests
├── examples/                  # Usage examples
└── docs/                      # Documentation
```

## Data Model

mstore persists the following intelligence data types from `mcore`:

- **Investigations** - Workspace containers for intelligence work
- **Entities** - Intelligence objects (domains, IPs, people, organizations, etc.)
- **Relationships** - Connections between entities
- **Observations** - Collected information about entities
- **Sources** - Information sources with provenance
- **Evidence** - Files and artifacts with integrity verification
- **Collections** - Metadata about how information was collected

## Quick Start

Add to your `Cargo.toml`:

```toml
[dependencies]
mstore = { path = "../mstore" }
mcore = { path = "../mcore" }
```

Basic usage:

```rust,ignore
use mstore::{Store, StoreConfig};
use mcore::{
    intelligence::{entity::{Entity, EntityBuilder, EntityType}, attribute::AttributeValue},
    provenance::source::{Source, SourceBuilder, SourceType, SourceReliability},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = StoreConfig::default();
    let store = Store::open(config)?;

    // Create investigation
    let investigation = mstore::repositories::investigations::Investigation::builder()
        .name("My Investigation")
        .build()?;

    store.investigations().create(investigation.clone())?;

    // Create source
    let source = Source::builder()
        .source_type(SourceType::Web)
        .name("Example Source")
        .url_str("https://example.org")?
        .reliability(SourceReliability::High)
        .build()?;

    store.sources().create(source.clone())?;

    // Create entity
    let entity = Entity::builder()
        .entity_type(EntityType::Domain)
        .name("example.org")
        .source(source.id)
        .attribute(mcore::intelligence::attribute::Attribute::new("registrar", AttributeValue::String("Example Registrar".to_string())))
        .build()?;

    store.entities().create_in_investigation(&investigation.id, entity)?;

    // Query data
    let entities = store.entities().by_investigation(&investigation.id, Default::default())?;
    println!("Found {} entities", entities.total);

    Ok(())
}
```

## Configuration

```rust,ignore
use mstore::StoreConfig;

let config = StoreConfig::default()
    .database_path("/path/to/mstore.db")
    .evidence_path("/path/to/evidence")
    .wal_mode(true)
    .busy_timeout(std::time::Duration::from_secs(30))
    .pool_size(1);

let store = Store::open(config)?;
```

### StoreConfig Options

| Option | Default | Description |
|--------|---------|-------------|
| `database_path` | `~/.local/share/maelstorm/mstore.db` | SQLite database file path |
| `evidence_path` | `~/.local/share/maelstorm/evidence` | Evidence storage directory |
| `wal_mode` | `true` | Enable WAL mode for better concurrency |
| `busy_timeout_ms` | `30000` | Database busy timeout in milliseconds |
| `pool_size` | `1` | Connection pool size |
| `foreign_keys` | `true` | Enforce foreign key constraints |
| `page_size` | `4096` | SQLite page size |
| `cache_size` | `-32768` | Cache size (negative = KB) |
| `synchronous` | `1` | Synchronous mode (0=OFF, 1=NORMAL, 2=FULL, 3=EXTRA) |

## Evidence Storage

mstore provides content-addressed, filesystem-backed evidence storage:

```rust,ignore
use mstore::evidence::EvidenceManager;
use mcore::evidence::reference::EvidenceType;
use mcore::types::identifiers::{InvestigationId, SourceId};

let evidence_mgr = EvidenceManager::new(evidence_path, EvidenceConfig::default())?;

// Import a file
let evidence = evidence_mgr.import_file(
    std::path::Path::new("/path/to/file.pdf"),
    &investigation_id,
    EvidenceType::Document,
    source_id,
    Some("report.pdf".to_string()),
    Some("application/pdf".to_string()),
    Some("Quarterly report".to_string()),
)?;

// Verify integrity
assert!(evidence_mgr.verify(&evidence)?);

// Read content
let content = evidence_mgr.read_evidence(&evidence)?;
```

### EvidenceConfig Options

| Option | Default | Description |
|--------|---------|-------------|
| `content_addressed` | `true` | Use content-addressed (hash-based) paths |
| `max_inline_size` | `1MB` | Maximum file size for inline storage |
| `default_hash_algorithm` | `sha256` | Default hash algorithm |
| `verify_on_read` | `true` | Verify integrity when reading |
| `file_permissions` | `0o600` | File permissions (Unix) |

## Backup and Restoration

```rust,ignore
use mstore::backup::{BackupManager, RestoreManager};
use mstore::config::BackupConfig;

// Create backup
let backup_mgr = BackupManager::new(store.database().clone(), store.evidence_manager(), BackupConfig::default());
let manifest = backup_mgr.backup_to_directory(std::path::Path::new("/backups/2024-01-15"))?;

// Or create compressed archive
let manifest = backup_mgr.backup_to_archive(std::path::Path::new("/backups/2024-01-15.tar.gz"))?;

// Restore
let restore_mgr = RestoreManager::new(restore_db, evidence_manager, BackupConfig::default());
restore_mgr.restore_from_directory(std::path::Path::new("/backups/2024-01-15"), false)?;

// Or from archive
restore_mgr.restore_from_archive(std::path::Path::new("/backups/2024-01-15.tar.gz"), false)?;
```

## Search and Query

```rust,ignore
use mstore::search::{SearchEngine, SearchQuery, SearchResultType};

let engine = store.search();

// Simple search
let results = engine.search(SearchQuery::new()
    .query("example.org")
    .investigation(investigation_id)
    .limit(20)
)?;

// Advanced search with filters
let results = engine.search(SearchQuery::new()
    .result_types(vec![SearchResultType::Entity, SearchResultType::Observation])
    .entity_types(vec!["domain".to_string()])
    .date_range(TimestampRange::new(
        Timestamp::from_unix(1704067200),
        Timestamp::now()
    )?)
    .has_confidence(true)
    .min_confidence(0.7)
    .limit(50)
)?;

// Quick search across all types
let results = engine.quick_search("malware", Some(investigation_id), 10)?;
```

## Database Migrations

mstore includes a migration system for schema evolution:

```rust,ignore
use mstore::database::migrations::{MigrationManager, MigrationAddFts, MigrationAddAuditLog};

let manager = MigrationManager::new()
    .register(MigrationAddFts)
    .register(MigrationAddAuditLog);

// Run pending migrations
manager.migrate(&database)?;
```

## Testing

Run the test suite:

```bash
cargo test --all-features
```

Run with specific test:

```bash
cargo test test_full_investigation_workflow -- --nocapture
```

## Code Quality

```bash
# Format code
cargo fmt --all --check

# Lint
cargo clippy --all-targets --all-features

# Build docs
cargo doc --no-deps
```

## License

Licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

## Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

See [CONTRIBUTING.md](CONTRIBUTING.md) for details.