# Windows app (M5)

A Tauri 2 shell around the web UI. The page does the mail work; the shell owns what a browser
cannot: the SQLite cache, the tray, toasts with buttons, `mailto:` links, extra windows, start on
login and self-update. Code: `desktop/` (its own Cargo workspace and lockfile, so the server build
never compiles Tauri).

```
desktop/
  cache/       mael-desktop-cache: SQLite cache (sqlx), no Tauri, fully unit-tested
  src-tauri/   the app: commands, tray, toasts, links, pop-outs, updater
  package.json only @tauri-apps/cli; the web bundle has no Tauri npm package
```

## Running it

Needs Rust 1.97 (see `rust-toolchain.toml`), Node 22 and WebView2 (part of Windows 10/11).

```
cd desktop
npm ci
npm run tauri dev      # starts the web dev server and the app
npm run tauri build    # NSIS and MSI installers in desktop/target/release/bundle (unsigned)
```

First start asks for the server address (checked against `/api/v1/health`) and then signs in as
on the web. The address can be changed from the sign-in screen.

### Server setting

The window is served from `http://tauri.localhost`, a different origin from your server, so the
server has to allow it. In `deploy/.env.example` terms:

```
MAEL_CORS_ORIGINS=http://tauri.localhost,tauri://localhost
```

Empty by default (the web UI needs none). Nothing is allowed by wildcard. With `npm run tauri dev` the window is served by the Vite dev server, so add `http://localhost:5173` too; a missing origin shows up as "No Mael server answered at that address" on the first screen.

## How it fits together

- **Store.** `web/src/lib/store/tauri.ts` implements the web `Store` over Rust commands
  (`cache_*`). Rows cross the bridge as JSON text. `openStore()` picks it when running in the
  shell and falls back to IndexedDB if the commands fail. Cache file: `cache-<server>.db` in the
  app data folder, one per server address.
- **Offline reading.** Message bodies are cached too (`getBody`/`putBody` on the store). The
  budget is a setting (default 2 GB); the least recently read bodies go first, headers and
  threads are never evicted. A body that was evicted downloads again when opened.
- **Windows.** Pop-out composer and conversation are the same web app in a new window
  (`?popout=compose|thread`). Each window runs its own sync engine on the shared cache; the op
  queue already coordinates tabs with a Web Lock and a `BroadcastChannel`, which work across
  windows of one WebView2 profile.
- **Tray.** Left click opens, right click has Open / New message / Quit. The icon shows the unread
  count (`9+` above nine, drawn in `badge.rs`). Closing the window hides it to the tray (setting).
- **Toasts.** For new People and Invitations mail (not muted, not held by the Gatekeeper, not a
  snooze waking up), only while the window is not focused. Buttons: Done, Mark read, Reply. Done
  and Mark read are sent as ops by the hidden window's JavaScript, so nothing opens. Toasts are
  made with `tauri-winrt-notification`: `tauri-plugin-notification` cannot show buttons on desktop.
- **mailto.** The installer registers the `mailto` scheme. Windows still asks which app should
  handle it: choose Mael under *Settings → Apps → Default apps → Choose defaults by link type*.
- **Updates.** See below.

## Releases and updates

`release.yml` runs on a `v*` tag, builds the app on a Windows runner, signs the update artifact,
and publishes `Mael_<version>_x64-setup.exe`, its `.sig`, the MSI and `latest.json` to the GitHub
release. The app checks `releases/latest/download/latest.json` 20 s after start and then daily; a
banner offers "Update", then "Restart to update". A tag with a hyphen (`v0.1.0-rc1`) is published as
a prerelease, so it can be used as a dry run without becoming the version users are offered.

One-time setup (Francisco):

1. `cd desktop && npx tauri signer generate -w mael-updater.key` (choose a password).
2. Repo secrets: `TAURI_SIGNING_PRIVATE_KEY` (the file's content) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Repo variable: `MAEL_UPDATER_PUBKEY` (the `.pub` content,
   not secret; it is compiled into the app).
3. Keep the private key safe: without it installed apps can never be updated.

Builds without `MAEL_UPDATER_PUBKEY` (CI builds, local builds) never check for updates.

### Code signing

The installers are **unsigned**, so Windows SmartScreen warns on first run ("More info → Run
anyway"). Update artifacts are signed with the updater key above, which is separate. Options for an
Authenticode certificate, roughly: Azure Trusted Signing (about 10 USD a month, needs an eligible
identity and business verification), or a standard OV certificate from a CA (about 100–250 USD a
year; SmartScreen reputation builds slowly), or EV (about 250–500 USD a year; instant reputation,
needs a hardware token). Not decided; it is a question for Francisco.

## Dragging attachments out

An attachment chip in a message can be dragged to Explorer, the desktop or another app. The page fetches the file when the
pointer is over the chip (files up to 25 MB; bigger ones on the first press, with the chip shown busy meanwhile) and hands
the bytes to `drag_prepare`, which writes `%TEMP%\mael-drag\<message>\<attachment>\<name>` (sanitised, with the web mark).
`dragstart` calls `drag_start`, which starts the OS drag with the `drag` crate (Windows only). A drag that starts before the file
is ready is cancelled with a "Preparing file, try again" toast, never waited for. Files older than an hour are deleted at
start, the whole folder on exit. Browsers cannot do this: the attachment URL needs the session token.

## Memory budget

Target: under 150 MB idle across the app and its WebView2 processes. `desktop.yml` starts the built
app on a Windows runner and writes the number to the job summary (at the sign-in screen, so it is
a lower bound). Tactics in place: one WebView, a 3-connection SQLite pool, the editor loaded on
demand, body cache capped, pop-out windows closed when done. Heavy work while hidden is handled by
WebView2 pausing a hidden page; the sync socket stays connected.

## Not done in M5

- Mica/acrylic: the UI draws opaque token backgrounds, so the effect would be invisible.
- Dragging an attachment out to Explorer needs a native drag-source crate (`drag`), not approved.
  Dropping files from Explorer into the composer works (`dragDropEnabled: false`, so the page gets
  normal HTML5 drops).
- Not exercised on a real Windows machine from this environment: toasts, installers, the `mailto`
  registration and the updater. The PR has a manual checklist.
