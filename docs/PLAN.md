# Mael — architecture & product plan

> Status: **draft for approval** (v0.3, 2026-12-05). Decisions D1–D12 confirmed by Francisco on 2026-12-05.

## 1. What we are building

A unified-inbox mail client that replaces Spark, for **Windows**, **Android** and the **web**,
backed by a **self-hosted sync server**. It should feel like Spark and Notion Mail (calm, dense,
keyboard-first, smooth motion) and cost as little RAM/CPU as possible.

Goals, in priority order:

1. **Reliable mail.** Never lose a message, a draft or a scheduled send. Correct threading, folders/labels, attachments, encodings.
2. **Instant sync across devices.** Read on the phone → read on Windows within ~1 s. Drafts, signatures, snoozes, pins, views and settings follow you.
3. **Spark-level productivity.** Smart inbox, snooze, send later, undo send, follow-up reminders, pins, templates, Gatekeeper, swipe actions, command palette.
4. **Beautiful, fast UI.** 60/120 fps lists, < 1 s cold start, motion that explains state changes.
5. **Light footprint.** See budgets in §9.

Non-goals for v1: team/shared inbox features (Spark Teams), AI features, read-receipt tracking pixels (privacy), being a mail *server* (we sit on top of Gmail/Outlook/IMAP providers), iOS/macOS clients.

**Daily must-haves** (Francisco): scheduled send, drafts always visible and synced, swipe actions, keyboard shortcuts in the Windows app, pins, and Spark-style **Done / not done** (archive = Done, with a Done list and one-key undo). These get priority inside their milestones.

## 2. Key decisions (confirmed)

| # | Decision | Choice | Main trade-off |
|---|---|---|---|
| D1 | Providers | Gmail / Google Workspace (Gmail API), Microsoft 365 / Outlook.com (Graph), generic IMAP+SMTP | Native APIs give labels, signatures, categories, server-side search; IMAP is the universal fallback |
| D2 | Users | Single user, multi-user-ready schema (`user_id` on every row) | Multi-user later costs nothing now |
| D3 | Server copy of mail | All headers; bodies for last 12 months; older bodies fetched on demand and cached | Disk vs. instant search/offline |
| D4 | Server stack | Rust (tokio + axum), **SQLite (WAL)** + filesystem blob store, Tantivy full-text search, one static binary in one Docker image | SQLite is ~0 MB idle and zero-ops; Postgres only if we go multi-user at scale |
| D5 | Web UI | **Svelte 5 + Vite + TypeScript**, one UI codebase for web and Windows | Small runtime, built-in transitions; React has a bigger ecosystem but heavier runtime |
| D6 | Windows | **Tauri 2** (Rust core + WebView2) wrapping the web UI | HTML mail + rich composer need a browser engine anyway; a "native" Rust UI (Slint/iced/GPUI) would still embed WebView2 and double the UI work. ~80–150 MB RAM vs Spark's 300 MB+ |
| D7 | Android | **Kotlin + Jetpack Compose** native UI; mail body and composer in a WebView reusing the web editor bundle | Best animation/gesture/battery feel; costs a second UI. Alternative: Tauri 2 Android (one UI, weaker feel) |
| D8 | Android push | Firebase Cloud Messaging (data-only messages, no mail content in payload) | Most reliable; needs a free Firebase project. Alternative: UnifiedPush/ntfy (fully self-hosted) |
| D9 | Hosting | Docker Compose on Francisco's server, behind **his existing host nginx** (TLS there). Compose ships **no** proxy; the server listens on plain HTTP on one port | We document the nginx `location` block (WebSocket upgrade, body size, timeouts) instead of owning TLS |
| D10 | Gmail auth | Own Google Cloud OAuth app published "In production" (unverified, personal use); IMAP + app password as fallback | "Testing" apps lose refresh tokens every 7 days |
| D11 | AI features | **None** | Not wanted; keeps the server lean and private |
| D12 | Calendar | Show invites (event card) + RSVP | A full calendar view is a second product |

