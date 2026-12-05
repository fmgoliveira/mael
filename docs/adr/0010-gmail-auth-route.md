# ADR 0010: Gmail authentication route (D10)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D10, §12

## Context

Gmail API access needs OAuth. Google Cloud apps left in "Testing" lose refresh tokens every 7 days. Verification of an app that requests mail scopes is costly and unnecessary for personal use.

## Decision

Use Francisco's own Google Cloud OAuth app, published as "In production" but unverified, for personal use. Document the setup step by step, including the unverified-app warning screen. Provide IMAP with an app password as the fallback for any Gmail account where OAuth is not workable.

## Consequences

- Long-lived refresh tokens with no 7-day expiry.
- Users see an "unverified app" screen once per account and may hit a 100-user cap, which is irrelevant here.
- The redirect URI depends on `MAEL_PUBLIC_URL` (ADR 0009), so the hostname must be known before M3.
- Refresh tokens are encrypted at rest with `MAEL_MASTER_KEY`.

## Alternatives considered

- **Keep the app in Testing:** simplest, but re-authentication every 7 days.
- **Verify the app with Google:** removes the warning, but needs a privacy policy, domain review and possibly a security assessment for restricted scopes.
- **IMAP + app password only:** no labels or Gmail-native threads.
