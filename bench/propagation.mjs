// Cross-device propagation: a change made by device A reaches device B (over the WebSocket and
// /changes) in under 2 s. Device A sets a setting through /ops; device B listens on /events and
// fetches /changes, exactly as the apps do. Needs Node 22 (global WebSocket and fetch).
//   node bench/propagation.mjs --server https://mail.example.com --email me@x --password ... --totp 123456 [--runs 20]
// or reuse a token:   MAEL_TOKEN=<access token> node bench/propagation.mjs --server ...
const args = Object.fromEntries(process.argv.slice(2).reduce((a, v, i, all) => (v.startsWith('--') ? [...a, [v.slice(2), all[i + 1] ?? 'true']] : a), []));
if (args.help || !args.server) {
  console.log('usage: propagation.mjs --server URL (--email E --password P --totp C | MAEL_TOKEN=...) [--runs 20]');
  process.exit(args.help ? 0 : 2);
}
const base = args.server.replace(/\/$/, '');
const api = (path, init = {}) => fetch(`${base}/api/v1${path}`, { ...init, headers: { 'content-type': 'application/json', ...(init.headers ?? {}), ...(token ? { authorization: `Bearer ${token}` } : {}) } });
let token = process.env.MAEL_TOKEN;
if (!token) {
  const r = await api('/auth/login', { method: 'POST', body: JSON.stringify({ email: args.email, password: args.password, totp: args.totp, device_name: 'bench', platform: 'web' }) });
  if (!r.ok) throw new Error(`login failed: ${r.status}`);
  token = (await r.json()).access_token;
}
const runs = Number(args.runs ?? 20);
const ws = new WebSocket(`${base.replace(/^http/, 'ws')}/api/v1/events`);
let waiting = null;
ws.onmessage = (m) => {
  const ev = JSON.parse(m.data);
  if (ev.t === 'state' && waiting) waiting(ev);
};
await new Promise((res, rej) => {
  ws.onopen = () => (ws.send(JSON.stringify({ token })), res());
  ws.onerror = rej;
});
await new Promise((r) => setTimeout(r, 500)); // let the initial state event pass
const times = [];
for (let i = 0; i < runs; i++) {
  const stamp = new Promise((res) => (waiting = res));
  const t0 = performance.now();
  const op = { id: `bench-${Date.now()}-${i}`, op: 'set_setting', key: 'bench.propagation', value: i };
  const r = await api('/ops', { method: 'POST', body: JSON.stringify({ ops: [op] }) });
  if (!r.ok) throw new Error(`ops failed: ${r.status} ${await r.text()}`);
  await stamp;
  await api('/changes?since=0&limit=1'); // what the app does next
  times.push(performance.now() - t0);
  await new Promise((r) => setTimeout(r, 400)); // the server spaces events 250 ms apart
}
await api('/ops', { method: 'POST', body: JSON.stringify({ ops: [{ id: `bench-clean-${Date.now()}`, op: 'set_setting', key: 'bench.propagation', value: null }] }) });
ws.close();
times.sort((a, b) => a - b);
const p = (q) => +times[Math.min(times.length - 1, Math.floor(times.length * q))].toFixed(0);
console.log(JSON.stringify({ budget: 'cross-device propagation', runs, median_ms: p(0.5), p95_ms: p(0.95), max_ms: p(1), limit_ms: 2000, pass: p(0.95) < 2000 }));
ws.close();
process.exit(p(0.95) < 2000 ? 0 : 1);
