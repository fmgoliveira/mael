# Server API (M1)

Everything is JSON under `/api/v1`, snake_case, shapes in `crates/mael-proto` (TypeScript copies in
`web/src/lib/proto`). Errors are `{"code", "message", "retry_after"}`. All routes need
`Authorization: Bearer <access token>` except login/refresh, the events socket (which authenticates
inside the socket), `/img` (signed URL) and `/health`.

| Route | What |
|---|---|
| `POST /auth/login`, `/auth/refresh`, `/auth/logout`, `GET/DELETE /auth/devices`, `POST /auth/devices/prune` | Owner session (password + TOTP), one session per device. |
| `GET/POST /accounts`, `GET/PATCH/DELETE /accounts/:id` | Connect IMAP/SMTP accounts. Passwords are sealed with the master key and never returned. |
| `GET /changes?since=&limit=` | Everything changed after a state, paged (default 500). `410 resync_required` when the state is older than the pruning floor (30 days of tombstones). |
| `WS /events` | First message `{"token": …}`, then `{"t":"state","state":N}` (at most 4/s) and `account_status`. Revoked devices are closed with code 4401. |
| `POST /ops` | Batch of idempotent ops (≤ 200). Each returns `applied`, `pending` or `failed(reason)`; replaying an id returns the first outcome (kept 7 days). |
| `GET /threads?view=&cursor=` | 50 threads per page, newest first. Views: `all_inboxes`, `account:<id>`, `mailbox:<id>`, `pinned`, `drafts`, `sent`, `done`, `category:<people\|invitations\|notifications\|newsletters>`. |
| `GET /threads/:id` | Thread with message headers. |
| `GET /messages/:id/body` | Sanitized HTML + text + attachment list. Fetches from the provider if the body is not cached yet. |
| `GET /messages/:id/attachments/:aid`, `/messages/:id/inline/:cid` | Streamed content. Only common image types are served inline; everything else is forced to download with `nosniff` and a sandbox CSP. |
| `GET /drafts` | Drafts stored on the server. |
| `GET /img?u=&sig=` | Image proxy. Remote images in a body are rewritten to signed URLs (`data-mael-src`); unsigned or tampered URLs get 403. |

## Image proxy rules

HMAC-SHA256 over the target URL (key derived from the master key). Only http/https on ports 80/443,
public addresses only (the connection is pinned to the vetted address; redirects are re-checked, max 3),
10 MB cap, image types only (no SVG), cached in the blob store for 7 days, known tracking pixels
answered with `204`. No cookies and no referrer are sent.

## Smart Inbox

A new conversation is categorized once, from its oldest message in the batch that created it
(`crates/sync/src/categorize.rs`): sender override → own mail is People → calendar → written-to is
People → list headers (Newsletters) → automated senders (Notifications) → People. `set_category` moves
threads; with `apply_to_sender` the choice is stored per sender and also applied to that sender's
200 most recent threads. Accuracy on the 100-message fixture set is 97% (the rules and the fixtures were
written together, so expect lower on real mail; add misses to
`crates/sync/tests/fixtures/categorize.txt`).

## M3: providers, library, contacts, search

