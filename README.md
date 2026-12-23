<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/brand/svg/logo-dark.svg">
    <img src="design/brand/svg/logo-light.svg" alt="Mael" height="72">
  </picture>
</p>

<p align="center">
  <b>A self-hosted unified inbox for Windows, Android and the web.</b><br>
  Gmail, Microsoft 365 / Outlook and any IMAP account in one fast, calm, keyboard-first client.
</p>

<p align="center">
  <a href="docs/media/mael-three-bars.mp4">
    <img src="docs/media/mael-three-bars-poster.jpg" alt="Watch the Mael film (52 seconds, with sound)" width="900">
  </a>
</p>

Mael is a personal-scale replacement for Spark, inspired by Spark and Notion Mail and built to stay light on RAM and CPU. One small Rust server talks to your mail providers and keeps everything in sync; the web app, the Windows app and the Android app are thin, fast clients of that server.

> **Status:** version 1.0. It is used daily by its author. Single user per server, no AI features, by design (see [Non-goals](#non-goals)). This is a personal project: there are no support promises, though issues and pull requests are welcome.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/inbox-dark.png">
    <img src="docs/images/inbox-light.png" alt="Mael's unified inbox with smart categories" width="900">
  </picture>
</p>

## Features

- **Unified inbox** across Gmail (Gmail API), Microsoft 365 / Outlook.com (Graph) and generic IMAP/SMTP.
- **Smart inbox**: People, Invitations, Notifications and Newsletters are grouped automatically; pin what matters; **Done** instead of archive.
- **Productivity**: send later with undo, snooze, follow-up reminders, rules, a Gatekeeper for unknown senders, one-click unsubscribe, a command palette.
- **Calendar invites** shown as event cards with RSVP (not a full calendar).
- **Instant sync**: read on your phone, read on your PC within about a second. Drafts, signatures, snoozes, pins and settings follow you.
- **Fast search** over everything the server holds (Tantivy full-text index).
- **Private by default**: remote images go through your own proxy, mail HTML is sanitised on the server and rendered only in a sandboxed frame without scripts, secrets are sealed at rest, no tracking pixels.
- **Three clients, one design**: Svelte web UI (also the Windows app through Tauri 2) and a native Android app (Kotlin and Compose), with light and dark themes, comfortable / cozy / compact density and smart dark mode for HTML mail.

<p align="center">
  <img src="docs/images/densities.png" alt="Three list densities: compact, cozy and comfortable" width="800">
</p>

## Get it running

**Server** (Docker, one container, one volume). Mael ships no reverse proxy: you put your own nginx in front, and an example config is included.

```sh
git clone https://github.com/fmgoliveira/mael.git && cd mael/deploy
cp .env.example .env            # set MAEL_MASTER_KEY (openssl rand -base64 32) and MAEL_PUBLIC_URL
docker compose up -d --build
docker compose exec -it mael-server mael-server user create --email you@example.com
```

Then follow the [deployment guide](docs/deploy.md) for nginx, TLS, backups and updates, and connect your mail accounts:

- [Gmail / Google Workspace](docs/setup-google.md) (your own Google OAuth app, or IMAP with an app password)
- [Microsoft 365 / Outlook.com](docs/setup-microsoft.md)

**Clients**

| Client | Get it | Guide |
|---|---|---|
| Web | Served by your server at `MAEL_PUBLIC_URL` | [docs/web.md](docs/web.md) |
| Windows | Installer from [Releases](https://github.com/fmgoliveira/mael/releases); it updates itself | [docs/desktop.md](docs/desktop.md) |
| Android | Signed APK from [Releases](https://github.com/fmgoliveira/mael/releases), or build it yourself | [docs/android-setup.md](docs/android-setup.md) |

Release builds of the server are published as `ghcr.io/fmgoliveira/mael:<tag>` for finished releases (set `MAEL_IMAGE` to use one instead of building).

## Non-goals

- Team or shared-inbox features, AI features, read-receipt tracking, being a mail *server*, iOS and macOS clients.
- Multi-user hosting. The schema is multi-user-ready, but a server serves one owner.

Why each choice was made is recorded in [docs/adr](docs/adr/README.md).

## Documentation

[docs/README.md](docs/README.md) is the index. Highlights: [architecture and plan](docs/PLAN.md), [design system](docs/DESIGN_SYSTEM.md), [server API](docs/server-api.md), [performance budgets](docs/performance.md), [accessibility](docs/accessibility.md).

## Contributing and security

Issues and pull requests are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) first. Please report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md). Everyone taking part is expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Licence

[AGPL-3.0-only](LICENSE). If you run a modified Mael as a network service, you must offer its users the source of your modifications. Bundled fonts and libraries keep their own licences: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

"Mael" and the logo are the author's; the licence covers the code, not the brand.
