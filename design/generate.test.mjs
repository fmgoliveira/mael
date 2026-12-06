// Run with: node --test design/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, mkdtempSync, cpSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { generate, ICON_SOURCES, OUTPUTS, shadowLayers } from './generate.mjs';
import { loadBrand, loadIcons, renderIconsKotlin, shapes, toPath } from './icons.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const tokens = JSON.parse(readFileSync(join(here, 'tokens.json'), 'utf8'));
const out = generate(tokens);
const css = out[OUTPUTS.css];
const kt = out[OUTPUTS.kotlin];

/** Body of the first CSS block whose selector line starts with `selector`. */
function block(source, selector) {
  const start = source.indexOf(`${selector} {`);
  assert.notEqual(start, -1, `missing block ${selector}`);
  return source.slice(start, source.indexOf('\n}', start));
}

const camel = (n) => n.replace(/-([a-z0-9])/g, (_, c) => c.toUpperCase());

test('every colour has the right value per theme in CSS', () => {
  const light = block(css, '[data-theme="light"]');
  const dark = block(css, '[data-theme="dark"]');
  const media = css.slice(css.indexOf('@media (prefers-color-scheme: dark)'));
  for (const t of tokens.color.tokens) {
    assert.ok(light.includes(`--${t.name}: ${t.value.light};`), `light ${t.name}`);
    assert.ok(dark.includes(`--${t.name}: ${t.value.dark};`), `dark ${t.name}`);
    assert.ok(media.includes(`--${t.name}: ${t.value.dark};`), `media dark ${t.name}`);
  }
});

test('Android colour resources carry every colour per theme as #AARRGGBB', () => {
  const light = out[OUTPUTS.androidColors];
  const dark = out[OUTPUTS.androidColorsNight];
  const argb = (hex) => {
    const h = hex.replace('#', '').toUpperCase();
    return h.length === 6 ? `#FF${h}` : `#${h.slice(6)}${h.slice(0, 6)}`;
  };
  for (const t of tokens.color.tokens) {
    const name = `mael_${t.name.replace(/-/g, '_')}`;
    assert.ok(light.includes(`<color name="${name}">${argb(t.value.light)}</color>`), `light ${t.name}`);
    assert.ok(dark.includes(`<color name="${name}">${argb(t.value.dark)}</color>`), `dark ${t.name}`);
  }
});

