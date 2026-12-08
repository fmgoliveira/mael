// Android: cold start to the inbox and list scrolling. Needs `adb` on the PATH and the phone
// unlocked and plugged in, with the app installed and signed in.
//   node bench/android.mjs [--package app.mael] [--runs 10] [--swipes 40]
// Cold start: the app reports `reportFullyDrawn()` when the first rows are on screen; the time is
// read from the system log ("Fully drawn ... +NNNms"). Budget: < 1000 ms. Scrolling: gfxinfo's
// frame statistics after a series of fling swipes. Budget: no dropped frames (janky frames
// reported as a share of all frames).
import { execFileSync } from 'node:child_process';

const args = Object.fromEntries(process.argv.slice(2).reduce((a, v, i, all) => (v.startsWith('--') ? [...a, [v.slice(2), all[i + 1] ?? 'true']] : a), []));
if (args.help) {
  console.log('usage: android.mjs [--package app.mael] [--runs 10] [--swipes 40]');
  process.exit(0);
}
const pkg = args.package ?? 'app.mael';
const runs = Number(args.runs ?? 10);
const swipes = Number(args.swipes ?? 40);
const adb = (...a) => execFileSync('adb', a, { encoding: 'utf8', maxBuffer: 64 << 20 });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const model = adb('shell', 'getprop', 'ro.product.model').trim();
const component = adb('shell', 'cmd', 'package', 'resolve-activity', '--brief', pkg).trim().split('\n').pop();
const fully = [];
const total = [];
for (let i = 0; i < runs; i++) {
  adb('shell', 'am', 'force-stop', pkg);
  adb('logcat', '-c');
  await sleep(1500);
  const out = adb('shell', 'am', 'start', '-W', '-n', component);
  total.push(Number(/TotalTime:\s*(\d+)/.exec(out)?.[1] ?? NaN));
  let ms = NaN;
  for (let k = 0; k < 40 && Number.isNaN(ms); k++) {
    await sleep(250);
    const log = adb('logcat', '-d', '-s', 'ActivityTaskManager:I');
    const m = /Fully drawn [^\n]*\+(?:(\d+)s)?(\d+)ms/.exec(log);
    if (m) ms = Number(m[1] ?? 0) * 1000 + Number(m[2]);
  }
  fully.push(ms);
  console.log(JSON.stringify({ run: i + 1, first_frame_ms: total[i], inbox_ms: ms }));
}
const med = (v) => [...v].filter(Number.isFinite).sort((a, b) => a - b)[Math.floor(v.filter(Number.isFinite).length / 2)];
console.log(JSON.stringify({ budget: 'android cold start', device: model, runs, first_frame_median_ms: med(total), inbox_median_ms: med(fully), limit_ms: 1000, pass: med(fully) < 1000 }));

// Scrolling: flings up and down in the list.
const size = /(\d+)x(\d+)/.exec(adb('shell', 'wm', 'size'));
const [w, h] = [Number(size[1]), Number(size[2])];
adb('shell', 'dumpsys', 'gfxinfo', pkg, 'reset');
for (let i = 0; i < swipes; i++) {
  const down = i % 4 === 3; // mostly forward, sometimes back
  const [y1, y2] = down ? [h * 0.3, h * 0.75] : [h * 0.75, h * 0.3];
  adb('shell', 'input', 'swipe', String(w / 2), String(Math.round(y1)), String(w / 2), String(Math.round(y2)), '120');
  await sleep(450);
}
const gfx = adb('shell', 'dumpsys', 'gfxinfo', pkg);
const num = (re) => Number(re.exec(gfx)?.[1] ?? NaN);
const frames = num(/Total frames rendered:\s*(\d+)/);
const janky = num(/Janky frames:\s*(\d+)/);
console.log(
  JSON.stringify({
    budget: 'android list scroll',
    device: model,
    frames,
    janky,
    janky_pct: +((janky / frames) * 100).toFixed(2),
    p50_ms: num(/50th percentile:\s*(\d+)ms/),
    p90_ms: num(/90th percentile:\s*(\d+)ms/),
    p95_ms: num(/95th percentile:\s*(\d+)ms/),
    p99_ms: num(/99th percentile:\s*(\d+)ms/),
    limit: 'p95 under the frame interval (16 ms at 60 Hz)',
  }),
);
