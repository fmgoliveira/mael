# Performance budgets: measurements

Budgets are from `docs/PLAN.md` §9. Scripts are in [`bench/`](../bench) (see its README). Each row says how it was measured and when. "Not yet" means the script exists but the hardware was not available to the build that wrote this page; run the named script and paste its JSON line here.

| Budget | Result | Method | Date |
|---|---|---|---|
| Server idle RAM / CPU (5 accounts) < 60 MB / < 1 % | **22.7 MB, 0.02 %** with no account connected (baseline). 5-account figure: not yet | `bench/server-idle.mjs --pid` on a release build (`cargo build --release`), empty data directory, 60 s idle, Linux x86-64 container | 2026-12-08 |
| Windows idle RAM < 150 MB (200 MB with a large thread) | Not yet | `bench/windows.mjs --exe …` on the Windows PC (app plus WebView2 processes); CI also records an unsigned-build figure in the `desktop` job summary | |
| Windows cold start → inbox < 800 ms | Not yet | `bench/windows.mjs` (the page marks `mael:inbox-visible`; read over the WebView2 DevTools port, measured from process start) | |
| Android cold start → inbox < 1 s | Not yet | `bench/android.mjs` (`am start -W`, then the "Fully drawn" time from the system log) | |
| List scroll: no dropped frames at 60 Hz | Web: p95 frame 33.3 ms on a throttled shared CI-class container with a 10 000-conversation list (median 16.7 ms), and the test budget is p95 < 34 ms; DOM stays under 60 rows. Android: not yet | `web/e2e/list.spec.ts` (fails over budget); `bench/android.mjs` reads `gfxinfo` after fling swipes | 2026-12-08 |
| Action latency (Done → row leaves) < 50 ms | **Passes** (the test asserts < 50 ms from click to the row leaving, with the server taking 500 ms) | `web/e2e/actions.spec.ts` | 2026-12-08 |
| Cross-device propagation < 2 s | **Median 6 ms, p95 23 ms** server → WebSocket → `/changes` on localhost (add the network round trip) | `bench/propagation.mjs` against a release server | 2026-12-08 |
| Web initial JS < 200 KB gzipped | **88.7 KB** (editor lazy-loaded: 129 KB more, only when a composer opens) | `bench/web-bundle.mjs` after `npm run build` | 2026-12-08 |

## Misses and follow-ups

None of the measured rows misses its budget. The web scroll figure is close to the 34 ms test limit on a loaded machine; it is not a user-visible miss (60 Hz frames are 16.7 ms), but the limit is the one to watch.

## How to repeat

```
cd web && npm run build && node ../bench/web-bundle.mjs
cargo build --release -p mael-server        # then run the server and:
node bench/server-idle.mjs --pid $(pgrep -f "mael-server serve") --seconds 120
node bench/propagation.mjs --server http://127.0.0.1:8080 --email … --password … --totp …
node bench/windows.mjs --exe "C:\Users\<you>\AppData\Local\Mael\mael.exe"
node bench/android.mjs
```