## 3. System overview

```
 ┌──────────── Providers ─────────────┐
 │ Gmail API   Microsoft Graph   IMAP/SMTP (iCloud, Fastmail, custom)
 └──────┬──────────────┬──────────────┬┘
        │ history/delta/IDLE (pull)   │  send / modify (push)
 ┌──────▼──────────────▼──────────────▼───────────────────────────┐
 │                       mael-server (Rust)                        │
 │  provider adapters → normalizer → store (SQLite + blobs)        │
 │  sync engine · scheduler (snooze, send later, undo, reminders)  │
 │  search (Tantivy) · rules/Gatekeeper · image proxy · push (FCM) │
 │  HTTP API + WebSocket events · serves the web app               │
 └──────┬─────────────────────────┬──────────────────────┬─────────┘
        │ HTTPS + WSS             │                      │ FCM
 ┌──────▼──────┐          ┌───────▼───────┐       ┌──────▼───────┐
 │  Web app    │          │ Windows       │       │ Android      │
 │  Svelte     │◄─ same ─►│ Tauri 2 shell │       │ Compose      │
 │  IndexedDB  │   UI     │ + SQLite cache│       │ + Room cache │
 └─────────────┘          └───────────────┘       └──────────────┘
```

**The server is the only thing that talks to providers.** Clients talk only to the server.
Consequences:

- One place holds OAuth tokens, does sync, runs schedules (snooze/send later work with every device off).
- Clients stay thin and cheap: no IMAP connections per device, no polling on the phone.
- Trade-off: if the server is down, no new mail arrives. Clients keep their cache and an outbox
  queue, so you can still read and compose offline. A "direct mode" fallback is out of scope for v1.

## 4. Server

### 4.1 Provider adapters

One Rust trait, three implementations. Each adapter maps provider state to the normalized model (§4.2)
and applies operations back.

| Concern | Gmail API | Microsoft Graph | IMAP/SMTP |
|---|---|---|---|
| Initial sync | `messages.list` + batch `get` (metadata), bodies per D3 | `/messages` delta per folder | `UID FETCH` envelopes, `BODYSTRUCTURE` |
| Incremental | `history.list` from `historyId`, poll every 30 s (Pub/Sub push needs a public endpoint: optional) | delta tokens, poll every 30 s; change-notification webhooks optional when public | `IDLE` on INBOX + `CONDSTORE/QRESYNC`; poll others every 2–5 min |
| Threads | native `threadId` | `conversationId` | JWZ threading from `References` / `In-Reply-To` / subject |
| Folders/labels | labels (multi) | folders + categories | folders (`SPECIAL-USE` roles) |
| Archive | remove `INBOX` label | move to Archive | move to `\Archive` (configurable) |
| Send | `messages.send` (raw MIME) | `sendMail` / MIME | SMTP + `APPEND` to Sent |
| Signatures import | `settings.sendAs` | not exposed by API: manual | manual |
| Contacts | People API | `/contacts` + `/people` | from mail history only |
| Search fallback | `q=` | `$search` | `SEARCH` |

Mailbox **roles** (inbox, sent, drafts, archive, trash, spam, snoozed, custom) hide the
label/folder difference from the UI.

Mael-only state that other mail apps should respect is mirrored to the provider where possible:
snoozed mail moves to a `Mael/Snoozed` label/folder so it disappears from the inbox in Gmail's own app too.

**Drafts are synced both ways** (decided 2026-12-11). A Mael draft is also stored in the provider's
Drafts folder (a few seconds after the last edit, one copy per draft, replaced on every save), so it
shows up in Gmail, Outlook and IMAP clients. The copy has the fixed `Message-ID`
`mael-draft-<draft id>@<domain>`; ingest recognises it, links it to the draft and does not store it as
a message, so a draft is never shown twice. A draft deleted or sent in Mael loses its copy. The other
direction: when the copy is deleted, sent or replaced at the provider (the draft was edited or discarded
in another app), the Mael draft is removed and what the provider now holds is an ordinary provider draft
in the thread and the Drafts view (editable or discardable from Mael). Drafts written first in another app
are such provider drafts too; editing one in Mael makes a Mael draft and replaces the original.

