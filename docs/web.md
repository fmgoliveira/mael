# Web client (M2)

Svelte 5 + Vite + TypeScript, served by `mael-server` (embedded with `rust-embed`) and reused by the Windows app. Dev: `npm run dev` in `web/` (proxies `/api` to `127.0.0.1:8080`).

## Layout of `web/src`

| Path | Role |
|---|---|
| `lib/api` | `ApiClient`: bearer token, single-flight refresh, cross-tab reuse of rotated tokens (Web Locks), `blob()` for authenticated downloads |
| `lib/auth` | login/logout, device name, cross-tab sign-out |
| `lib/store` | `Store` interface with `IdbStore` (hand-written IndexedDB) and `MemoryStore`; `model.ts` holds the pure list logic (`inView`, `applyOp`, `applyPending`) mirroring the server |
| `lib/sync` | `SyncEngine` (changes pull, WebSocket nudges, backoff, 410 resync, 4401 revocation), `OpQueue` (persistent, batched, retried), `mail.svelte.ts` (the reactive `mail` singleton) |
| `lib/actions` | Done, pin, read, trash, move, label, category with undo toasts |
| `lib/mail` | HTML sandboxing (`render.ts`), body and inline-image loading |
| `lib/compose`, `lib/editor` | composer state, recipients, contacts, HTML serializer for outgoing mail |
| `lib/keys` | key notation and sequence matcher (`parser.ts`), the command list (`commands.ts`) and the global handler (`engine.ts`) |
| `lib/components`, `routes/*` | design-system components and screens |

## Decisions worth knowing

- **Optimistic ops.** Server state is the base; pending ops are applied over it (`applyPending`) and only dropped after the next `/changes` sync confirms them, so a rejected op reverts visibly and a reload keeps unsent ops.
- **Tokens.** Colours, radii, durations come from `styles/tokens.css`. The two places that must stay light regardless of theme (mail iframe and outgoing HTML) use `lib/mail/lightTokens.ts`, checked against `design/tokens.json` by a test.
- **Mail HTML is untrusted.** Server sanitises; the client renders it only in an iframe with no `allow-scripts`, a CSP, remote images blocked until allowed, and inline `cid:` images fetched with the token into `data:` URLs.
- **Editor chunk is lazy.** TipTap/ProseMirror (~126 KB gzip) loads when the first compose window opens; the shell stays under 60 KB gzip JS (settings, palette and cheat sheet are lazy too).
- **Shortcuts.** One `commands` list feeds the key handler, the `?` cheat sheet and the palette. Typing in inputs, the editor or any compose window disables everything except `Ctrl+K`, `Ctrl+F`, `Ctrl+Shift+F` and `Ctrl+Shift+D`. `Ctrl+F` finds inside an open conversation (`FindBar`, `lib/mail/find.ts`: CSS Custom Highlight API, message iframes included) and opens search anywhere else; `Ctrl+Shift+F` always opens search. Actions that take a conversation out of the list (done, not done, delete, move, snooze, block, unsubscribe and done, mark unread) close it when it is open: back to the list, or the next conversation in split layout, or the pop-out window closes (`ui.threadsLeft`). Presets: `mael` (Spark-like, default), `gmail`, `spark`.
- **Layout.** `settings.layout` is `single` (default: a conversation replaces the list, `Esc` goes back) or `split` (list and reader side by side, resizable). `settings.sidebarCollapsed` holds the icons-only sidebar; `[` toggles it. Smart Inbox modes are `rows` (summary rows above the people mail), `tabs` and `off`; the older stored `groups` value migrates to `rows`.
- **No default button styling.** `base.css` resets `button`, so a component that forgets `border: 0` no longer shows the browser outline. Soft fills come from `--hover-fill` and `--active-fill`.
- **Settings**: layout, density and similar choices are per device (localStorage). Signature placement (`signatureAbove`, `signatureDelimiter`) syncs through the `set_setting` op (`SYNCED` in `settings.svelte.ts`).
- **Tokens at rest.** Access and refresh tokens live in `localStorage` so every tab and reloads share one session; the CSP and the absence of any third-party script are the mitigation. See `lib/auth/storage.ts`.

## M3 additions

- **Composer**: signature kept outside TipTap (like the quote) as `<div data-mael-signature="id">`, swapped from the footer picker without touching typed text; the identity's default follows the From choice; replies pick the identity from `GET /messages/:id/reply-identity`. Attach button, paste and drop upload to `POST /uploads` and become `Draft.attachments` (pasted pictures are plain attachments; no inline-image extension is installed). Templates menu fills `{first_name}`, `{name}`, `{email}` from the first recipient.
- **Settings**: Addresses (aliases, default signatures), Signatures (HTML source with a sandboxed preview), Templates. Gmail/Microsoft sign-in buttons appear when the server has the provider configured; a failed account shows a Reconnect button.
- **Search** (`/` or the sidebar button): `search:<query>` view backed by `GET /search`; the grammar is in `docs/server-api.md`. "Save as view" stores it as a synced view, shown in the sidebar under Views (`view:<id>`), with move up/down and delete in its header.
- **Contacts**: `RecipientField` asks `GET /contacts/suggest` and falls back to addresses in synced threads.
- Signatures, templates and views are fetched over REST (`library.svelte.ts`) and refreshed on change pages; they are not in IndexedDB.

## M4 additions

