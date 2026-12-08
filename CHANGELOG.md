# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initial release of mstore
- SQLite-based persistence for intelligence data
- Filesystem-backed evidence storage with integrity verification
- Full CRUD operations for investigations, entities, relationships, observations, sources, and evidence
- Transaction support with automatic rollback
- Database migrations with version tracking
- Backup and restoration capabilities
- Search and query engine with filtering and pagination
- Content-addressed evidence storage with SHA-256 hashing
- Path traversal protection and atomic file operations
- Comprehensive test suite
- Repository pattern with strongly-typed interfaces

## [0.1.0] - 2024-12-08

### Added
- Initial implementation of mstore storage engine