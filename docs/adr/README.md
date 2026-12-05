# Architecture decision records

One record per confirmed decision in `docs/PLAN.md` §2. Format: Context, Decision, Consequences, Alternatives considered.
New decisions get the next number and must not contradict the plan without updating it.

| ADR | Decision | Plan |
|---|---|---|
| [0001](0001-providers.md) | Gmail API, Microsoft Graph and generic IMAP/SMTP | D1 |
| [0002](0002-single-user.md) | Single user, multi-user-ready schema | D2 |
| [0003](0003-server-mail-copy.md) | Server keeps all headers and 12 months of bodies | D3 |
| [0004](0004-server-stack.md) | Rust + axum, SQLite, Tantivy, one Docker image | D4 |
| [0005](0005-web-ui.md) | Svelte 5 + Vite + TypeScript web UI | D5 |
| [0006](0006-windows-tauri.md) | Windows client on Tauri 2 | D6 |
| [0007](0007-android-compose.md) | Native Android with Kotlin and Compose | D7 |
| [0008](0008-android-push-fcm.md) | Android push through FCM data messages | D8 |
| [0009](0009-hosting-behind-host-nginx.md) | Plain HTTP behind the host's nginx | D9 |
| [0010](0010-gmail-auth-route.md) | Own unverified production OAuth app, IMAP fallback | D10 |
| [0011](0011-no-ai-features.md) | No AI features | D11 |
| [0012](0012-calendar-invites-only.md) | Calendar invites and RSVP only | D12 |
