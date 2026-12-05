# web

Svelte 5 (runes) + Vite + strict TypeScript. The same build is served by `mael-server` at `/` and loaded by the Tauri shell.

```
npm ci
npm run dev        # http://localhost:5173, proxies /api to 127.0.0.1:8080 (a running mael-server)
npm run lint && npm run check && npm test && npm run build
npm run e2e        # Playwright smoke tests (needs `npx playwright install chromium` once)
```

Generated, do not edit: `src/styles/tokens.css` (`node design/generate.mjs`) and `src/lib/proto/` (`cargo test -p mael-proto`).
See `docs/web.md` for the architecture of the client.
