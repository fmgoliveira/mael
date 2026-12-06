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
- **Shortcuts.** One `commands` list feeds the key handler, the `?` cheat sheet and the palette. Typing in inputs, the editor or any compose window disables everything except `Ctrl+K` and `Ctrl+Shift+D`. Presets: `mael` (Spark-like, default), `gmail`, `spark`.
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

## Not available yet

| Feature | Missing |
|---|---|
| Snooze, Send later | `snooze`, `send_at` and `cancel_send` ops (M4) |
| Signature image upload, rich signature editor | only HTML source for now |
| Saved-view grouping (`group_by`) | stored, not rendered; only `sort` applies |
| Search of mail not yet synced | no provider-side fallback search |
| Sender popover with `/contacts/summary` | endpoint exists, no UI yet |
| Connection test before saving an IMAP account | `POST /accounts/test` exists; the form still creates the account and shows live status |
| Mailbox role overrides UI | API only |

## Checks

`npm run lint && npm run check && npm test && npm run build` (CI job `check`), and `npm run e2e` (Playwright against an in-browser mock of the API, CI job `e2e`). Locally, point `PW_CHROMIUM` at an installed Chromium to skip `npx playwright install`.

### Mail that has its own dark theme

The server keeps the `@media (prefers-color-scheme: dark)` rules of a message's style sheets (selectors limited to a plain character set, declarations cleaned like inline styles, 20 KB at most) in a trailing `<style data-mael-dark>`. In a dark app theme the reader applies them and draws the message on the app background; in a light theme they are dropped. Mail without such rules keeps the white card (or the app colours when it has no styling at all). Bodies stored before this change get the rules the next time they are fetched.
