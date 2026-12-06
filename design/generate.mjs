#!/usr/bin/env node
// Generates platform token files from design/tokens.json (zero dependencies).
//
//   node design/generate.mjs           write the generated files
//   node design/generate.mjs --check   exit 1 if a generated file is stale
//
// Outputs (paths relative to the repo root, which is the parent of this folder):
//   web/src/styles/tokens.css
//   android/app/src/main/java/app/mael/ui/theme/MaelTokens.kt
//   android/app/src/main/res/values/mael_colors.xml (+ values-night): window colours before Compose draws
//   android/app/src/main/java/app/mael/ui/components/MaelIcons.kt: the web icon set and logo (icons.mjs)
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadBrand, loadIcons, renderIconsKotlin } from './icons.mjs';

const HEADER = 'Generated from design/tokens.json — do not edit';

export const OUTPUTS = {
  css: 'web/src/styles/tokens.css',
  kotlin: 'android/app/src/main/java/app/mael/ui/theme/MaelTokens.kt',
  androidColors: 'android/app/src/main/res/values/mael_colors.xml',
  androidColorsNight: 'android/app/src/main/res/values-night/mael_colors.xml',
  icons: 'android/app/src/main/java/app/mael/ui/components/MaelIcons.kt',
};

/** Web sources the Android icons are generated from. */
export const ICON_SOURCES = {
  icons: 'web/src/lib/components/icons.ts',
  brand: 'web/src/lib/brand.ts',
};

/** "bg-sidebar" -> "bgSidebar", "account-1" -> "account1". */
const camel = (name) => name.replace(/-([a-z0-9])/g, (_, c) => c.toUpperCase());
/** "12px" -> 12 */
const px = (v) => parseFloat(v);
/** "220ms" -> 220 */
const ms = (v) => parseInt(v, 10);

// ---------------------------------------------------------------- CSS

function themeBlock(tokens, theme, indent) {
  const pad = ' '.repeat(indent);
  const lines = [];
  for (const t of tokens.color.tokens) lines.push(`${pad}--${t.name}: ${t.value[theme]};`);
  for (const t of tokens.shadow.tokens) lines.push(`${pad}--${t.name}: ${t.value[theme]};`);
  return lines.join('\n');
}

export function renderCss(tokens) {
  const out = [`/* ${HEADER} */`, ''];

  // Non-colour families: identical in both themes.
  const flat = [];
  for (const [name, value] of Object.entries(tokens.type.families)) flat.push(`  --font-${name}: ${value};`);
  for (const key of ['spacing', 'radius', 'duration', 'easing', 'size']) {
    for (const t of tokens[key].tokens) flat.push(`  --${t.name}: ${t.value};`);
  }

  out.push(':root {', ...flat, '}', '');
  // Light is the default and can be forced.
  out.push(':root,', '[data-theme="light"] {', '  color-scheme: light;', themeBlock(tokens, 'light', 2), '}', '');
  // Dark when forced, or when the system prefers it and light is not forced.
  out.push('[data-theme="dark"] {', '  color-scheme: dark;', themeBlock(tokens, 'dark', 2), '}', '');
  out.push(
    '@media (prefers-color-scheme: dark) {',
    '  :root:not([data-theme="light"]) {',
    '    color-scheme: dark;',
    themeBlock(tokens, 'dark', 4),
    '  }',
    '}',
    '',
  );

  for (const group of tokens.type.groups) {
    for (const s of group.styles) {
      const decl = [
        `font-family: var(--font-${group.family});`,
        `font-size: ${s.fontSize};`,
        `line-height: ${s.lineHeight};`,
        `font-weight: ${s.fontWeight};`,
      ];
      if (s.letterSpacing) decl.push(`letter-spacing: ${s.letterSpacing};`);
      out.push(`.t-${s.name} {`, ...decl.map((d) => `  ${d}`), '}', '');
    }
  }
  return out.join('\n').replace(/\n+$/, '\n');
}

// ---------------------------------------------------------------- Kotlin