- **Gmail** (REST + history) and **Microsoft Graph** (per-folder delta; the `deltaLink` is the cursor; ids change on move) implement `ProviderAdapter` and pass the shared conformance suite against stateful fakes. OAuth is hand-rolled PKCE (`/oauth/providers`, `POST /oauth/:provider/start`, public callback); setup in `docs/setup-google.md`, `docs/setup-microsoft.md`.
- **Library** (synced through the change feed as `signatures`, `templates`, `views`): `GET /signatures|templates|views`, `PUT|DELETE /<kind>/:id`. **Addresses**: `GET /identities`, `POST /accounts/:id/identities`, `PATCH|DELETE /identities/:id`; `GET /messages/:id/reply-identity`.
- **Contacts**: `GET /contacts/suggest?q=&limit=`, `GET /contacts/summary?email=`. Rebuilt from message history (score `ln(1+3·sent+received)` with a 180-day half-life blend; one-way mail from never-written-to senders weighs 0.25, capped at 4 messages), plus provider contacts at 0.3. Rebuild is debounced to 60 s.
- **Search**: `GET /search?q=&cursor=&limit=` over a Tantivy index in `<data_dir>/index` (derived data; `mael-server reindex` rebuilds). Operators: `from: to: subject: has:attachment is:unread|read|starred|pinned|draft in: label: account: category: before: after:`, quotes, `-` negation; anything else is free text. Trash/spam are hidden unless `in:` is used. Body words are indexed without positions, so a quoted phrase in the body matches when all its words occur; quoted `>` lines are not indexed.
- **Uploads**: `POST /uploads?filename=&cid=` (raw body, 30 MB) → `DraftAttachment`; `Draft.attachments` are read on send. `POST /uploads/large?filename=` streams the body to disk (up to `MAEL_SHARE_MAX_FILE`) for files that can only be shared as a link.
- **Download links**: `POST /shares {upload_id, expires_in_days: 1|7|14|30, draft_id?}` → `{id, url, expires_at}` (the address is shown once), `GET /shares` (list, `used`, `cap`), `DELETE /shares/{id}` (revoke). Public `GET /s/{token}`: no sign-in, `Range`, always a download, identical 404 for unknown/expired/revoked, rate limited per address, token redacted from logs. Links of a draft that is deleted unsent are revoked. Hourly job `share_janitor` deletes dead links and their blobs when nothing else uses them.
- **Pre-send checks**: `POST /compose/check` (wrong account, unusual recipients) and `POST /compose/trust`. `set_setting` op syncs a small set of settings.

## M4: productivity

- **Scheduler** (`mael_core::scheduler`): persisted jobs in `job` (`UNIQUE(kind,key)`), claimed with a lease, retried with backoff, one tokio task woken by `wake()`. A `Clock` trait lets tests move time (`ManualClock`). Kinds: `send`, `unsnooze`, `reminder`. Jobs survive restarts; `recover_outbox` re-creates a missing send job at start.
- **Send** (`send` op → `Pending`): the draft goes to the outbox and leaves after the undo window (`undo_seconds` setting, 0–30, default 10) or at `send_at` when that is later. `cancel_send` takes it back to a draft while it is still queued (`"it is already being sent"` once it has started). Sending is at-most-once: a crash mid-send leaves the entry `failed` rather than risking a double send. `GET /scheduled` lists queued and failed mail (`ScheduledSend`); they also arrive on the change feed as `outbox`. `Op::Send.remind_after_days` (1–60) creates a follow-up reminder once the message is sent.
- **Snooze**: moves the thread to a provider mailbox (`Mael/Snoozed` on Gmail, `Mael Snoozed` on Outlook and IMAP, created on first use) and wakes it at `until`: back in the inbox, marked unread, sorted by `sort_date = max(last_date, bumped_at)`. A reply on the thread wakes it early; Done, Trash, Spam and Move end the snooze. `ThreadSummary` carries `snoozed_until`, `reminder_at`, `wake_reason`, `screened`, `muted`, `sort_date`. Views: `snoozed`, `new_senders`.
- **Reminders** (`remind` op, or `remind_after_days` on send): if nobody answered when the time comes, the thread comes back to the inbox with `wake_reason = reminder`. Any later message from someone else cancels it; so do Done/Trash/Spam/Move.
- **Gatekeeper**: setting `gatekeeper.<account_id>` (bool). Mail from a first-time sender is stored as `screened` and shown only in `new_senders`. Known = a sender policy of `allow`, a contact you have written to or a provider contact, or an address you have sent mail to. Mail that already existed when the switch was turned on is never screened. `allow_sender` releases the sender's held threads; `block_sender` (works without the Gatekeeper too) moves their threads to Spam, or Trash with `gatekeeper.block_action = "trash"`, and does the same for new mail.
- **Rules**: `GET /rules`, `PUT|DELETE /rules/:id`, `POST /rules/order` (`{ids}`), `POST /rules/test` (how many of the 200 newest inbox threads match). Conditions: from, to, subject contains, has attachment, account, category; match all or any. Actions: label, move, done, mark read, set category, mute. Rules run in `position` order on mail that arrives in an inbox through a live sync (never on history). Limits: 200 rules, 10 conditions and 10 actions each, 200 characters per text, one filing action (`move` or `done`) per rule. Moving a sender to a category keeps a rule with `origin = "category"` (id `cat_<hash of the address>`); deleting it forgets the sender's category.
- **Unsubscribe**: `MessageBody.unsubscribe` says what the message's `List-Unsubscribe` header allows: `one_click` (https URL with `List-Unsubscribe-Post: List-Unsubscribe=One-Click`, RFC 8058), `mailto` or `url` (a page for the client to open). `unsubscribe` op: one-click is a server-side POST to the list (public addresses only, port 443, connection pinned to the vetted address, no redirects); `mailto` sends a message from the account's default address (subject and body from the URL, single recipient only); `url` is refused (the client opens it). `mark_done` also marks the sender's threads Done.
- Not covered by tests against real servers: the snooze mailbox creation on Gmail, Graph and IMAP (fakes only), and the one-click POST to a real list.

