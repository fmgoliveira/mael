/**
 * Smart dark mode for HTML mail.
 *
 * A white newsletter on a dark app is a flash-bang; a blanket colour inversion ruins designed mail
 * (brand colours, photos, buttons). So each message is classified first:
 *
 * - `dark`: already dark (its own dark background): shown as it is.
 * - `simple`: mostly text with a few colours (replies, receipts, notifications, plain-ish
 *   newsletters): every colour is remapped, keeping its hue and flipping its lightness, and the
 *   message sits on the app's own background.
 * - `designed`: images, gradients, many colours or nested layout tables: left alone on a light
 *   card with rounded corners.
 *
 * Everything works on the already sanitized document; nothing here loads or runs anything.
 */

export type MailKind = 'dark' | 'simple' | 'designed';

export interface Classification {
  kind: MailKind;
  /** For `designed`: a picture is painted behind content (`background` attribute or `url()`), so a colour inversion would negate it. */
  bgImage?: boolean;
  /** For `dark`: the colour the message paints itself on. */
  background?: string;
}

type RGB = [number, number, number];

const NAMED: Record<string, RGB> = {
  white: [255, 255, 255],
  black: [0, 0, 0],
  gray: [128, 128, 128],
  grey: [128, 128, 128],
  silver: [192, 192, 192],
  red: [255, 0, 0],
  maroon: [128, 0, 0],
  orange: [255, 165, 0],
  yellow: [255, 255, 0],
  olive: [128, 128, 0],
  lime: [0, 255, 0],
  green: [0, 128, 0],
  aqua: [0, 255, 255],
  cyan: [0, 255, 255],
  teal: [0, 128, 128],
  blue: [0, 0, 255],
  navy: [0, 0, 128],
  fuchsia: [255, 0, 255],
  magenta: [255, 0, 255],
  purple: [128, 0, 128],
  whitesmoke: [245, 245, 245],
  lightgray: [211, 211, 211],
  lightgrey: [211, 211, 211],
  gainsboro: [220, 220, 220],
  darkgray: [169, 169, 169],
  dimgray: [105, 105, 105],
  snow: [255, 250, 250],
  ghostwhite: [248, 248, 255],
  aliceblue: [240, 248, 255],
  azure: [240, 255, 255],
  ivory: [255, 255, 240],
  linen: [250, 240, 230],
  seashell: [255, 245, 238],
  honeydew: [240, 255, 240],
  mintcream: [245, 255, 250],
  floralwhite: [255, 250, 240],
  oldlace: [253, 245, 230],
  beige: [245, 245, 220],
  lavender: [230, 230, 250],
  lightyellow: [255, 255, 224],
  lightcyan: [224, 255, 255],
  lightblue: [173, 216, 230],
  lightgreen: [144, 238, 144],
  lightpink: [255, 182, 193],
  pink: [255, 192, 203],
  gold: [255, 215, 0],
  brown: [165, 42, 42],
  darkblue: [0, 0, 139],
  darkgreen: [0, 100, 0],
  darkred: [139, 0, 0],
  indigo: [75, 0, 130],
  coral: [255, 127, 80],
  tomato: [255, 99, 71],
  crimson: [220, 20, 60],
  royalblue: [65, 105, 225],
  slategray: [112, 128, 144],
  slategrey: [112, 128, 144],
  darkslategray: [47, 79, 79],
  midnightblue: [25, 25, 112],
  steelblue: [70, 130, 180],
  dodgerblue: [30, 144, 255],
  skyblue: [135, 206, 235],
  turquoise: [64, 224, 208],
  violet: [238, 130, 238],
  tan: [210, 180, 140],
  khaki: [240, 230, 140],
  salmon: [250, 128, 114],
  orangered: [255, 69, 0],
  limegreen: [50, 205, 50],
  seagreen: [46, 139, 87],
  forestgreen: [34, 139, 34],
  darkorange: [255, 140, 0],
  goldenrod: [218, 165, 32],
  chocolate: [210, 105, 30],
  firebrick: [178, 34, 34],
  deeppink: [255, 20, 147],
  hotpink: [255, 105, 180],
  orchid: [218, 112, 214],
  plum: [221, 160, 221],
};

const COLOR_RE =
  /#[0-9a-f]{8}\b|#[0-9a-f]{6}\b|#[0-9a-f]{3,4}\b|rgba?\([^)]*\)|hsla?\([^)]*\)|\b[a-z]{3,}\b/gi;

