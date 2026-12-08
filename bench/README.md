# Performance benchmarks

One script per budget of `docs/PLAN.md` §9. Results, method and dates live in
[`docs/performance.md`](../docs/performance.md). Everything here is plain Node 22 with no packages;
`windows.mjs` and `android.mjs` need the real device.

| Budget | Script | Where it runs |
|---|---|---|
| Server idle RAM / CPU (5 accounts) | `server-idle.mjs` | next to the server (`--pid`, or `--container` for Docker) |
| Cross-device propagation < 2 s | `propagation.mjs` | anywhere that reaches the server |
| Web initial JS < 200 KB gzipped | `web-bundle.mjs` | after `npm run build` in `web/` |
| Action latency < 50 ms, list scroll | `web/e2e/actions.spec.ts`, `web/e2e/list.spec.ts` | CI (Playwright); they fail over budget |
| Windows idle RAM, cold start | `windows.mjs` | the Windows PC, with the installed app |
| Android cold start, list scroll frames | `android.mjs` | any PC with `adb` and the phone plugged in |

Run a script with `--help` for its options. Every script prints one JSON line per measurement so
results can be pasted into `docs/performance.md`.
