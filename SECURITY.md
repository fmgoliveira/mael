# Security policy

Mael handles email and the credentials that reach it, so security reports are taken seriously.

## Supported versions

Only the latest release (`v0.x`) receives security fixes.

## Reporting a vulnerability

**Please do not open a public issue.** Use GitHub's private reporting instead:
[Report a vulnerability](https://github.com/fmgoliveira/mael/security/advisories/new).

Include what you found, how to reproduce it, the affected version and component (server, web, Windows, Android), and the impact you see. Do not include real mail content or credentials.

You can expect an acknowledgement within a few days and a fix or a plan within a reasonable time. This is a one-person project, so there is no bug bounty, but reporters are credited in the advisory unless they prefer not to be.

## Scope

In scope: the server and its API, authentication (password, TOTP, sessions), secret storage, mail HTML sanitisation and the sandboxed renderer, the image proxy, the Windows and Android clients, and the Docker and nginx example configuration.

Out of scope: vulnerabilities in your own reverse proxy or host, problems that need an already-compromised device or `MAEL_MASTER_KEY`, and issues in third-party services (Google, Microsoft, Firebase).

## Hardening notes for operators

- Keep the container port bound to `127.0.0.1` and put TLS in front (see [docs/deploy.md](docs/deploy.md)). Enable `MAEL_TRUST_PROXY` only behind such a proxy.
- Back up `MAEL_MASTER_KEY` separately from your data.
- Keep `.env` out of version control and out of backups that others can read.
