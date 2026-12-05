# Server crates

Planned library crates of the server workspace (see `docs/PLAN.md` §4 and §10). None exist yet; each is created by the
issue that first needs it.

| Crate | Purpose | Milestone |
|---|---|---|
| `core` | Domain types, config, errors shared inside the server | M1 |
| `store` | SQLite access, migrations, blob store | M1 |
| `sync` | Sync engine, scheduler, change log | M1 |
| `providers/imap` | IMAP/SMTP adapter | M1 |
| `providers/gmail` | Gmail API adapter | M3 |
| `providers/graph` | Microsoft Graph adapter | M3 |
| `mime` | MIME parsing, HTML sanitizing, message building | M1 |
| `search` | Tantivy full-text index | M3 |
| `push` | FCM push sender | M6 |
