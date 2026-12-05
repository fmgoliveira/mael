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
- **Settings are per device** (localStorage). The server has no `set_setting` yet.
- **Tokens at rest.** Access and refresh tokens live in `localStorage` so every tab and reloads share one session; the CSP and the absence of any third-party script are the mitigation. See `lib/auth/storage.ts`.

## Not available yet (server work needed)

| Feature | Missing on the server |
|---|---|
| Attachments and pasted images in the composer | upload endpoint and `Draft` attachments (buttons are disabled with a tooltip) |
| Snooze, Send later | `snooze`, `send_at` and `cancel_send` ops |
| Labels on IMAP accounts | provider label support |
| Connection test before saving an account, error detail | `POST /accounts/test`, `status_detail` on `Account`. The form instead creates the account and shows its live status, offering "Remove and try again" on a rejected login |
| Mailbox role overrides | account PATCH only takes `name` and `color` |
| Settings sync across devices | `set_setting` op |

## Checks

`npm run lint && npm run check && npm test && npm run build` (CI job `check`), and `npm run e2e` (Playwright against an in-browser mock of the API, CI job `e2e`). Locally, point `PW_CHROMIUM` at an installed Chromium to skip `npx playwright install`.