### 4.2 Data model (normalized)

`user · device · session · account · identity (send-as/alias) · mailbox · thread · message ·
message_mailbox · attachment · contact · draft · outbox (scheduled/undo) · signature · template ·
snooze · reminder · pin · view (saved smart view) · rule · sender_policy (Gatekeeper) · setting · change_log`

- Every mutable row has `modseq` (global monotonic counter) and `deleted` tombstone → cheap delta sync.
- Bodies and attachments live in a content-addressed blob store (`blobs/ab/cd/<sha256>`), deduplicated.
- Secrets (OAuth refresh tokens, IMAP passwords) are encrypted at rest with a key from `MAEL_MASTER_KEY` (AES-256-GCM).

### 4.3 Sync protocol (server ⇄ clients)

JMAP-inspired, simpler. JSON over HTTPS plus one WebSocket.

- `GET /api/v1/changes?since=<state>` → `{state, upserts:{thread:[…], message:[…], …}, deletes:{…}}`
  (paged). A client stores `state` and asks again whenever told something changed.
- `WS /api/v1/events` → `{"t":"state","state":1234}` and `{"t":"notify",...}`. No mail data on the socket, only "go fetch".
- `GET /api/v1/threads?view=<id>&cursor=` and `GET /api/v1/messages/:id/body` for lazy loading.
- `POST /api/v1/ops` with a batch of client-generated, idempotent operations:
  `archive, trash, move, label, mark_read, star, pin, snooze, unsnooze, save_draft, send, cancel_send,
  block_sender, allow_sender, unsubscribe, set_setting…` Each op returns `applied | pending | failed(reason)`.
- **Optimistic UI**: clients apply ops locally at once, queue them, retry with backoff, and reconcile with the next `changes`.
- Conflict rule: the provider is the truth for mail state; last-writer-wins for Mael-only data (settings, views, signatures), with the conflicting value kept in history for 30 days.

### 4.4 Server-side features (work with all devices off)

- **Scheduler** (single tokio task, persisted jobs): snooze wake-ups, send later, undo-send delay (default 10 s, max 30 s), follow-up reminders ("remind me if no reply in 3 days"), periodic sync.
- **Smart Inbox auto-categorization** (Spark-style): every new conversation gets one category: `people | invitations | notifications | newsletters`. Rule-based, in order: `text/calendar` part or invite from a calendar service → invitations; `List-Unsubscribe`/`List-Id` + bulk signals → newsletters; no-reply / automated senders, `Auto-Submitted`, `Precedence: bulk`, Gmail `CATEGORY_UPDATES/SOCIAL/PROMOTIONS`, Outlook Other → notifications; otherwise people (anyone you have written to always stays people). Moving a conversation to another category creates a sender rule. **Pinned** is manual and always shown on top. Categories sync to all devices.
- **Gatekeeper**: first-time senders land in a "New senders" queue until accepted/blocked.
- **Rules**: if (from/to/subject/has-attachment/account) then (label, archive, mark read, move, notify/mute).
- **Image proxy**: remote images in mail are rewritten to signed `/api/v1/img?…` URLs; blocks known trackers, hides your IP, caches. Remote images are off by default per sender.
- **Search**: Tantivy index of from/to/subject/body/attachment names, operators `from: to: subject: has:attachment is:unread in: label: before: after: account:`; falls back to provider search for mail outside the server copy.
- **Push**: on new mail that passes notification rules, send FCM data message `{account, thread_id}`; the app fetches content itself.

### 4.5 Auth & security

- Login: password (Argon2id) + TOTP; passkeys (WebAuthn) as a later upgrade.
- Per-device sessions: short-lived access token + rotating refresh token; device list with revoke.
- HTML mail is sanitized on the server (allow-list) **and** rendered client-side in a sandboxed iframe with a strict CSP (no scripts, no forms, no external loads except the image proxy).
- TLS required. Login rate-limited. Structured audit log of logins and account changes.
- Backups: SQLite online backup + blob dir; documented `restore` command.

