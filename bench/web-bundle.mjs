// Web initial JS: gzipped size of everything index.html loads up front (module scripts and their
// static imports), against the 200 KB budget. Run `npm run build` in web/ first.
import { readFileSync, existsSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), '../web/dist');
if (!existsSync(join(dist, 'index.html'))) {
  console.error(`No build in ${dist}: run "npm run build" in web/ first.`);
  process.exit(2);
}
const html = readFileSync(join(dist, 'index.html'), 'utf8');
const seen = new Set();
const queue = [...html.matchAll(/<(?:script[^>]+src|link[^>]+rel="modulepreload"[^>]+href)="([^"]+\.js)"/g)].map((m) => m[1]);
const importRe = /(?:^|[^.\w])(?:import|export)\s*(?:[^'"()]*?from\s*)?["'](\.[^"']+\.js)["']/g;
let bytes = 0;
let gz = 0;
while (queue.length) {
  const ref = queue.shift().replace(/^\//, '');
  if (seen.has(ref)) continue;
  seen.add(ref);
  const file = join(dist, ref);
  if (!existsSync(file)) continue;
  const src = readFileSync(file);
  bytes += src.length;
  gz += gzipSync(src, { level: 9 }).length;
  for (const m of src.toString('utf8').matchAll(importRe)) queue.push(join(dirname(ref), m[1]));
}
const budget = 200 * 1024;
console.log(JSON.stringify({ budget: 'web initial JS', files: seen.size, raw_kb: +(bytes / 1024).toFixed(1), gzip_kb: +(gz / 1024).toFixed(1), limit_kb: 200, pass: gz < budget }));
process.exit(gz < budget ? 0 : 1);
