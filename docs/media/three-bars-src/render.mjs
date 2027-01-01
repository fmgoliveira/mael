// Renders the film. Needs Playwright (Chromium) and ffmpeg on the PATH; nothing is installed in the project.
//   node render.mjs stills <dir> <scale> <beat> [beat ...]     single frames, by beat
//   FILM=../shorts-src/index.html?tennis node render.mjs ...   another page built on lib.js
//   node render.mjs video <out.mp4> <scale> <fps> <sub> <audio.wav> [fromBeat toBeat]
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
import { loadIcons, loadBrand, shapes, toPath } from '../../../design/icons.mjs';

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_PATH || 'playwright');
const here = path.dirname(fileURLToPath(import.meta.url)), root = path.join(here, '../../..');
const read = (p) => fs.readFileSync(path.join(root, p), 'utf8');
const icons = Object.fromEntries(Object.entries(loadIcons(read('web/src/lib/components/icons.ts'))).map(([k, v]) => [k, shapes(v).map((s) => toPath(s.tag, s.attrs))]));
const globals = `window.ICONS=${JSON.stringify(icons)};window.BRAND=${JSON.stringify(loadBrand(read('web/src/lib/brand.ts')))};window.TOKENS=${read('design/tokens.json')};`;

const [file, query] = (process.env.FILM || path.join(here, 'index.html')).split('?'), FILM = pathToFileURL(path.resolve(file)).href + (query ? '?' + query : '');
let bpm, beats;
async function open(scale) {
  const browser = await chromium.launch({ args: ['--allow-file-access-from-files', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  const page = await browser.newPage(); page.on('pageerror', (e) => console.error('page:', e.message)); page.on('console', (m) => m.type() === 'error' && console.error(m.text()));
  await page.addInitScript(globals); await page.goto(FILM); await page.evaluate(() => window.READY); await page.evaluate((s) => setup(s), scale); ({ BPM: bpm, BEATS: beats } = await page.evaluate(() => ({ BPM, BEATS }))); return { browser, page };
}
const shot = (page, t, fps, sub, q) => page.evaluate(([t, fps, sub, q]) => { render(t, fps, sub); return out.toDataURL('image/jpeg', q).slice(23); }, [t, fps, sub, q]).then((s) => Buffer.from(s, 'base64'));

const [mode, target, scale, ...rest] = process.argv.slice(2);
if (mode === 'stills') {
  fs.mkdirSync(target, { recursive: true }); const { browser, page } = await open(+scale);
  for (const b of rest) fs.writeFileSync(path.join(target, `b${(+b).toFixed(2).padStart(6, '0')}.jpg`), await shot(page, (+b * 60) / bpm, 60, 1, 0.9));
  await browser.close();
} else {
  // Workers render separate spans of frames; the spans are joined and encoded once.
  const [fps, sub, audio, b0 = 0, b1 = 0] = rest; await open(0.1).then((o) => o.browser.close());
  const from = Math.round((+b0 * 60 * +fps) / bpm), to = Math.round(((+b1 || beats) * 60 * +fps) / bpm), tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mael-film-'));
  let next = from; const step = 30, t0 = Date.now();
  await Promise.all([...Array(Math.max(1, os.cpus().length))].map(async () => {
    const { browser, page } = await open(+scale);
    while (next < to) { const a = next; next += step; for (let f = a; f < Math.min(to, a + step); f++) fs.writeFileSync(path.join(tmp, `${String(f - from).padStart(5, '0')}.jpg`), await shot(page, f / +fps, +fps, +sub, 0.95)); if (!(((a - from) / step) % 10)) console.error(`${a - from}/${to - from} ${((Date.now() - t0) / 1000).toFixed(0)}s`); }
    await browser.close();
  }));
  const ff = ['-y', '-loglevel', 'error', '-framerate', fps, '-i', path.join(tmp, '%05d.jpg'), '-ss', String((+b0 * 60) / bpm), '-i', audio, '-vf', 'scale=in_range=full:out_range=tv:out_color_matrix=bt709,format=yuv420p', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-c:v', 'libx264', '-preset', 'slow', '-crf', process.env.CRF || '18', '-c:a', 'aac', '-b:a', '320k', '-aac_tns', '0', '-aac_pns', '0', '-t', String((to - from) / +fps), '-movflags', '+faststart', target];
  execFileSync('ffmpeg', ff, { stdio: 'inherit' }); fs.rmSync(tmp, { recursive: true });
}
