# ADR 0001: Supported mail providers (D1)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D1, §4.1

## Context

Francisco's mail lives on Gmail / Google Workspace, Microsoft 365 / Outlook.com and possibly other IMAP hosts.
The app must show all of them in one inbox and apply actions (archive, label, send) back to each provider.

## Decision

Support three provider families behind one Rust adapter trait:

- Gmail / Google Workspace through the Gmail API.
- Microsoft 365 / Outlook.com through Microsoft Graph.
- Generic IMAP + SMTP (iCloud, Fastmail, custom domains).

Each adapter maps provider state to the normalized model (mailbox roles, threads, flags) and applies operations back.

## Consequences

- Labels, signatures, categories and server-side search work natively on Gmail and Graph.
- Three adapters to build and test; IMAP needs JWZ threading and `SPECIAL-USE` role detection.
- IMAP is the universal fallback, including for Gmail when OAuth is not possible (see ADR 0010).
- Mailbox roles hide the label/folder difference from every client.

## Alternatives considered

- **IMAP/SMTP only:** one adapter, but no labels, no native threads, weaker search and OAuth-only accounts (Outlook.com) cannot use basic auth.
- **Gmail + Graph only:** drops iCloud/Fastmail/custom domains for a smaller test matrix.