## Known limitations of M1

- IMAP has no labels (ops return `failed` with a reason).
- Drafts are mirrored to the provider's Drafts folder (PLAN §4.1): `draft_mirror` scheduler job per draft, 12 s after the last save; the copy has `Message-ID: <mael-draft-<id>@domain>` and is never ingested as a message. Deleting or sending a draft purges its copy (`ProviderOp::Purge`: permanent delete, no trash). A copy deleted or replaced at the provider deletes the Mael draft. Needs a Drafts-role mailbox; accounts without one keep Mael-only drafts. Migration `0015_draft_mirror`.
- `discard_draft_message` op (`thread_id`, `message_id`): moves one draft message that the provider holds (written in another mail app, `flags.draft`) to the account's trash; refuses messages that are not drafts. Android's "Edit" copies such a draft into a Mael draft and discards the original once the copy is saved.
- A moved message without a `Message-ID` header cannot be matched to the provider's copy and leaves a
  pending placement until the mailbox is resynced.
- CONDSTORE/QRESYNC is not used yet (the test server lacks it); sync diffs flags against known state.
- TLS and STARTTLS paths, and SMTP AUTH, are not covered by the GreenMail tests (plain, loopback only).

### Follow-ups after the M3 PR

- `GET /avatars?email=` (bearer): a sender's picture from the Google People contacts or the Microsoft contacts/directory, `404` when there is none. Cached in `avatar` (pictures a week, misses a day). Needs the contacts scopes already requested at sign-in; Outlook directory pictures for colleagues also need `User.ReadBasic.All`, which is not requested.
- `PUT /accounts/order` with `{ "ids": [...] }` stores the person's account order (`Account.position`); the web no longer sorts accounts by colour.
- `view=spam` and `view=trash` list threads in the Spam and Trash mailboxes.
- Gmail calls share one rate budget per account (80 units/s), so sync, send, search and pictures together stay under Google's per-user quota.

## M5: Windows app

- `MAEL_CORS_ORIGINS` (comma-separated origins, empty by default) makes the API answer cross-origin requests from those origins only: preflight `OPTIONS` before authentication, `Access-Control-Allow-Origin` echoing the matching origin, `Authorization`/`Content-Type`/`X-Request-Id` allowed, `Retry-After`/`X-Request-Id`/`Content-Disposition` exposed. No credentials mode (the API uses bearer tokens). The Windows app's window is `http://tauri.localhost`. See `docs/desktop.md`.

## M6: push (FCM)

- `MAEL_FCM_CREDENTIALS` is the path of a Firebase service-account key. Unset: push is off and the endpoints below still work (the status says `enabled: false`). A key that cannot be read stops the server at start-up with the variable's name in the message.
- `PUT /push/token {token}` stores the calling device's FCM token (one per device, a token moves if another device registers it); `DELETE /push/token` forgets it; `GET /push/status` answers `{enabled, registered}`. Tokens of revoked devices are skipped, and tokens FCM reports as unregistered are deleted.
- What notifies: mail that arrives in an inbox in a live sync, after rules, the Gatekeeper and snooze have acted, when the conversation is still in the inbox, unread, not muted, screened or snoozed, was not sent by you, and its the notification policy allows it (M7, below). One push per conversation per sync pass.
- Payload: FCM data message (high priority, no `notification` block) with `type=new_mail`, `account_id`, `thread_id`. Never subject, sender or body: the app fetches the conversation itself.
- Crate `mael-push` (`FcmClient`): signs an RS256 JWT with the service-account key (`jsonwebtoken`, pure-Rust `rust_crypto` backend, no C toolchain), exchanges it for an access token (cached until 2 minutes before expiry), posts to `fcm.googleapis.com/v1/projects/<id>/messages:send`.

