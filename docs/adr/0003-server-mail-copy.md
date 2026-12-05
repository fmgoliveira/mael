# ADR 0003: What mail the server keeps (D3)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D3, §4.2

## Context

Clients need instant lists, offline reading and fast search, but mailboxes can hold many years and gigabytes of mail.

## Decision

The server stores:

- All message headers and metadata for every synced mailbox.
- Bodies and attachments for the last 12 months.
- Older bodies are fetched from the provider on demand and cached.

Bodies and attachments live in a content-addressed, deduplicated blob store (`blobs/ab/cd/<sha256>`); metadata lives in SQLite.

## Consequences

- Search over headers is complete; body search covers the last 12 months, with provider search as fallback beyond that (ADR 0004 covers Tantivy).
- Disk use is bounded and predictable; the window can become a setting later.
- Opening an old message needs the provider to be reachable.

## Alternatives considered

- **Headers only:** minimal disk, but slow reads and no offline bodies.
- **Everything:** instant everywhere, but initial sync and disk grow without bound.
