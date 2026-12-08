# Contributing to Mael

Thanks for wanting to help. Mael is a small project with a deliberate scope, so a short chat before a big change saves everyone time.

## Before you start

- **Bugs and small fixes**: open a PR directly, or an issue first if you are unsure.
- **Features**: open an issue and describe the problem first. Check the [non-goals](README.md#non-goals) and the [ADRs](docs/adr/README.md); changes that contradict [docs/PLAN.md](docs/PLAN.md) need the plan updated in the same discussion.
- **Security problems**: do not open a public issue, see [SECURITY.md](SECURITY.md).

Read [docs/PLAN.md](docs/PLAN.md) (architecture, data model, sync protocol) and, for UI work, [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md). [CLAUDE.md](CLAUDE.md) holds the same ground rules in short form and applies to humans too.

## Ground rules

1. **New dependencies need a discussion first** (crate, npm package, Gradle library, GitHub Action, Docker base image). Say what it is, its licence (must be compatible with AGPL-3.0), size, and why the standard library or an existing dependency is not enough.
2. One issue, one branch, one PR. Title `<area>: <what>`, for example `server: IMAP initial sync`. Say `Closes #N` and how you tested.
3. Keep PRs reviewable (about 800 changed lines, excluding generated files and lockfiles). Split larger work.
4. No secrets or real mail in the repository. Configuration comes from environment variables documented in `deploy/.env.example`. Test data uses fictional names and `example.*` / `.test` domains.
5. Never weaken or skip a test, or disable a lint, to get green.
6. Never log mail content, tokens or passwords.

## Repository layout

```
server/      Rust workspace: mael-server (bin) + crates (core, store, sync, providers, mime, search, push)
crates/      mael-proto: shared API types (serde); generates TypeScript types
web/         Svelte 5 + Vite + TypeScript (also the Tauri frontend)
desktop/     Tauri 2 shell for Windows
android/     Kotlin + Jetpack Compose app
design/      tokens.json and generators (CSS variables, Kotlin theme), brand assets
deploy/      Dockerfile, docker-compose.yml, nginx example, .env.example
docs/        plan, design system, ADRs, setup guides
```

## Checks to run before opening a PR

| Area | Command |
|---|---|
| Rust | `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test` (repo root; toolchain pinned in `rust-toolchain.toml`) |
| Web | `npm run lint && npm run check && npm test && npm run build` (in `web/`, Node 22) |
| Android | `./gradlew lint testDebugUnitTest assembleDebug` (in `android/`) |
| Desktop | see [docs/desktop.md](docs/desktop.md) |
| Tokens | `node design/generate.mjs --check` (fails if generated files are stale; edit `design/tokens.json`, then run without `--check`) |

CI runs the same commands for the areas your PR touches.

## Conventions

- **Rust**: edition 2021, `thiserror` in libraries, `anyhow` only in the binary, `tracing` for logs, tokio for async. Public functions get doc comments.
- **API**: JSON, `snake_case`, versioned under `/api/v1`. Every shape lives in `mael-proto`; never define an API type in only one client.
- **Web**: Svelte 5 runes, TypeScript strict, colours, sizes, radii, durations and easings come from design tokens (never hard-code a hex value or a pixel size that has a token). Components live in `web/src/lib/components/<Name>.svelte` and are named after design-system components.
- **UI**: no native form controls (selects, date and time pickers); use the themed components. Keyboard reachable, visible focus ring, text contrast 4.5:1, `prefers-reduced-motion` respected, 44 px touch targets on mobile.
- **Android**: Compose with Material 3 primitives themed by the generated `MaelTheme`; no XML layouts.
- **Privacy**: mail HTML is untrusted. It is sanitised on the server and rendered only in a sandboxed iframe or WebView without scripts.

## Commits and pull requests

- Write commit messages in the imperative ("Fix thread count after snooze").
- Fill in the pull request template. Screenshots (light and dark) help for any UI change.
- By submitting a contribution you agree it is licensed under [AGPL-3.0-only](LICENSE), the same as the project. There is no CLA.
- Be patient: this is maintained in spare time.

## Code of Conduct

Taking part means following the [Code of Conduct](CODE_OF_CONDUCT.md).