### 4.6 Deployment

One static binary (`mael-server`) that embeds the built web app; one Docker image (~30 MB) with
one volume (`/data`). Config by env vars. Health endpoint, Prometheus metrics optional.
`deploy/docker-compose.yml` runs only `mael-server` bound to `127.0.0.1:8080`; Francisco's host nginx
terminates TLS and proxies to it. `deploy/nginx.example.conf` documents the needed bits:
`proxy_http_version 1.1`, `Upgrade`/`Connection` headers for `/api/v1/events`, `proxy_read_timeout 1h`,
`client_max_body_size 50m` (attachments), `X-Forwarded-*` headers (server trusts them only from the proxy).
OAuth redirect URIs use the public HTTPS hostname, so the server needs `MAEL_PUBLIC_URL`.
Expected idle: < 60 MB RAM, ~0 % CPU for ~5 accounts.

## 5. Clients

### 5.1 Shared web UI (web + Windows)

- Svelte 5 + Vite + TS. State in Svelte runes; local cache in IndexedDB (web) or via Tauri commands to SQLite (desktop) behind one `Store` interface.
- **Message list virtualized** (only visible rows in the DOM). Thread view lazily mounts bodies.
- **Composer**: TipTap (ProseMirror) rich editor: bold/italic/underline/strike, font size, colors, lists, quotes, links, inline images, tables (basic), code, undo/redo, paste-cleaning, @-free. Outputs email-safe HTML (inline styles) + plain-text alternative.
- **Keyboard-first**: Gmail/Spark-style shortcuts (`e` archive, `#` delete, `r` reply, `a` reply all, `f` forward, `s` snooze, `/` search, `⌘/Ctrl+K` command palette, `j/k` move).
- Theming via the design tokens (light/dark/system). **Switchable list density** per device: Compact (one thin 32px line, default on Windows/web, like Spark/Notion Mail), Cozy (52px, two lines), Comfortable (68px, three lines with avatar, default on Android).

### 5.2 Windows (Tauri 2)

- Tray icon, native toast notifications with actions, `mailto:` handler, start on login (optional), multiple windows (pop-out composer/thread), drag-and-drop attachments, system dark mode.
- Local SQLite cache in the Rust side → instant start and offline reading; WebView2 only renders UI.
- Auto-update through Tauri updater against GitHub Releases (signed).
- RAM tactics: one WebView process, virtualized lists, cap cached bodies, suspend heavy work when minimized.

### 5.3 Android (Kotlin + Compose) — D7

- Compose UI following the same tokens (exported from `design/tokens.json` to Kotlin by a small script).
- Room cache, WorkManager for background fetch, FCM receiver.
- Mail body in a sandboxed WebView; composer as a WebView hosting the same TipTap bundle (one editor, identical HTML output).
- Gestures: configurable swipe actions (short/long left/right), pull to refresh, predictive back, shared-element transitions list→thread.
- Notifications grouped by account/thread with Archive / Mark read / Reply inline.
- Share target ("Send with Mael"), `mailto:` intent, home-screen widget (later).

### 5.4 Web

Same UI as Windows, served by the server. Installable PWA (manifest; service worker for shell caching only). Browser notifications via Web Push optional later.

## 6. Signatures (spec)

Must match Gmail / Outlook / Spark behaviour.