/** "#RRGGBB" or "#RRGGBBAA" -> "0xAARRGGBB" */
function argb(hex) {
  const h = hex.replace('#', '').toUpperCase();
  if (h.length === 6) return `0xFF${h}`;
  if (h.length === 8) return `0x${h.slice(6)}${h.slice(0, 6)}`;
  throw new Error(`Unsupported colour ${hex}`);
}

/** Android overrides in a style's usage note, e.g. "Android: 15sp/21sp." */
function androidSizes(style) {
  const m = /Android:\s*(\d+(?:\.\d+)?)sp\/(\d+(?:\.\d+)?)sp/.exec(style.usage ?? '');
  return m ? { size: Number(m[1]), line: Number(m[2]) } : { size: px(style.fontSize), line: px(style.lineHeight) };
}

function kotlinColors(tokens, theme) {
  const rows = tokens.color.tokens.map((t) => `    val ${camel(t.name)} = Color(${argb(t.value[theme])})`);
  return rows.join('\n');
}

/** "0 0 0 1px #0000000D, 0 8px 24px #00000014" -> layers (x, y, blur, spread in px; #RRGGBBAA colour). */
export function shadowLayers(value) {
  return value.split(',').map((part) => {
    const bits = part.trim().split(/\s+/);
    const color = bits.pop();
    if (!/^#[0-9a-fA-F]{6,8}$/.test(color) || bits.length < 2 || bits.length > 4) throw new Error(`Unsupported shadow ${value}`);
    const [x, y, blur = '0', spread = '0'] = bits.map((b) => String(px(b)));
    return { x, y, blur, spread, color };
  });
}

function bezier(value) {
  const m = /cubic-bezier\(([^)]+)\)/.exec(value);
  if (!m) throw new Error(`Unsupported easing ${value}`);
  const [a, b, c, d] = m[1].split(',').map((n) => Number(n.trim()));
  return `CubicBezierEasing(${a}f, ${b}f, ${c}f, ${d}f)`;
}

export function renderKotlin(tokens) {
  const L = [];
  L.push(
    `// ${HEADER}`,
    'package app.mael.ui.theme',
    '',
    'import androidx.compose.animation.core.CubicBezierEasing',
    'import androidx.compose.ui.graphics.Color',
    'import androidx.compose.ui.text.TextStyle',
    'import androidx.compose.ui.text.font.FontWeight',
    'import androidx.compose.ui.unit.Dp',
    'import androidx.compose.ui.unit.dp',
    'import androidx.compose.ui.unit.em',
    'import androidx.compose.ui.unit.sp',
    '',
  );
  for (const theme of ['light', 'dark']) {
    const name = theme[0].toUpperCase() + theme.slice(1);
    L.push(`/** Colour tokens, ${theme} theme. */`, `object MaelColors${name} {`, kotlinColors(tokens, theme), '}', '');
  }
  L.push('/** Shadow tokens as CSS strings (reference only; Compose elevation is chosen per component). */');
  for (const theme of ['light', 'dark']) {
    const name = theme[0].toUpperCase() + theme.slice(1);
    L.push(`object MaelShadows${name} {`);
    for (const t of tokens.shadow.tokens) L.push(`    const val ${camel(t.name)} = "${t.value[theme]}"`);
    L.push('}', '');
  }
  L.push(
    '/** One layer of a CSS box-shadow: offset, blur and spread in dp. */',
    'data class MaelShadowLayer(val x: Dp, val y: Dp, val blur: Dp, val spread: Dp, val color: Color)',
    '',
  );
  for (const theme of ['light', 'dark']) {
    const name = theme[0].toUpperCase() + theme.slice(1);
    L.push(`/** Shadow tokens as layers, ${theme} theme (drawn with Modifier.dropShadow, first layer on top). */`, `object MaelShadowLayers${name} {`);
    for (const t of tokens.shadow.tokens) {
      const layers = shadowLayers(t.value[theme]).map(
        (l) => `MaelShadowLayer(${l.x}.dp, ${l.y}.dp, ${l.blur}.dp, ${l.spread}.dp, Color(${argb(l.color)}))`,
      );
      L.push(`    val ${camel(t.name)} = listOf(${layers.join(', ')})`);
    }
    L.push('}', '');
  }
  L.push('/** Font family stacks (CSS strings); the theme maps them to bundled fonts. */', 'object MaelFontFamilies {');
  for (const [name, value] of Object.entries(tokens.type.families)) {
    L.push(`    const val ${name} = ${JSON.stringify(value)}`);
  }
  L.push('}', '');

  const dpBlock = (obj, doc, key) => {
    L.push(`/** ${doc} */`, `object ${obj} {`);
    for (const t of tokens[key].tokens) L.push(`    val ${camel(t.name)} = ${px(t.value)}.dp`);
    L.push('}', '');
  };
  dpBlock('MaelSpacing', 'Spacing tokens in dp.', 'spacing');
  dpBlock('MaelRadius', 'Corner radius tokens in dp.', 'radius');
  dpBlock('MaelSize', 'Fixed layout dimensions in dp (desktop values; Android touch targets are set per component).', 'size');

  L.push('/** Motion durations in milliseconds. */', 'object MaelDuration {');
  for (const t of tokens.duration.tokens) L.push(`    const val ${camel(t.name)}: Int = ${ms(t.value)}`);
  L.push('}', '');

  L.push('/** Easing curves. */', 'object MaelEasing {');
  for (const t of tokens.easing.tokens) L.push(`    val ${camel(t.name)} = ${bezier(t.value)}`);
  L.push('}', '');

  L.push('/** Type styles. Android sizes follow the "Android: Nsp/Msp" note in each token; otherwise desktop px become sp. */', 'object MaelType {');
  for (const group of tokens.type.groups) {
    for (const s of group.styles) {
      const { size, line } = androidSizes(s);
      const args = [`fontSize = ${size}.sp`, `lineHeight = ${line}.sp`, `fontWeight = FontWeight(${s.fontWeight})`];
      if (s.letterSpacing) args.push(`letterSpacing = (${parseFloat(s.letterSpacing)}).em`);
      L.push(`    val ${camel(s.name)} = TextStyle(${args.join(', ')})`);
    }
  }
  L.push('}', '');
  return L.join('\n').replace(/\n+$/, '\n');
}

