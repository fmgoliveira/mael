# ADR 0005: Web UI framework (D5)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D5, §5.1, §9

## Context

The web app and the Windows app should share one UI codebase. The initial JavaScript budget is under 200 KB gzipped, with the editor lazy-loaded.

## Decision

Svelte 5 (runes) with Vite and strict TypeScript. The same build is served by the server and loaded by the Tauri shell. Styling uses CSS custom properties generated from `design/tokens.json`.

## Consequences

- Small runtime and built-in transitions help the motion and size goals.
- A smaller ecosystem than React; some components (virtual list, editor bindings) need thin wrappers.
- Tiptap (ProseMirror) is framework-agnostic and is used for the composer, so the editor does not depend on this choice.
- Android reuses the editor bundle in a WebView (ADR 0007).

## Alternatives considered

- **React:** bigger ecosystem and hiring pool, but a heavier runtime and more re-render tuning for long lists.
- **Solid:** similar footprint, smaller community and tooling.
- **Native Rust UI (Slint, iced, GPUI):** see ADR 0006.
