# Working on Mael (for Claude / agent threads)

Mael is a self-hosted unified-inbox mail client: Rust server + Svelte web UI (also the Windows app via Tauri 2) + native Android (Kotlin/Compose).
Read these before starting any issue:

- `docs/PLAN.md`: architecture, data model, sync protocol, milestones. The plan is the contract; if an issue conflicts with it, stop and ask.
- `docs/DESIGN_SYSTEM.md` + `design/tokens.json`: every colour, size, radius, duration and easing in UI code comes from tokens. Never hard-code a hex value or a pixel size that has a token.
- The GitHub issue you were given: its **Acceptance criteria** are the definition of done.

## Ground rules

1. **Ask before adding any dependency** (crate, npm package, Gradle library, GitHub Action, Docker base image) unless the issue explicitly lists it under "Approved dependencies". Post the name, version, licence, size and why in your thread and wait.
2. **Ask instead of guessing** when requirements are unclear, when two docs disagree, or when a decision would change the plan. One clear question with your recommended answer.
3. One issue = one branch = one PR. PR title `<area>: <what>` (e.g. `server: IMAP initial sync`), body says `Closes #N`, lists what was tested and how.
4. Keep PRs reviewable: if an issue grows past ~800 changed lines (excluding generated files and lockfiles), split it and say so.
5. No secrets in the repo. Config comes from env vars documented in `deploy/.env.example`.
6. Never weaken a test, skip CI, or disable a lint to get green.

## Repository layout (target)

```
server/            Rust workspace: mael-server (bin) + crates/{core,store,sync,providers/{imap,gmail,graph},mime,search,push}
crates/mael-proto/ shared API types (serde); generates TypeScript types into web/src/lib/proto/
web/               Svelte 5 + Vite + TypeScript (also the Tauri frontend)
desktop/           Tauri 2 shell (src-tauri/)
android/           Gradle project, Kotlin + Jetpack Compose
design/            tokens.json + generators (CSS variables, Kotlin theme)
deploy/            Dockerfile, docker-compose.yml, nginx.example.conf, .env.example
docs/              PLAN.md, DESIGN_SYSTEM.md, adr/, setup guides
```

## Checks to run before opening a PR

| Area | Command |
|---|---|
| Rust | `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test` (from repo root) |
| Web | `npm run lint && npm run check && npm test && npm run build` (in `web/`) |
| Android | `./gradlew lint testDebugUnitTest assembleDebug` (in `android/`) |
| Tokens | `node design/generate.mjs --check` (fails if generated files are stale) |

If a command does not exist yet because its scaffold issue has not landed, say so in the PR.

## Conventions

- Rust: edition 2021; once approved in the scaffold issue: `thiserror` for library errors, `anyhow` only in the binary, `tracing` for logs (never log mail content, tokens or passwords), async via tokio. Public functions get doc comments.
- API: JSON, snake_case fields, versioned under `/api/v1`. Every type lives in `mael-proto`; never define an API shape in only one client.
- Web: Svelte 5 runes, TypeScript strict, CSS custom properties from `tokens.css` only, components in `web/src/lib/components/<Name>.svelte` named after design-system components (`MessageRow`, `CompactList`, `SmartInbox`, `Composer`, …).
- Android: Compose + Material 3 primitives themed by the generated `MaelTheme`; no XML layouts.
- Accessibility: keyboard reachable, visible focus (`accent` ring), text contrast 4.5:1 (tokens already satisfy this), `prefers-reduced-motion` respected.
- Privacy: mail HTML is untrusted. It is sanitized on the server and rendered only in a sandboxed iframe/WebView with no scripts.
