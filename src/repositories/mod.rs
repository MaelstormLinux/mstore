//! Repository modules for mstore.

pub mod entities;
pub mod evidence;
pub mod investigations;
pub mod observations;
pub mod relationships;
pub mod sources;

use crate::database::Database;
use crate::error::Result;

/// Trait for repository access through the store.
pub trait RepositoryAccess {
    fn investigations(&self) -> &investigations::InvestigationRepository;
    fn entities(&self) -> &entities::EntityRepository;
    fn relationships(&self) -> &relationships::RelationshipRepository;
    fn observations(&self) -> &observations::ObservationRepository;
    fn sources(&self) -> &sources::SourceRepository;
    fn evidence(&self) -> &evidence::EvidenceRepository;
}

impl RepositoryAccess for Database {
    fn investigations(&self) -> &investigations::InvestigationRepository {
        investigations::InvestigationRepository::new(self)
    }

    fn entities(&self) -> &entities::EntityRepository {
        entities::EntityRepository::new(self)
    }

    fn relationships(&self) -> &relationships::RelationshipRepository {
        relationships::RelationshipRepository::new(self)
    }

    fn observations(&self) -> &observations::ObservationRepository {
        observations::ObservationRepository::new(self)
    }

    fn sources(&self) -> &sources::SourceRepository {
        sources::SourceRepository::new(self)
    }

    fn evidence(&self) -> &evidence::EvidenceRepository {
        evidence::EvidenceRepository::new(self)
    }
}