/** `#rgb`, `#rrggbb`, `rgb()`, `rgba()`, `hsl()` or a basic colour name; `null` for anything else (`transparent`, `inherit`, …). */
export function parseColor(input: string): { rgb: RGB; alpha: number } | null {
  let s = input.trim().toLowerCase();
  // Browsers read a bare `bgcolor="ffffff"` as a colour too.
  if (/^(?:[0-9a-f]{3}|[0-9a-f]{6})$/.test(s) && !NAMED[s]) s = '#' + s;
  let m = /^#([0-9a-f]{3,8})$/.exec(s);
  if (m) {
    let h = m[1]!;
    if (h.length === 3 || h.length === 4) h = [...h].map((c) => c + c).join('');
    if (h.length !== 6 && h.length !== 8) return null;
    const n = (i: number) => parseInt(h.slice(i, i + 2), 16);
    return { rgb: [n(0), n(2), n(4)], alpha: h.length === 8 ? n(6) / 255 : 1 };
  }
  m = /^rgba?\(\s*([\d.]+%?)[\s,]+([\d.]+%?)[\s,]+([\d.]+%?)(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(s);
  if (m) {
    const ch = (v: string) =>
      Math.min(255, Math.round(v.endsWith('%') ? parseFloat(v) * 2.55 : parseFloat(v)));
    const a =
      m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return { rgb: [ch(m[1]!), ch(m[2]!), ch(m[3]!)], alpha: a };
  }
  m = /^hsla?\(\s*([\d.]+)(?:deg)?[\s,]+([\d.]+)%[\s,]+([\d.]+)%(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(
    s,
  );
  if (m) {
    const a =
      m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return {
      rgb: hslToRgb(parseFloat(m[1]!), parseFloat(m[2]!) / 100, parseFloat(m[3]!) / 100),
      alpha: a,
    };
  }
  const named = NAMED[s];
  return named ? { rgb: named, alpha: 1 } : null;
}

function rgbToHsl([r, g, b]: RGB): [number, number, number] {
  const [R, G, B] = [r / 255, g / 255, b / 255];
  const max = Math.max(R, G, B);
  const min = Math.min(R, G, B);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = max === R ? (G - B) / d + (G < B ? 6 : 0) : max === G ? (B - R) / d + 2 : (R - G) / d + 4;
  h *= 60;
  return [h, s, l];
}

function hslToRgb(h: number, s: number, l: number): RGB {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [Math.round(f(0) * 255), Math.round(f(8) * 255), Math.round(f(4) * 255)];
}

const hex = ([r, g, b]: RGB) =>
  '#' + [r, g, b].map((v) => Math.max(0, Math.min(255, v)).toString(16).padStart(2, '0')).join('');

/** Relative luminance 0..1 (WCAG). */
export function luminanceOf([r, g, b]: RGB): number {
  const f = (v: number) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

export type Role = 'text' | 'background' | 'border';

/**
 * The dark-theme version of a colour: same hue, lightness flipped and kept inside a band that reads
 * well on the app background (text 64–94 %, backgrounds 7–30 %, borders 20–40 %). Fully
 * transparent colours are returned unchanged.
 */
export function remapColor(color: string, role: Role): string {
  const c = parseColor(color);
  if (!c || c.alpha === 0) return color;
  const [h, s, l] = rgbToHsl(c.rgb);
  const flipped = 1 - l;
  const [lo, hi, sat] =
    role === 'text'
      ? [0.64, 0.94, 0.9]
      : role === 'background'
        ? [0.07, 0.3, 0.75]
        : [0.2, 0.4, 0.7];
  const nl = Math.max(lo, Math.min(hi, flipped));
  const out = hex(hslToRgb(h, s * sat, nl));
  return c.alpha < 1
    ? `${out}${Math.round(c.alpha * 255)
        .toString(16)
        .padStart(2, '0')}`
    : out;
}

const COLOR_PROPS: Record<string, Role> = {
  color: 'text',
  background: 'background',
  'background-color': 'background',
  'border-color': 'border',
  'border-top-color': 'border',
  'border-right-color': 'border',
  'border-bottom-color': 'border',
  'border-left-color': 'border',
  border: 'border',
  'border-top': 'border',
  'border-right': 'border',
  'border-bottom': 'border',
  'border-left': 'border',
  'outline-color': 'border',
  'text-decoration-color': 'text',
};

/** Replaces the colours in one declaration value. */
function remapValue(value: string, role: Role): string {
  if (/url\(|gradient\(/i.test(value)) return value;
  return value.replace(COLOR_RE, (m) => (parseColor(m) ? remapColor(m, role) : m));
}

/** Remaps the colour declarations of an inline `style` attribute. */
export function remapStyle(style: string): string {
  return style
    .split(';')
    .map((decl) => {
      const i = decl.indexOf(':');
      if (i < 0) return decl;
      const prop = decl.slice(0, i).trim().toLowerCase();
      const role = COLOR_PROPS[prop];
      if (!role) return decl;
      const important = /!important\s*$/i.test(decl);
      const value = decl.slice(i + 1).replace(/!important\s*$/i, '');
      return `${decl.slice(0, i)}:${remapValue(value.trim(), role)}${important ? ' !important' : ''}`;
    })
    .join(';');
}

/** Presentational attributes that carry a colour, and what each paints. */
const COLOR_ATTRS: [string, Role][] = [
  ['bgcolor', 'background'],
  ['color', 'text'],
  ['text', 'text'],
  ['link', 'text'],
  ['vlink', 'text'],
  ['alink', 'text'],
  ['bordercolor', 'border'],
];

/** Colour of the outermost painted background of a document, if it sets one. */
function rootBackground(doc: Document): string | null {
  const first = (el: Element | null) => {
    if (!el) return null;
    const bg = el.getAttribute('bgcolor');
    if (bg && parseColor(bg)) return bg;
    const m = /background(?:-color)?\s*:\s*([^;]+)/i.exec(el.getAttribute('style') ?? '');
    return m && parseColor(m[1]!.trim()) ? m[1]!.trim() : null;
  };
  const body = doc.body;
  const wrapper = body?.firstElementChild ?? null;
  return first(body) ?? first(wrapper) ?? first(wrapper?.querySelector('td, div') ?? null);
}

const BG_RE = /background(?:-color)?\s*:\s*([^;]+)/i;

/** Decides how a message should be shown in a dark app. */
export function classifyMail(doc: Document): Classification {
  const body = doc.body;
  if (!body) return { kind: 'simple' };
  const root = rootBackground(doc);
  const rootColor = root ? parseColor(root) : null;
  if (rootColor && rootColor.alpha > 0.5 && luminanceOf(rootColor.rgb) < 0.12) {
    return { kind: 'dark', background: root! };
  }
  let score = 0;
  let forced = false;
  const colouredBackgrounds = new Set<string>();
  for (const el of body.querySelectorAll('*')) {
    const tag = el.tagName;
    const style = el.getAttribute('style') ?? '';
    if (el.hasAttribute('background') || /url\(/i.test(style))
      return { kind: 'designed', bgImage: true };
    if (/gradient\(/i.test(style) || tag === 'VIDEO' || tag === 'CANVAS' || tag === 'SVG')
      forced = true;
    if (tag === 'IMG') {
      const w = Number(el.getAttribute('width') ?? 0);
      const h = Number(el.getAttribute('height') ?? 0);
      // Tracking pixels and tiny icons do not count; real pictures do.
      if (!((w && w <= 16) || (h && h <= 16))) score += 3;
    }
    const bg = el.getAttribute('bgcolor') ?? BG_RE.exec(style)?.[1]?.trim();
    if (bg) {
      const c = parseColor(bg);
      if (c && c.alpha > 0.1) {
        const [, s, l] = rgbToHsl(c.rgb);
        // White, near-white and light grey backgrounds are just "paper"; anything else is a design choice.
        if (s > 0.2 && l < 0.97) colouredBackgrounds.add(hex(c.rgb));
        else if (l < 0.85) colouredBackgrounds.add(hex(c.rgb));
      }
    }
  }
  score += colouredBackgrounds.size * 4;
  // Nested layout tables are the mark of designed (templated) mail.
  const tables = body.querySelectorAll('table');
  let depth = 0;
  for (const t of tables) {
    let d = 1;
    for (let p = t.parentElement; p; p = p.parentElement) if (p.tagName === 'TABLE') d++;
    depth = Math.max(depth, d);
  }
  if (depth >= 3) score += 8;
  else if (tables.length > 4) score += 4;
  if (body.querySelector('button, [role="button"], a[style*="padding"], a[style*="border-radius"]'))
    score += 6;
  return { kind: forced || score > 9 ? 'designed' : 'simple' };
}

/**
 * Rewrites every colour of a `simple` message for a dark background, in place. Colours that end up
 * the same as the app background are dropped so the message sits on the app's own fill.
 */
export function darkenDocument(doc: Document): void {
  for (const el of doc.querySelectorAll('[style], [bgcolor], [color], [text], [link], [vlink]')) {
    for (const [attr, role] of COLOR_ATTRS) {
      const v = el.getAttribute(attr);
      if (v && parseColor(v)) el.setAttribute(attr, remapColor(v, role));
    }
    const style = el.getAttribute('style');
    if (style) el.setAttribute('style', remapStyle(style));
  }
  // Paper-white backgrounds remapped to a dark grey would form a visible slab on the app's panel.
  for (const el of doc.querySelectorAll('[bgcolor]')) {
    const c = parseColor(el.getAttribute('bgcolor')!);
    if (c && luminanceOf(c.rgb) < 0.02) el.removeAttribute('bgcolor');
  }
  for (const el of doc.querySelectorAll<HTMLElement>('[style]')) {
    const m = BG_RE.exec(el.getAttribute('style') ?? '');
    const c = m ? parseColor(m[1]!.trim()) : null;
    if (c && luminanceOf(c.rgb) < 0.02) {
      el.setAttribute(
        'style',
        (el.getAttribute('style') ?? '').replace(/background(?:-color)?\s*:\s*[^;]+;?/i, ''),
      );
    }
  }
}

/** Dark text below this luminance, light backgrounds above it: what a message's own dark theme left behind. */
const DARK_TEXT_BELOW = 0.3;
const LIGHT_BG_ABOVE = 0.55;
const PAPER_ABOVE = 0.9;

/**
 * For mail that ships its own dark theme: that theme rarely covers everything (a title keeps its inline
 * dark grey, a wrapper its white `bgcolor`). Dark text is lightened and light backgrounds darkened, keeping
 * hue; paper-white is dropped so the message sits on the app's panel. The message's own dark rules are
 * `!important` and still win where they exist. Mirrors Android `fillDarkGaps`.
 */
export function fillDarkGaps(doc: Document): void {
  const text = (v: string): string | null => {
    const c = parseColor(v);
    return c && c.alpha > 0.5 && luminanceOf(c.rgb) < DARK_TEXT_BELOW
      ? remapColor(v, 'text')
      : null;
  };
  const bg = (v: string): string | null => {
    const c = parseColor(v);
    if (!c || c.alpha <= 0.5) return null;
    const l = luminanceOf(c.rgb);
    return l > PAPER_ABOVE
      ? 'transparent'
      : l > LIGHT_BG_ABOVE
        ? remapColor(v, 'background')
        : null;
  };
  for (const el of doc.querySelectorAll<HTMLElement>('[style]')) {
    const st = el.style;
    const c = st.getPropertyValue('color');
    const nc = c ? text(c) : null;
    if (nc) st.setProperty('color', nc, st.getPropertyPriority('color'));
    for (const prop of ['background-color', 'background']) {
      const v = st.getPropertyValue(prop);
      if (!v || /url\(|gradient\(/i.test(v)) continue;
      const nb = bg(v);
      if (nb) st.setProperty(prop, nb, st.getPropertyPriority(prop));
    }
  }
  for (const el of doc.querySelectorAll('[bgcolor]')) {
    const nb = bg(el.getAttribute('bgcolor')!);
    if (nb === 'transparent') el.removeAttribute('bgcolor');
    else if (nb) el.setAttribute('bgcolor', nb);
  }
  for (const el of doc.querySelectorAll('font[color]')) {
    const nc = text(el.getAttribute('color')!);
    if (nc) el.setAttribute('color', nc);
  }
}

/** Backgrounds this light count as paper: white and near-white, which only exist to make a page look like one. */
const PAPER = 0.9;

/** Removes white and near-white background colours (attributes and inline styles, never pictures), in place. */
export function stripPaper(doc: Document): void {
  const paper = (v: string) => {
    const c = parseColor(v);
    return !!c && c.alpha > 0.5 && luminanceOf(c.rgb) > PAPER;
  };
  for (const el of doc.querySelectorAll('[bgcolor]')) {
    if (paper(el.getAttribute('bgcolor')!)) el.removeAttribute('bgcolor');
  }
  for (const el of doc.querySelectorAll<HTMLElement>('[style]')) {
    const st = el.style;
    for (const prop of ['background-color', 'background']) {
      const v = st.getPropertyValue(prop);
      if (v && !/url\(|gradient\(/i.test(v) && paper(v)) st.removeProperty(prop);
    }
  }
}