- **Create label** (`create_label`): `{id, op: "create_label", mailbox_id, account_id, name}` creates a label at the provider (a folder on IMAP and Outlook) and a local mailbox with the client's `mailbox_id`, so a following `label` op in the same batch can use it. The name is 1 to 100 characters, without `/`, `\` or control characters, no leading or trailing space, and unique in the account (case-insensitive, folders included). Repeating the op with the same `mailbox_id` succeeds. If a sync discovers the new mailbox first, its own row is kept and the client's id does not exist.

## M7: invitations, notification policy

- **Invitations.** `GET /messages/:id/body` has an `invite` field: `null`, or the first event of the message's `text/calendar` part (`method` request/cancel/reply/other, `title`, `start`/`end` as `{iso, time_zone, all_day}` exactly as the invitation wrote them (UTC ends in `Z`, otherwise wall-clock time in `time_zone`), `location`, `description`, `organizer`, `attendees` with their answers, `recurring`, `my_status`, `can_respond`). `can_respond` is true for a request addressed to one of the user's own addresses that the user did not send. Parser: `mael-mime::ical` (no calendar crate; recurrence is reported, not expanded).
- `POST /messages/:id/rsvp {response: accepted|tentative|declined}` mails an iTIP `METHOD:REPLY` (RFC 5546) to the organizer from the address the invitation was sent to, as a `text/calendar; method=REPLY` attachment. Google Calendar and Exchange read it and update the organizer's calendar; there is no calendar API call for Outlook accounts. The answer is stored as the synced setting `rsvp.<message_id>` so every device shows it. 204 on success, 502 `rsvp_failed` when the provider refuses the mail, 404 for another user's message.
- **Notification policy** (`mael-push::policy`, applied in `mael-sync::notify` before FCM; the Windows app applies the same rules to its toasts, `web/src/lib/notify/policy.ts`). Synced settings: `notify.categories` (array, default `["people","invitations"]`), `notify.muted_accounts` (array of account ids), `notify.vips` (array of lower-case addresses), `notify.quiet` (`{enabled, start_min, end_min, days, utc_offset_min}`: minutes after local midnight; `days` 0 = Monday, empty = every day; a window that ends before it starts runs past midnight and belongs to the day it starts on). Order: a VIP sender always notifies; otherwise the account must be on, the category on, and it must not be quiet time. The server has no time zone database, so clients store their current `utc_offset_min` and refresh it when it changes. Every skip is logged with its reason (`quiet hours`, `category turned off`, `notifications off for this account`).

### Provider-scheduled mail

Mail scheduled with Gmail's or Outlook's own "schedule send" is not stored as a message. While the
provider holds it (Gmail `SCHEDULED` label; any Sent mail dated more than two minutes in the future,
which is how Outlook shows it) it lives in `provider_scheduled` and is returned by
`GET /api/v1/scheduled` and the `outbox` changes as a `ScheduledSend` with `provider: true`.
These entries are read-only: neither provider's API can edit or cancel a scheduled send, so clients
hide Edit / Send now. When the provider delivers the mail it syncs as ordinary Sent mail and the
entry goes away. Mail Mael queued itself is never treated this way. Start-up moves mail stored by
older versions (Sent, dated in the future) over once.

## Server health (`GET /status`)

