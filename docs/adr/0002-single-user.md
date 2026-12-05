# ADR 0002: Single user, multi-user-ready schema (D2)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D2, §4.2

## Context

Mael is a personal replacement for Spark, self-hosted by one person. Spark Teams features (shared inboxes, comments) are a non-goal.

## Decision

The server supports one human user. The schema is still multi-user-ready: every row carries a `user_id`, and every query filters by it.

## Consequences

- No registration, invitation or role flows to build; first-run setup creates the single user.
- Adding users later is a feature, not a migration: no table needs a new ownership column.
- A small cost now: `user_id` plumbing in every store function and test.
- Isolation between users is not a security boundary we test in v1.

## Alternatives considered

- **Hard single-user schema:** simpler queries, but a painful migration if a second user (family) is ever wanted.
- **Full multi-user from day one:** invites, quotas and isolation testing for a use case that does not exist.