test('system dark mode block respects a forced light theme', () => {
  assert.match(css, /@media \(prefers-color-scheme: dark\) \{\n {2}:root:not\(\[data-theme="light"\]\)/);
});

test('output is alias-free: no var() inside token declarations', () => {
  const declarations = css.split('\n').filter((l) => /^\s+--/.test(l));
  assert.ok(declarations.length > 100);
  for (const l of declarations) assert.ok(!l.includes('var('), l);
});

test('every token appears in both outputs', () => {
  const flat = ['spacing', 'radius', 'duration', 'easing', 'size'].flatMap((k) => tokens[k].tokens);
  for (const t of [...tokens.color.tokens, ...tokens.shadow.tokens, ...flat]) {
    assert.ok(css.includes(`--${t.name}:`), `css ${t.name}`);
    assert.ok(new RegExp(`\\b${camel(t.name)}\\b`).test(kt), `kotlin ${t.name}`);
  }
  for (const g of tokens.type.groups) {
    for (const s of g.styles) {
      assert.ok(css.includes(`.t-${s.name} {`), `css type ${s.name}`);
      assert.ok(new RegExp(`val ${camel(s.name)} = TextStyle`).test(kt), `kotlin type ${s.name}`);
    }
  }
  for (const f of Object.keys(tokens.type.families)) {
    assert.ok(css.includes(`--font-${f}:`) && kt.includes(`const val ${f} =`), f);
  }
});

test('Kotlin colours are ARGB and Android type sizes follow usage notes', () => {
  assert.match(kt, /object MaelColorsLight \{\n {4}val bg = Color\(0xFFFFFFFF\)/);
  const scrim = tokens.color.tokens.find((t) => t.name === 'scrim').value.dark; // has alpha
  const rrggbb = scrim.slice(1, 7).toUpperCase();
  const aa = scrim.slice(7, 9).toUpperCase();
  assert.ok(kt.includes(`val scrim = Color(0x${aa}${rrggbb})`));
  assert.match(kt, /val body = TextStyle\(fontSize = 15\.sp, lineHeight = 21\.sp/);
  assert.match(kt, /val reading = TextStyle\(fontSize = 16\.sp, lineHeight = 25\.sp/);
  assert.match(kt, /const val durBase: Int = 220/);
  assert.match(kt, /val easeOut = CubicBezierEasing\(0\.2f, 0\.8f, 0\.2f, 1f\)/);
});

test('committed generated files are current', () => {
  const root = join(here, '..');
  for (const [rel, content] of Object.entries(out)) {
    assert.equal(readFileSync(join(root, rel), 'utf8'), content, rel);
  }
});

test('--check fails after a manual edit and passes after regeneration; second run is a no-op', () => {
  const tmp = mkdtempSync(join(tmpdir(), 'mael-tokens-'));
  try {
    mkdirSync(join(tmp, 'design'));
    cpSync(join(here, 'generate.mjs'), join(tmp, 'design/generate.mjs'));
    cpSync(join(here, 'icons.mjs'), join(tmp, 'design/icons.mjs'));
    for (const rel of Object.values(ICON_SOURCES)) {
      mkdirSync(dirname(join(tmp, rel)), { recursive: true });
      cpSync(join(here, '..', rel), join(tmp, rel));
    }
    cpSync(join(here, 'tokens.json'), join(tmp, 'design/tokens.json'));
    const run = (...a) => spawnSync(process.execPath, [join(tmp, 'design/generate.mjs'), ...a], { encoding: 'utf8' });

    assert.equal(run('--check').status, 1, 'missing files are stale');
    assert.equal(run().status, 0);
    assert.equal(run().stdout, '', 'second run writes nothing');
    assert.equal(run('--check').status, 0);

    const file = join(tmp, OUTPUTS.css);
    writeFileSync(file, readFileSync(file, 'utf8') + '/* edit */\n');
    const res = run('--check');
    assert.equal(res.status, 1);
    assert.match(res.stderr, /tokens\.css/);
    assert.equal(run().status, 0);
    assert.equal(run('--check').status, 0);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test('Android gets every web icon, with circles and rects as arcs', () => {
  const root = join(here, '..');
  const icons = loadIcons(readFileSync(join(root, ICON_SOURCES.icons), 'utf8'));
  const brand = loadBrand(readFileSync(join(root, ICON_SOURCES.brand), 'utf8'));
  const kt = renderIconsKotlin(icons, brand);
  assert.ok(Object.keys(icons).length > 50);
  for (const name of Object.keys(icons)) {
    const pascal = name.replace(/(^|-)([a-z0-9])/g, (_, __, c) => c.toUpperCase());
    assert.ok(kt.includes(`val ${pascal}: ImageVector by lazy { icon("${name}"`), name);
  }
  assert.equal(readFileSync(join(root, OUTPUTS.icons), 'utf8'), kt, 'committed MaelIcons.kt is current');
  assert.equal(toPath('circle', { cx: '12', cy: '12', r: '10' }), 'M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z');
  assert.equal(
    toPath('rect', { x: '2', y: '4', width: '20', height: '16', rx: '2' }),
    'M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2v-12a2 2 0 0 1 2 -2z',
  );
  assert.throws(() => shapes('<polyline points="1 2"/>'));
  assert.match(kt, /const val TEXT_PATH = "M/);
});

test('shadows become dp layers for Compose', () => {
  assert.deepEqual(shadowLayers('0 0 0 1px #0000000D, 0 8px 24px #00000014'), [
    { x: '0', y: '0', blur: '0', spread: '1', color: '#0000000D' },
    { x: '0', y: '8', blur: '24', spread: '0', color: '#00000014' },
  ]);
  assert.match(kt, /val shadowPop = listOf\(MaelShadowLayer\(0\.dp, 0\.dp, 0\.dp, 1\.dp, Color\(0x0D000000\)\)/);
  assert.throws(() => shadowLayers('inset 0 1px red'));
});