- `GET /health` stays public and unchanged (`{status, version}`, used by the Docker healthcheck). `GET /status` (bearer token) is the health page: `attention`, `server`, `accounts`, `jobs`, `outbox`, `push`. Types: `mael-proto::StatusResponse`. Never contains mail content, subjects, correspondents' addresses, tokens or secrets (a test greps the JSON).
- `attention`: `{level: ok|warn|error, reasons[{code, message, account_id}]}`. `error`: `auth_error` (account must be reconnected), `outbox_failed`. `warn`: `account_offline`, `quota` (throttled in the last 24 h), `jobs_failing`, `push_failing` (a device's latest push failed within 24 h and no success since). Clients show a dot when the level is not `ok`.
- `server`: version, uptime, database file size, blob directory size (walked at most every 10 minutes; a stale value is returned while a background walk refreshes it, so only the first call waits), search index size, message count, `MAEL_PUBLIC_URL` host only.
- `accounts[]`: status and detail, last successful sync per mailbox (table `mailbox_sync`, set after each mailbox pass), `bodies_missing` (header-only messages in the 365-day window) and `backfill` (`complete`, `running`, `paused` when throttled within the last hour), throttling events of the last 24 h (table `sync_event`). Throttling is detected from the provider error text (`rate limit`, `429`, `too many requests`, `throttl`, `quota`) when the sync pass or the background body download fails.
- `jobs`: counts by kind (pending, retrying, failed), age of the oldest overdue job, last 10 errors (200 characters, with time: column `job.last_error_at`). `outbox`: pending (undo window), scheduled, failed.
- `push`: whether FCM is configured, per registered device the last success, last failure and its reason (table `push_event`), and mails not pushed in the last 24 h grouped by reason (`muted`, `quiet hours`, …).
- `sync_event` and `push_event` keep 14 days (pruned on insert). Measured with 100,000 messages: 32 ms in a debug build.

## Calendar (read-only): `/agenda`

Mael reads Google and Microsoft 365 calendars and never writes to them. IMAP accounts have none.

- Access needs the calendar scopes (`calendar.events.readonly`, `calendar.calendarlist.readonly`; Graph `Calendars.Read`). Accounts connected earlier have none until they are reconnected once: `GET /agenda/status` reports per account `enabled`, `needs_reconnect` or `unsupported` (+ `synced_at`, `error` text from the provider). A refusal from the provider (401/403) marks the account `needs_reconnect` and it is not asked again until it is reconnected (the OAuth callback resets it from the scopes in the token response). Mail sync is never affected.
- Sync: part of each account's sync pass, at most every 10 minutes (counter `calendar:{account}`), also when `/agenda` or `/agenda/free` finds the data stale (older than 10 and 15 minutes respectively) and on reconnect. Window: yesterday to +60 days, the whole window is read each pass and replaces the stored copy (no sync token yet). Recurring events are expanded by the provider (`singleEvents=true`, `calendarView`). Offline or throttled: the old events stay, the error text is shown, throttling goes to the health page.
- Stored (migration 0029; server-local, not in the change feed): `calendar_account`, `calendar`, `calendar_event` with provider id, series id, etag, calendar id, times (UTC ms), zone, all-day, location, status, answer, busy, web link and attendee *count*. Never descriptions or attendee lists. Nothing logs titles or locations.
- `GET /agenda?from=&to=` (unix ms, at most 62 days): `{events[], status}`, earliest first, all-day first; cancelled and declined events are left out.
- `GET /agenda/free?from=&days=&duration=&buffer=&limit=&tz=`: free slots inside working hours (`days` working days from today, 1-14; `duration` 5-480 min; `limit` 1-20). Busy = events with `busy=true` that are not declined/cancelled (including all-day events marked busy), widened by the buffer on both sides. Slots start on the quarter hour, never in the past, and are taken round-robin from the days. Working hours use the IANA zone (`tz`, else setting `calendar.time_zone`, else UTC) so DST days keep their wall-clock hours.
- Settings (synced `setting` keys): `calendar.work_days` (array of 1-7, Monday = 1, default 1-5), `calendar.work_start` / `calendar.work_end` (`"HH:MM"`, default 09:00 / 18:00), `calendar.buffer_min` (default 0), `calendar.time_zone` (IANA; clients write their device zone the first time), `calendar.agenda_panel` (web: show the Today panel).
- Invitations: `Invite.conflicts` lists busy, not-declined events that overlap the invitation (adjacent ones do not). The invitation's own copy (same title and times) is ignored. All-day events only count when marked busy.
