# desktop

Tauri 2 shell for Windows that wraps the web UI. See [`docs/desktop.md`](../docs/desktop.md) for how it works, how to build it and how releases and updates are set up.

```
npm ci && npm run tauri dev
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```
