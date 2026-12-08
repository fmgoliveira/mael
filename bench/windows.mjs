// Windows app: idle memory (all processes of the app, WebView2 included) and cold start to the
// inbox being on screen. Run on the Windows PC with the app installed and signed in:
//   node bench/windows.mjs --exe "C:\Users\me\AppData\Local\Mael\mael.exe" [--runs 5] [--idle-seconds 60]
// Cold start: the app is started with WebView2 remote debugging on, and the page's own
// `mael:inbox-visible` mark (first rows painted from the local cache) is read over the DevTools
// protocol; the time is measured from the process start. Budgets: < 800 ms; idle < 150 MB.
import { spawn, execFileSync } from 'node:child_process';

const args = Object.fromEntries(process.argv.slice(2).reduce((a, v, i, all) => (v.startsWith('--') ? [...a, [v.slice(2), all[i + 1] ?? 'true']] : a), []));
if (args.help || !args.exe) {
  console.log('usage: windows.mjs --exe PATH [--runs 5] [--idle-seconds 60]');
  process.exit(args.help ? 0 : 2);
}
const runs = Number(args.runs ?? 5);
const idleSeconds = Number(args['idle-seconds'] ?? 60);
const port = 9222;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (script) => execFileSync('powershell', ['-NoProfile', '-Command', script], { encoding: 'utf8' }).trim();

function treeMemory(rootPid) {
  // The app plus every descendant (WebView2 helpers), in MB.
  const out = ps(`$all = Get-CimInstance Win32_Process; $ids = @(${rootPid}); do { $n = $ids.Count; $ids = @($ids + ($all | Where-Object { $ids -contains $_.ParentProcessId } | ForEach-Object { $_.ProcessId }) | Select-Object -Unique) } while ($ids.Count -gt $n); $p = Get-Process -Id $ids -ErrorAction SilentlyContinue; "{0} {1} {2}" -f (($p | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB), (($p | Measure-Object WorkingSet64 -Sum).Sum / 1MB), $p.Count`);
  const [priv, ws, n] = out.split(' ').map(Number);
  return { private_mb: +priv.toFixed(0), working_set_mb: +ws.toFixed(0), processes: n };
}
function startedAt(pid) {
  return Number(ps(`[DateTimeOffset]::new((Get-Process -Id ${pid}).StartTime).ToUnixTimeMilliseconds()`));
}
async function cdpEval(expression) {
  const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  const page = targets.find((t) => t.type === 'page');
  if (!page) return null;
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => ((ws.onopen = res), (ws.onerror = rej)));
  const result = await new Promise((res) => {
    ws.onmessage = (m) => {
      const d = JSON.parse(m.data);
      if (d.id === 1) res(d.result?.result?.value ?? null);
    };
    ws.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression, returnByValue: true } }));
  });
  ws.close();
  return result;
}
function stop(pid) {
  try {
    execFileSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
  } catch {
    /* already gone */
  }
}

const starts = [];
let idle = null;
for (let i = 0; i < runs; i++) {
  const child = spawn(args.exe, [], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }, stdio: 'ignore', detached: true });
  const t0 = startedAt(child.pid);
  let ms = null;
  for (let k = 0; k < 100 && ms === null; k++) {
    await sleep(200);
    try {
      ms = await cdpEval(`(() => { const m = performance.getEntriesByName('mael:inbox-visible')[0]; return m ? Math.round(performance.timeOrigin + m.startTime) : null; })()`);
    } catch {
      /* the page is not up yet */
    }
  }
  if (ms !== null) starts.push(ms - t0);
  console.log(JSON.stringify({ run: i + 1, inbox_visible_ms: ms === null ? null : ms - t0 }));
  if (i === runs - 1) {
    await sleep(idleSeconds * 1000);
    idle = treeMemory(child.pid);
  }
  stop(child.pid);
  await sleep(2000);
}
starts.sort((a, b) => a - b);
const median = starts.length ? starts[starts.length >> 1] : null;
console.log(JSON.stringify({ budget: 'windows cold start', runs: starts.length, median_ms: median, max_ms: starts.at(-1) ?? null, limit_ms: 800, pass: median !== null && median < 800 }));
console.log(JSON.stringify({ budget: 'windows idle RAM', after_s: idleSeconds, ...idle, limit_mb: 150, pass: idle !== null && idle.working_set_mb < 150 }));
