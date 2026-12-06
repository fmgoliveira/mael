# Server API (M1)

Everything is JSON under `/api/v1`, snake_case, shapes in `crates/mael-proto` (TypeScript copies in
`web/src/lib/proto`). Errors are `{"code", "message", "retry_after"}`. All routes need
`Authorization: Bearer <access token>` except login/refresh, the events socket (which authenticates
inside the socket), `/img` (signed URL) and `/health`.

| Route | What |
|---|---|
| `POST /auth/login`, `/auth/refresh`, `/auth/logout`, `GET/DELETE /auth/devices` | Owner session (password + TOTP), one session per device. |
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
- **Uploads**: `POST /uploads?filename=&cid=` (raw body, 30 MB) → `DraftAttachment`; `Draft.attachments` are read on send. `set_setting` op syncs a small set of settings.

## Known limitations of M1

- IMAP has no labels, snooze or scheduled send (ops return `failed` with a reason; scheduling arrives in M4).
- Drafts live on the Mael server only; they are not appended to the provider's Drafts folder.
- A moved message without a `Message-ID` header cannot be matched to the provider's copy and leaves a
  pending placement until the mailbox is resynced.
- CONDSTORE/QRESYNC is not used yet (the test server lacks it); sync diffs flags against known state.
- TLS and STARTTLS paths, and SMTP AUTH, are not covered by the GreenMail tests (plain, loopback only).

### Follow-ups after the M3 PR

- `GET /avatars?email=` (bearer): a sender's picture from the Google People contacts or the Microsoft contacts/directory, `404` when there is none. Cached in `avatar` (pictures a week, misses a day). Needs the contacts scopes already requested at sign-in; Outlook directory pictures for colleagues also need `User.ReadBasic.All`, which is not requested.
- `PUT /accounts/order` with `{ "ids": [...] }` stores the person's account order (`Account.position`); the web no longer sorts accounts by colour.
- `view=spam` and `view=trash` list threads in the Spam and Trash mailboxes.
- Gmail calls share one rate budget per account (80 units/s), so sync, send, search and pictures together stay under Google's per-user quota.
