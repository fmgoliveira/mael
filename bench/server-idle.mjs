// Server idle memory and CPU. Samples the process for a while and reports resident memory and
// average CPU over the window.
//   node bench/server-idle.mjs --pid 1234 [--seconds 120]
//   node bench/server-idle.mjs --container mael [--seconds 120]      (Docker; uses `docker stats`)
// Budget (5 accounts connected, nothing syncing): < 60 MB RSS, < 1 % of one core.
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

const args = Object.fromEntries(process.argv.slice(2).reduce((a, v, i, all) => (v.startsWith('--') ? [...a, [v.slice(2), all[i + 1] ?? 'true']] : a), []));
if (args.help || (!args.pid && !args.container)) {
  console.log('usage: server-idle.mjs (--pid N | --container NAME) [--seconds 120]');
  process.exit(args.help ? 0 : 2);
}
const seconds = Number(args.seconds ?? 120);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function procSample(pid) {
  const stat = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' ');
  const ticks = Number(stat[11]) + Number(stat[12]); // utime + stime
  const rss = Number(readFileSync(`/proc/${pid}/status`, 'utf8').match(/VmRSS:\s+(\d+)/)[1]) / 1024;
  return { ticks, rss };
}
function dockerSample(name) {
  const [cpu, mem] = execFileSync('docker', ['stats', '--no-stream', '--format', '{{.CPUPerc}} {{.MemUsage}}', name], { encoding: 'utf8' }).trim().split(' ');
  const m = /([\d.]+)\s*(KiB|MiB|GiB)/.exec(mem);
  return { cpu: parseFloat(cpu), rss: parseFloat(m[1]) * { KiB: 1 / 1024, MiB: 1, GiB: 1024 }[m[2]] };
}

const rss = [];
let cpu = 0;
if (args.pid) {
  const hz = Number(execFileSync('getconf', ['CLK_TCK'], { encoding: 'utf8' }));
  const first = procSample(args.pid);
  const t0 = Date.now();
  for (let i = 0; i < seconds; i++) {
    await sleep(1000);
    rss.push(procSample(args.pid).rss);
  }
  const last = procSample(args.pid);
  cpu = ((last.ticks - first.ticks) / hz / ((Date.now() - t0) / 1000)) * 100;
} else {
  const cpus = [];
  for (let i = 0; i < Math.max(3, Math.floor(seconds / 3)); i++) {
    const s = dockerSample(args.container);
    rss.push(s.rss);
    cpus.push(s.cpu);
    await sleep(3000);
  }
  cpu = cpus.reduce((a, b) => a + b, 0) / cpus.length;
}
const max = Math.max(...rss);
const avg = rss.reduce((a, b) => a + b, 0) / rss.length;
console.log(JSON.stringify({ budget: 'server idle', seconds, rss_avg_mb: +avg.toFixed(1), rss_max_mb: +max.toFixed(1), cpu_pct: +cpu.toFixed(2), limit: '60 MB / 1 %', pass: max < 60 && cpu < 1 }));
