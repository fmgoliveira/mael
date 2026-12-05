# ADR 0012: Calendar invites and RSVP only (D12)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D12, §7

## Context

Mail often carries meeting invitations (`text/calendar`). A full calendar app is a separate product with its own sync, views and conflicts.

## Decision

Detect invitations, show an event card in the thread, and let the user answer with RSVP (accept, tentative, decline). The classifier also files invites under the Invitations category. There is no calendar view, event creation or free/busy.

## Consequences

- Small scope: parse iCalendar, render a card, send an iTIP reply (or call the provider's response endpoint).
- Scheduled in the milestone plan (PLAN §8 lists invites/RSVP under M7).
- Users keep their calendar in Google Calendar or Outlook.

## Alternatives considered

- **Full calendar view:** large extra scope that competes with the mail goals.
- **Ignore invites:** invites would appear as plain mail with an `.ics` attachment, which is poor for a Spark replacement.