- **Many signatures**, each rich HTML (fonts, colors, links, images, simple tables/columns), stored on the server and synced.
- **Defaults per identity** (account or alias): one for new mail, one for replies/forwards (can be "none").
- **Switch in composer** via a signature picker; switching replaces only the signature block (tracked by a wrapper `<div data-mael-signature>`), never user text.
- **Placement option** for replies: below your reply, above the quoted text (Gmail's "insert before quoted text") — default on.
- **Optional `-- ` separator** (RFC 3676 sig delimiter in plain-text part).
- **Images**: either inline as CID attachments (always shows, adds an attachment in some clients) or hosted URL (needs the server publicly reachable; shows only if recipient loads images). Default: inline CID for images ≤ 100 KB, auto-resized.
- **Import**: Gmail `sendAs.signature` on account connect; paste-from-HTML for Outlook/Spark signatures (keeps formatting).
- **Output**: table-based, inline-styled HTML that renders the same in Gmail, Outlook (Word engine) and Apple Mail; plain-text version auto-generated.
- Editor uses the same TipTap instance as the composer, with an HTML source view for advanced users.

## 7. Feature scope & parity

`M` = milestone (see §8). ✅ = in v1.

| Area | Feature | M |
|---|---|---|
| Core | Unified inbox + per-account inboxes, all folders/labels, threads, attachments (view, download, preview images/PDF) | 1–2 |
| Core | Compose / reply / reply all / forward, CC/BCC, aliases (send-as), drafts synced, inline images | 2 |
| Core | Archive, delete, spam, move, label, mark read/unread, star/flag, bulk select | 2 |
| Core | Search with operators, recent searches | 3 |
| Core | Signatures (§6), templates/quick replies | 3 |
| Spark | **Done / not done** (archive as Done, Done list, undo), **pins**, **drafts view** synced live | 2 |
| Spark | **Smart Inbox auto-categories**: People, Invitations, Notifications, Newsletters (grouped sections like Spark, or tabs) + manual **Pinned** group | 2 (UI) / 4 (classifier rules UI) |
| Spark | **Send later (schedule)**, undo send, snooze, follow-up reminders, Gatekeeper | 4 |
| Spark | **Swipe actions** (Android, configurable), **full keyboard shortcuts** (web/Windows, Spark/Gmail sets), notification controls per account/quiet hours, unsubscribe button | 2–6 |
| Notion Mail | Custom views (saved filters in sidebar, grouping by sender/label/date), command palette, keyboard-first, clean typography | 3–4 |
| Calendar | Detect invites, show event card, RSVP | 5 |
| Contacts | Autocomplete from history + provider contacts, sender sidebar (recent threads, attachments) | 3 |
| Privacy | Remote images off by default, tracker blocking via proxy | 2 |
| Polish | Motion system, dark mode for HTML mail (smart darkening), density settings, accessibility pass | 6 |

## 8. Milestones (outline; issues come after approval)

| M | Name | Exit criteria |
|---|---|---|
| M0 | Foundations | Monorepo, CI (fmt, clippy, tests, web build), `design/tokens.json` + generators, ADRs for D1–D12 |
| M1 | Server core + IMAP | Auth, devices, account connect (IMAP/SMTP), full sync to SQLite, changes API, WebSocket, rule-based categorizer, Docker image |
| M2 | Web client MVP | Unified inbox with Smart Inbox categories, thread view (sandboxed HTML), compose/reply/forward, Done/not done, pins, drafts view, keyboard shortcuts, list densities, optimistic ops, dark/light |
| M3 | Gmail + Outlook + search | OAuth flows, Gmail API & Graph adapters, Tantivy search, signatures, templates, contacts autocomplete, custom views |
| M4 | Productivity | Scheduler: snooze, send later, undo send, reminders; Smart Inbox; pins; Gatekeeper; rules |
| M5 | Windows app | Tauri shell, SQLite cache, tray, notifications, mailto, auto-update, RAM budget met |
| M6 | Android app | Dev-environment guide for Francisco's PC (Android Studio, SDK, emulator or USB device, Firebase project), Compose app, FCM, swipe actions, notifications with actions, composer WebView, offline cache |
| M7 | Polish & hardening | Motion pass, accessibility (WCAG AA), smart dark mode for mail, invites/RSVP, backups/restore, perf budgets verified |

Each issue will name files, acceptance criteria, test plan and "ask before adding a dependency".

## 9. Performance budgets

| Target | Budget |
|---|---|
| Server idle RAM / CPU (5 accounts) | < 60 MB / < 1 % |
| Windows app idle RAM (all processes) | < 150 MB; < 200 MB with a large thread open |
| Windows cold start → inbox visible | < 800 ms (from local cache) |
| Android cold start → inbox | < 1 s on a mid-range phone |
| List scroll | no dropped frames at 60 Hz, smooth at 120 Hz |
| Action latency (archive → row gone) | < 50 ms (optimistic) |
| Cross-device propagation | < 2 s (server → WS/FCM → client) |
| Web initial JS | < 200 KB gzipped (editor lazy-loaded) |

## 10. Repository layout

```
mael/
├─ server/            Rust workspace: mael-server (bin), crates/{core, store, sync, providers/{gmail,graph,imap}, mime, search, push}
├─ crates/mael-proto/ shared API types (serde) → TypeScript types generated for web, Kotlin for Android
├─ web/               Svelte 5 app (also the Tauri frontend)
├─ desktop/           Tauri 2 shell (src-tauri) — loads ../web build
├─ android/           Gradle project (Kotlin, Compose)
├─ design/            tokens.json (source of truth) + generators (CSS vars, Kotlin)
├─ docs/              PLAN.md, DESIGN_SYSTEM.md, adr/
└─ deploy/            Dockerfile, docker-compose.yml, example env
```

## 11. Dependencies (candidates — each needs your OK before it is added)

- Server: tokio, axum, sqlx (sqlite), serde, tracing, tantivy, mail-parser / mail-builder / mail-send (Stalwart, Apache-2.0/MIT), an async IMAP client (async-imap or imap-next — to evaluate), oauth2, reqwest, argon2, totp-rs, ammonia, aes-gcm.
- Web: svelte, vite, typescript, @tiptap/* (ProseMirror), dompurify, lucide-svelte (icons), @tanstack/virtual or a small own virtual list.
- Desktop: tauri 2 + plugins (notification, updater, deep-link, autostart, single-instance), rusqlite.
- Android: Compose BOM, Room, OkHttp, kotlinx.serialization, WorkManager, Firebase Messaging, Coil.
- Testing: Dovecot/GreenMail in Docker for IMAP integration tests, wiremock for Gmail/Graph fixtures, Playwright for web.

### Calendar (post-1.0, read-only)

Mael reads calendars (Gmail, Microsoft 365) for an agenda panel, conflict lines on invitations and "insert availability" in the composer. It does not create, edit or delete events, and has no RSVP from the agenda. It is built to grow into an agenda app: `CalendarSource` is a separate optional trait on the provider adapter (`ProviderAdapter::calendar()`, `None` for IMAP) that only has read methods today, and events keep stable ids (`calendar.id`, `provider_event_id`), `series_id`, `etag` and the calendar id so a write path can use them later. Details and API: `docs/server-api.md` (Calendar).

## 12. Risks

| Risk | Mitigation |
|---|---|
| Google OAuth for personal Gmail (unverified app friction, 7-day tokens in testing) | Publish app to production unverified for own use; IMAP + app password fallback; document setup step by step |
| HTML mail rendering fidelity and safety | Server sanitize + sandboxed iframe + CSP; corpus of real-world emails as test fixtures |
| Our outgoing HTML looks wrong in Outlook | Table/inline-style output, test matrix (Gmail web, Outlook desktop, Apple Mail) |
| Server is a single point of failure | Client cache + outbox; health alerts; simple backup/restore |
| Two UIs (web + Compose) drift | Shared tokens, shared editor bundle, shared API types, design system as the contract |
| Parity scope creep | Milestones gate features; Spark Teams and tracking explicitly out |
| WebView2 RAM on Windows | Budget tests in CI on a Windows runner; single window process; lazy editor |

## 13. Open questions

- Public hostname for the server (needed for OAuth redirect URIs and FCM setup). Can wait until M3.
- Whether the web app should also be reachable from outside your network (it is by default once nginx exposes it).