- **Snooze**: `S` (`B` in the Gmail preset), the clock button on a row, the context menu or the dock opens `SnoozePicker` (quick times from `lib/schedule.ts`, or a date and time). The thread leaves the inbox at once (optimistic `snooze` op) and the toast offers Undo. Snoozed threads wait in the **Snoozed** view with an "Until …" chip; a thread that came back shows a "Snoozed" chip until it is read.
- **Send later and undo send**: Send is a split button. The arrow (or `Ctrl+Shift+Enter`) opens `SendMenu`: quick times, a custom time and "Remind me if nobody answers" (1–14 days). Sending shows a toast whose Undo bar lasts the server's undo window (Settings → Sending & screening; with 0 there is no Undo). Undo sends `cancel_send` and reopens the message as a draft (`mail.takeBack`). **Scheduled** (sidebar, shown while something is waiting) lists mail from `GET /scheduled` with Edit, Send now and Retry for failures.
- **Reminders**: on a thread whose last message is yours, a "Remind me if no reply…" menu; a "No reply yet" chip marks a thread that came back.
- **Gatekeeper / New senders**: per-account switch in Settings → Sending & screening. Held threads show only in **New senders** (sidebar entry appears when the switch is on or something is held); allow or block from the context menu or the banner in the thread. Server-side preferences (`undo_seconds`, `gatekeeper.*`) are kept in `settings.prefs` (localStorage) and pushed with `set_setting`.
- **Rules** (Settings → Rules): list with on/off, up/down order, edit, delete, and a form with "Try it" (`POST /rules/test`). Rules made from category corrections are listed but only deletable.
- **Unsubscribe**: a banner on mailing-list threads (`MessageBody.unsubscribe`): Unsubscribe, or Unsubscribe and mark done; a `url` method opens the list's page in a new tab.
- Scheduled mail and rules are fetched over REST (`library.svelte.ts`) and refreshed when a change page carries `outbox` or `rules`. Shell bundle: 78.4 KB gzip (73.8 before M4); the snooze dialog is a lazy chunk.

## Not available yet

| Feature | Missing |
|---|---|
| Rescheduling a scheduled message from its row | Edit, then schedule again |
| Signature image upload, rich signature editor | only HTML source for now |
| Saved-view grouping (`group_by`) | rendered as label rows (date, sender, label, category); set in the view options menu |
| Search of mail not yet synced | no provider-side fallback search |
| Sender popover with `/contacts/summary` | endpoint exists, no UI yet |
| Connection test before saving an IMAP account | `POST /accounts/test` exists; the form still creates the account and shows live status |
| Mailbox role overrides UI | API only |

## Checks

`npm run lint && npm run check && npm test && npm run build` (CI job `check`), and `npm run e2e` (Playwright against an in-browser mock of the API, CI job `e2e`). Locally, point `PW_CHROMIUM` at an installed Chromium to skip `npx playwright install`.

### Mail that has its own dark theme

The server keeps the `@media (prefers-color-scheme: dark)` rules of a message's style sheets (selectors limited to a plain character set, declarations cleaned like inline styles, 20 KB at most) in a trailing `<style data-mael-dark>`. In a dark app theme the reader applies them and draws the message on the app background; in a light theme they are dropped. Mail without such rules keeps the white card (or the app colours when it has no styling at all). Bodies stored before this change get the rules the next time they are fetched. A dark theme rarely covers everything, so `fillDarkGaps` (web `darkmode.ts`, Android `DarkFill.kt`) also lightens inline dark text and darkens light backgrounds the message set itself. Fixed-width mail wider than the screen is shrunk with CSS `zoom` (web: `MessageFrame`; Android: `ReaderTouchFrame` measures the page and reloads it shrunk). Fixture: `own-dark-fixed-width.html`.

## M7 additions

- **Smart dark mode** (`lib/mail/darkmode.ts`, `render.ts`): in the dark theme a message is classified as `dark` (its own dark background: shown as is), `simple` (few colours, no pictures or nested layout tables: every colour remapped keeping hue, text lightness 64–94 %, backgrounds 7–30 %, and drawn on the app panel) or `designed` (stays on the light card, now with rounded corners). "View original" in the message undoes the remap for that message. Setting `darkMail` (on by default for new installs; Settings › Appearance). Fixtures in `web/fixtures/dark-mail`, screenshots in `e2e/darkmail.spec.ts`. The old CSS inversion filter is gone.
- **Motion** (`lib/motion`): token-driven helpers. Done slides 24 px to the right; Snooze lifts and slides toward the Snoozed item (`markLeave('snooze')`); new rows fade in from 4 px above with the unread dot popping (`CompactList`, only rows near the viewport; a row coming back through Undo is not "new"); the composer sinks away on close or minimise (`out:sink`) and the Send icon flies out up and right. Reduced motion: a 100 ms fade, no movement. `e2e/motion.spec.ts` checks reduced motion and that no long task (> 50 ms) happens during these.
- **Invitation card** (`InviteCard.svelte`, `lib/mail/invite.ts`): times are converted from the invitation's zone with `Intl` (no zone database shipped); a zone the browser does not know (Outlook's Windows names) shows the written wall-clock time instead.
- **Notifications settings** (`routes/settings/Notifications.svelte`): categories, per-account switches, VIP senders and quiet hours, all synced settings (see `docs/server-api.md` M7).
- **Accessibility**: see `docs/accessibility.md`. The message list is an ARIA grid (`role=grid`/`row`/`gridcell`, `aria-rowcount`/`aria-rowindex` for the virtual window), not a listbox, so rows can hold their own buttons.
