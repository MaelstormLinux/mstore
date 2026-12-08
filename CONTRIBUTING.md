# Contributing to mstore

Thank you for your interest in contributing to mstore! This document provides guidelines for contributing to the project.

## Code of Conduct

This project adheres to the [Maemstorm Code of Conduct](CODE_OF_CONDUCT.md). By participating, you are expected to uphold this code.

## Getting Started

1. Fork the repository
2. Clone your fork: `git clone https://github.com/your-username/mstore.git`
3. Create a branch: `git checkout -b feature/your-feature-name`
4. Make your changes
5. Run tests: `cargo test --all-features`
6. Run linting: `cargo clippy --all-targets --all-features`
7. Format code: `cargo fmt --all --check`
8. Submit a pull request

## Development Setup

### Prerequisites

- Rust 1.75 or later
- cargo

### Building

```bash
cargo build --all-features
```

### Testing

```bash
cargo test --all-features
```

### Linting

```bash
cargo clippy --all-targets --all-features
```

### Formatting

```bash
cargo fmt --all --check
```

## Pull Request Guidelines

1. **Keep changes focused** - Each PR should address a single concern
2. **Write tests** - New features must include tests
3. **Update documentation** - Update README, doc comments, and CHANGELOG as needed
4. **Follow code style** - Run `cargo fmt` and `cargo clippy` before submitting
5. **Write clear commit messages** - Use conventional commit format

### Commit Message Format

```
<type>(<scope>): <subject>

<body>

<footer>
```

Types: `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`

Example:
```
feat(evidence): add content-addressed storage

Implement content-addressed storage for evidence files using SHA-256 hashing.
Files are stored in a sharded directory structure based on their hash.

Closes #123
```

## Code Style

- Follow Rust standard style (enforced by `rustfmt`)
- Use `clippy` lints (enforced by `cargo clippy`)
- Prefer explicit types over inference in public APIs
- Document all public items with doc comments
- Use `Result` for fallible operations
- Avoid `unwrap()` and `expect()` in production code

## Architecture Guidelines

- Keep modules focused and loosely coupled
- Use the repository pattern for data access
- Prefer composition over inheritance
- Keep business logic out of repositories
- Use transactions for multi-step operations
- Validate input at boundaries

## Testing Guidelines

- Write unit tests for individual functions
- Write integration tests for workflows
- Use `tempfile` for filesystem tests
- Mock external dependencies
- Test error paths as well as success paths
- Aim for high coverage but prioritize meaningful tests

## Documentation

- Update README.md for user-facing changes
- Update CHANGELOG.md for all changes
- Document public APIs with rustdoc comments
- Include examples in doc comments where helpful

## Reporting Issues

When reporting issues, please include:

1. Clear description of the problem
2. Steps to reproduce
3. Expected vs actual behavior
4. Environment details (OS, Rust version, etc.)
5. Relevant logs or error messages

## Security

If you discover a security vulnerability, please report it privately to security@maelstorm.org rather than opening a public issue.

## License

By contributing, you agree that your contributions will be licensed under the MIT OR Apache-2.0 license.