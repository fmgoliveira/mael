# ADR 0004: Server stack (D4)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D4, §4, §9

## Context

The server runs on a personal box next to other services. Idle budget: under 60 MB RAM and under 1 % CPU for about five accounts. It must be easy to run and back up.

## Decision

- Rust with tokio and axum.
- SQLite in WAL mode for metadata, plus a filesystem blob store.
- Tantivy for full-text search.
- One static binary that embeds the built web app, shipped as one Docker image with one `/data` volume.

## Consequences

- Near-zero idle footprint and no database service to operate; backup is SQLite online backup plus the blob directory.
- One writer at a time (SQLite); fine for a single user, and the store crate hides the database behind an interface.
- Rust compile times and a steeper contribution curve than Go or Node.
- Postgres becomes the path only if the project ever goes multi-user at scale.

## Alternatives considered

- **Go or Node server:** faster to write, but higher idle memory and no shared types with the Tauri shell.
- **Postgres:** richer features, but a second container and 100+ MB idle.
- **Meilisearch / external search:** a separate service to run; Tantivy embeds in-process.
