# ADR 0008: Android push through FCM (D8)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D8, §4.4

## Context

New mail should notify within seconds even when the app is closed. Mail content must not pass through third-party servers.

## Decision

The server sends Firebase Cloud Messaging data-only messages containing `{account, thread_id}` and nothing else. The app wakes, fetches the content from the Mael server, and builds the notification itself (with Archive, Mark read and Reply actions).

## Consequences

- Most reliable delivery on Android, including Doze.
- Requires a free Firebase project and a service account key on the server (`MAEL_FCM_CREDENTIALS`); the setup is documented in the Android guide.
- Google sees that a push happened, not what it was about.
- Windows and web use the WebSocket (and optionally Web Push later), not FCM.

## Alternatives considered

- **UnifiedPush / ntfy:** fully self-hosted, but needs a distributor app on the phone and is less reliable on aggressive OEM battery managers.
- **Polling with WorkManager:** no external service, but delayed notifications and more battery use.
