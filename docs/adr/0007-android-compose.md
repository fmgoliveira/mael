# ADR 0007: Android client in Kotlin and Compose (D7)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D7, §5.3

## Context

Swipe actions, predictive back, shared-element transitions and battery behaviour are central to the daily experience on the phone.

## Decision

A native Android app in Kotlin with Jetpack Compose and Material 3 primitives, themed from generated tokens (`MaelTheme`). Room caches data, WorkManager handles background fetch. Message bodies and the composer run in a sandboxed WebView that reuses the web editor bundle, so outgoing HTML is identical across clients.

## Consequences

- Best gesture, animation and battery feel.
- A second UI to build and keep consistent; tokens, shared API types and the design system are the contract.
- Kotlin API types are generated in the Android data-layer issue.
- Francisco needs a development setup guide (Android Studio, emulator); it is written in M6.

## Alternatives considered

- **Tauri 2 Android:** one UI for everything, but weaker gestures and a younger mobile toolchain.
- **Flutter or React Native:** a third UI stack with no reuse of the web UI.