// ---------------------------------------------------------------- Android resources

/** Colour tokens as Android colour resources (`mael_bg_sidebar`), for XML themes and the launcher. */
export function renderAndroidColors(tokens, theme) {
  const rows = tokens.color.tokens.map(
    (t) => `    <color name="mael_${t.name.replace(/-/g, '_')}">#${argb(t.value[theme]).slice(2)}</color>`,
  );
  return ['<?xml version="1.0" encoding="utf-8"?>', `<!-- ${HEADER} -->`, '<resources>', ...rows, '</resources>', ''].join('\n');
}

// ---------------------------------------------------------------- main

export function generate(tokens) {
  return {
    [OUTPUTS.css]: renderCss(tokens),
    [OUTPUTS.kotlin]: renderKotlin(tokens),
    [OUTPUTS.androidColors]: renderAndroidColors(tokens, 'light'),
    [OUTPUTS.androidColorsNight]: renderAndroidColors(tokens, 'dark'),
  };
}

function main(argv) {
  const here = dirname(fileURLToPath(import.meta.url));
  const root = resolve(here, '..');
  const tokens = JSON.parse(readFileSync(join(here, 'tokens.json'), 'utf8'));
  const files = generate(tokens);
  const icons = loadIcons(readFileSync(join(root, ICON_SOURCES.icons), 'utf8'));
  const brand = loadBrand(readFileSync(join(root, ICON_SOURCES.brand), 'utf8'));
  files[OUTPUTS.icons] = renderIconsKotlin(icons, brand);
  const check = argv.includes('--check');
  const stale = [];
  for (const [rel, content] of Object.entries(files)) {
    const path = join(root, rel);
    const current = existsSync(path) ? readFileSync(path, 'utf8') : null;
    if (check) {
      if (current !== content) stale.push(rel);
    } else if (current !== content) {
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, content);
      console.log(`wrote ${rel}`);
    }
  }
  if (check) {
    if (stale.length) {
      console.error(`Stale generated files (run: node design/generate.mjs):\n  ${stale.join('\n  ')}`);
      process.exit(1);
    }
    console.log('Generated token files are up to date.');
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
