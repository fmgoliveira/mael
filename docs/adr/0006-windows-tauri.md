# ADR 0006: Windows client on Tauri 2 (D6)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D6, §5.2, §9

## Context

The Windows app must be far lighter than Spark (300 MB+ RAM). HTML mail and a rich composer need a browser engine regardless of the shell.

## Decision

Tauri 2 (Rust core plus WebView2) wrapping the shared Svelte UI. The Rust side owns a local SQLite cache, tray, native notifications, `mailto:` handling, auto-update and window management.

## Consequences

- Target 80–150 MB RAM across all processes (budget: under 150 MB idle).
- One UI codebase for web and Windows; desktop-only features go through Tauri commands behind a small adapter.
- Depends on the WebView2 runtime, which ships with current Windows 10/11.
- Cold start from local cache must meet the 800 ms budget; this is verified in M5.

## Alternatives considered

- **Electron:** same web UI, but bundles Chromium (200 MB+ per app).
- **Native Rust UI (Slint, iced, GPUI):** still needs WebView2 for HTML mail, and doubles the UI work.
- **Web app only (PWA):** no tray, no native toasts, no `mailto:` registration.
