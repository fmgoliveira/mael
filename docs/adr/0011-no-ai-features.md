# ADR 0011: No AI features (D11)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §1, §2 D11

## Context

Competing clients bundle AI summaries, drafting and auto-triage. Francisco does not want them, and they would send mail content to external services.

## Decision

Mael has no AI features in v1: no summaries, no generated replies, no model-based categorization. Smart Inbox categories come from deterministic rules (PLAN §4.4).

## Consequences

- Leaner server, no model or API keys, no mail content leaving the server except to the mail providers.
- Classification quality depends on rules and sender corrections, which become rules.
- Reversible later as an optional module, but that needs a new ADR.

## Alternatives considered

- **Optional AI module behind a flag:** keeps the door open but adds surface, configuration and privacy questions for no current need.
