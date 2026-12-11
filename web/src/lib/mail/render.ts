/**
 * Turns a message body into the document shown in the sandboxed reader iframe.
 *
 * The server already sanitizes received HTML (allow-list, no scripts). This is the second wall: the
 * iframe has no `allow-scripts`, a CSP forbids everything but the image proxy and data: images, and
 * remote images stay unloaded until the person allows them.
 */

export interface RenderOptions {
  /** Load remote images (through the server's image proxy). */
  allowImages: boolean;
  /** Origin the page is served from, for the CSP's image proxy source. */
  origin: string;
  /** Replaces inline `cid:` image URLs (already rewritten to the server's inline route) with data: URLs. */
  inlineImages?: ReadonlyMap<string, string>;
  /** The app's colours, used for plain mail. Default: light. */
  theme?: ReaderTheme;
  /** Draw the white card even for plain mail or mail with a dark theme of its own (the reader found unreadable text). */
  card?: boolean;
  /** Smart dark mode (see `darkmode.ts`): in a dark theme, simple styled mail gets its colours remapped. */
  smartDark?: boolean;
  /** Smart dark mode: show the message through a colour inversion (images kept as they are) instead of its own colours. */
  invert?: boolean;
  /** Show the message as the sender made it: on the white card, nothing remapped. */
  original?: boolean;
}

export interface Rendered {
  srcdoc: string;
  /** Number of remote images that were held back. */
  blockedImages: number;
  /** Whether a trailing quote was folded behind "•••". */
  hasQuote: boolean;
  /** Drawn on the app's background in the app's colours (plain mail) instead of a white card. */
  native: boolean;
  /** How smart dark mode saw the message (only meaningful in a dark theme). */
  kind: MailKind;
  /** Designed mail shown through a colour inversion (see `INVERT_CSS`). */
  inverted?: boolean;
  /** The colours were remapped for the dark theme; "View original" undoes it. */
  transformed: boolean;
  /** Already-dark mail: the colour it paints itself on, used behind it. */
  ownBackground?: string;
}

import { LIGHT } from './lightTokens';
import { classifyMail, darkenDocument, fillDarkGaps, stripPaper, type MailKind } from './darkmode';

const INLINE_PREFIX = '/api/v1/messages/';

/** Inline (`cid:`) image URLs in a sanitized body; they need the bearer token, so the page fetches them. */
export function inlineImageUrls(html: string): string[] {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const urls = new Set<string>();
  for (const img of doc.querySelectorAll('img[src]')) {
    const src = img.getAttribute('src')!;
    if (src.startsWith(INLINE_PREFIX) && src.includes('/inline/')) urls.add(src);
  }
  return [...urls];
}

const QUOTE_SELECTORS = [
  '.gmail_quote',
  'blockquote[type="cite"]',
  '.yahoo_quoted',
  '#divRplyFwdMsg',
  '#appendonsend',
  'blockquote',
];

/** Folds the first trailing quote behind a native <details> (works without scripts). */
function foldQuote(doc: Document): boolean {
  for (const sel of QUOTE_SELECTORS) {
    const el = doc.body.querySelector(sel);
    if (!el) continue;
    // Only fold when the person wrote something above the quote.
    const range = doc.createRange();
    range.setStart(doc.body, 0);
    range.setEndBefore(el);
    if (!range.toString().trim() && !doc.body.querySelector('img')) continue;
    const details = doc.createElement('details');
    details.className = 'mael-quote';
    const summary = doc.createElement('summary');
    summary.textContent = '•••';
    summary.setAttribute('aria-label', 'Show quoted text');
    details.append(summary);
    // Outlook's reply header precedes the quoted block: fold it and everything after it.
    if (sel === '#divRplyFwdMsg' || sel === '#appendonsend') {
      const rest: Node[] = [];
      for (let n: Node | null = el; n; n = n.nextSibling) rest.push(n);
      el.replaceWith(details);
      details.append(...rest);
    } else {
      el.replaceWith(details);
      details.append(el);
    }
    return true;
  }
  return false;
}

/** Colours the reader uses: the app's own in "native" mode, the light tokens otherwise. */
export interface ReaderTheme {
  bg: string;
  bgInset: string;
  accentSoft: string;
  accentInk: string;
  ink: string;
  inkMuted: string;
  lineStrong: string;
  dark: boolean;
}

export const LIGHT_READER: ReaderTheme = { ...LIGHT, dark: false };

/** Reads the current app theme from the page's CSS variables (falls back to light). */
export function readerTheme(): ReaderTheme {
  if (typeof document === 'undefined') return LIGHT_READER;
  const cs = getComputedStyle(document.documentElement);
  const v = (name: string, fallback: string) => cs.getPropertyValue(`--${name}`).trim() || fallback;
  const bg = v('bg', LIGHT.bg);
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(bg);
  const luma = m
    ? 0.299 * parseInt(m[1]!, 16) + 0.587 * parseInt(m[2]!, 16) + 0.114 * parseInt(m[3]!, 16)
    : 255;
  return {
    bg,
    bgInset: v('bg-inset', LIGHT.bgInset),
    accentSoft: v('accent-soft', LIGHT.accentSoft),
    accentInk: v('accent-ink', LIGHT.accentInk),
    ink: v('ink', LIGHT.ink),
    inkMuted: v('ink-muted', LIGHT.inkMuted),
    lineStrong: v('line-strong', LIGHT.lineStrong),
    dark: luma < 128,
  };
}

/** `bare`: no fill of its own, the message sits on the app's panel (always, except a white card in a dark app). */
function baseCss(t: ReaderTheme, native: boolean, bare: boolean): string {
  return `
  :root { color-scheme: ${native && t.dark ? 'dark' : 'light'}; }
  html, body { margin: 0; padding: 0; background: ${bare ? 'transparent' : t.bg}; }
  html { overflow-y: hidden; -webkit-text-size-adjust: 100%; text-size-adjust: 100%; }
  body { font: 13px/1.5 Arial, Helvetica, sans-serif; /* Gmail's default message text */ color: ${t.ink}; overflow-wrap: anywhere; word-break: break-word; }
  body > * { max-width: 100%; }
  img { max-width: 100%; height: auto; }
  table { max-width: 100%; }
  a { color: ${t.accentInk}; }
  pre, code { white-space: pre-wrap; font-family: ui-monospace, Consolas, "JetBrains Mono", monospace; }
  img[data-mael-src]:not([src]) { display: inline-block; min-width: 24px; min-height: 24px; background: ${t.bgInset}; outline: 1px dashed ${t.lineStrong}; }
  details.mael-quote { margin-top: 12px; }
  details.mael-quote > summary { display: inline-block; cursor: pointer; padding: 0 8px; border-radius: 4px; background: ${t.bgInset}; color: ${t.inkMuted}; list-style: none; line-height: 18px; user-select: none; }
  details.mael-quote > summary::-webkit-details-marker { display: none; }
  details.mael-quote[open] > summary { background: ${t.accentSoft}; color: ${t.accentInk}; }
  details.mael-quote > :not(summary) { opacity: .92; }
  blockquote { margin: 8px 0 8px 4px; padding-left: 12px; border-left: 3px solid ${t.lineStrong}; color: ${t.inkMuted}; }
`;
}

/**
 * A message with no styling of its own (no colours, tables or style sheets; images are fine) is "plain": it
 * reads on the app's own background and colours instead of a white card.
 */
export function isPlainHtml(doc: Document): boolean {
  if (doc.querySelector('table, style, center, [bgcolor], [background], font[color]')) return false;
  for (const el of doc.querySelectorAll('[style]')) {
    if (/color|background|gradient/i.test(el.getAttribute('style') ?? '')) return false;
  }
  return true;
}

/** Builds the iframe document for an HTML body. */
export function renderHtml(html: string, o: RenderOptions): Rendered {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  // Belt and braces: the server removes these, an inert document makes sure nothing slipped through.
  for (const bad of doc.querySelectorAll(
    'script, iframe, object, embed, form, base, meta, link, noscript, frame, frameset',
  ))
    bad.remove();
  for (const el of doc.querySelectorAll('*')) {
    for (const attr of [...el.attributes]) {
      if (attr.name.startsWith('on') || attr.name === 'srcdoc') el.removeAttribute(attr.name);
    }
  }
  let blocked = 0;
  for (const img of doc.querySelectorAll('img')) {
    const remote = img.getAttribute('data-mael-src');
    if (remote) {
      if (o.allowImages && remote.startsWith('/api/v1/img?')) {
        // Absolute, so it reaches the server from the desktop shell too (its documents are not served by it).
        img.setAttribute('src', o.origin + remote);
        img.removeAttribute('data-mael-src');
      } else {
        img.removeAttribute('src');
        // Only the server's signed proxy URLs may ever be loaded; anything else is dropped outright.
        if (!remote.startsWith('/api/v1/img?')) img.removeAttribute('data-mael-src');
        blocked++;
      }
      continue;
    }
    const src = img.getAttribute('src') ?? '';
    const inline = o.inlineImages?.get(src);
    if (inline) img.setAttribute('src', inline);
    else if (!src.startsWith('data:image/')) img.removeAttribute('src');
    img.removeAttribute('srcset');
  }
  for (const a of doc.querySelectorAll('a[href]')) {
    a.setAttribute('target', '_blank');
    a.setAttribute('rel', 'noopener noreferrer nofollow');
  }
  // The message's own dark theme (the server keeps only its dark rules, cleaned) is used when the app is dark.
  const darkCss = doc.querySelector('style[data-mael-dark]')?.textContent ?? '';
  for (const st of doc.querySelectorAll('style')) st.remove();
  const theme = o.theme ?? LIGHT_READER;
  // Forced when the app-themed drawing hid text: the whole message is shown inverted instead.
  const forceInv =
    o.invert === true && theme.dark && !o.card && !o.original && o.smartDark === true;
  const ownDark = !!darkCss && theme.dark && !o.card && !o.original && !forceInv;
  const plain = !ownDark && !o.card && !o.original && !forceInv && isPlainHtml(doc);
  const cls = classifyMail(doc);
  const smart = !ownDark && !plain && theme.dark && !o.card && !o.original && o.smartDark === true;
  // Designed mail is inverted as a whole (images re-inverted). With a picture behind its content, inversion would
  // negate the photo, so its colours are remapped instead (the picture is left alone).
  const inverted =
    smart && !cls.bgImage && cls.kind !== 'dark' && (cls.kind === 'designed' || forceInv);
  const transformed =
    smart && !inverted && (cls.kind === 'simple' || (cls.kind === 'designed' && !!cls.bgImage));
  // Already-dark mail keeps its own colours and paints its own background; it needs no card.
  const selfDark = smart && cls.kind === 'dark';
  const native = ownDark || plain || transformed;
  if (plain) {
    // The sender's own fonts and spacing would fight the app's; plain mail takes the app's.
    for (const el of doc.querySelectorAll('[style]')) el.removeAttribute('style');
  }
  // Paper-white backgrounds are the page itself, not design: the message sits on the app's surface, in any theme.
  if (!o.original && !o.card) stripPaper(doc);
  if (transformed) darkenDocument(doc);
  if (ownDark) fillDarkGaps(doc);
  const hasQuote = foldQuote(doc);
  return {
    srcdoc: wrap(
      doc.body.innerHTML,
      o.origin,
      theme,
      native,
      (ownDark ? darkCss : '') +
        (selfDark ? `html { background: ${cls.background}; }` : '') +
        (inverted ? INVERT_CSS : ''),
      selfDark || inverted,
    ),
    blockedImages: blocked,
    hasQuote,
    native,
    kind: cls.kind,
    transformed,
    inverted,
    ownBackground: selfDark ? cls.background : undefined,
  };
}

/** Splits a trailing ">" quote off a plain-text body; the "On … wrote:" line stays visible above it. */
export function splitTextQuote(text: string): { head: string; quote: string } | null {
  const lines = text.replace(/\r\n?/g, '\n').split('\n');
  let end = lines.length;
  while (end > 0 && !lines[end - 1]!.trim()) end--;
  let start = end;
  while (start > 0 && (lines[start - 1]!.startsWith('>') || !lines[start - 1]!.trim())) start--;
  while (start < end && !lines[start]!.startsWith('>')) start++;
  if (start >= end) return null;
  const head = lines.slice(0, start).join('\n');
  if (!head.trim()) return null;
  return { head: head.replace(/\s+$/, ''), quote: lines.slice(start, end).join('\n') };
}

/** Plain-text bodies: escaped, links made clickable, line breaks kept, a trailing quote folded. */
export function renderText(text: string, o: Pick<RenderOptions, 'origin' | 'theme'>): Rendered {
  const linkify = (t: string) =>
    escapeHtml(t).replace(
      /\bhttps?:\/\/[^\s<>"')]+/g,
      (u) => `<a href="${u}" target="_blank" rel="noopener noreferrer nofollow">${u}</a>`,
    );
  const split = splitTextQuote(text);
  const pre = (t: string) => `<div style="white-space:pre-wrap">${linkify(t)}</div>`;
  const body = split
    ? pre(split.head) +
      `<details class="mael-quote"><summary aria-label="Show quoted text">•••</summary>${pre(split.quote.replace(/^> ?/gm, ''))}</details>`
    : pre(text);
  return {
    srcdoc: wrap(body, o.origin, o.theme ?? LIGHT_READER, true),
    blockedImages: 0,
    hasQuote: !!split,
    native: true,
    kind: 'simple',
    transformed: false,
    inverted: false,
  };
}

/**
 * Dark version of designed mail: the whole page is inverted and rotated back 180° in hue (so brand colours keep
 * their hue), then softened; pictures get the same filter again, which cancels it. White paper becomes near-black.
 */
const INVERT_FILTER = 'invert(1) hue-rotate(180deg)';
const INVERT_CSS = `
  html { filter: ${INVERT_FILTER} contrast(.85); }
  img, video, picture, svg { filter: ${INVERT_FILTER}; }
  img[data-mael-src]:not([src]) { filter: none; }
`;

export function escapeHtml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/** The Content-Security-Policy of the reader document. */
export function readerCsp(origin: string): string {
  return `default-src 'none'; img-src data: ${origin}/api/v1/img; style-src 'unsafe-inline'; font-src data:`;
}

function wrap(
  bodyHtml: string,
  origin: string,
  theme: ReaderTheme,
  native: boolean,
  extraCss = '',
  bare = false,
): string {
  return (
    `<!doctype html><html><head><meta charset="utf-8">` +
    `<meta http-equiv="Content-Security-Policy" content="${escapeHtml(readerCsp(origin))}">` +
    `<meta name="referrer" content="no-referrer"><base target="_blank">` +
    `<style>${baseCss(native ? theme : LIGHT_READER, native, native || !theme.dark || bare)}${extraCss}</style></head><body>${bodyHtml}</body></html>`
  );
}

function channels(color: string): [number, number, number] | null {
  const m = /rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/.exec(color);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

/** Relative luminance 0..1 of a computed `rgb()` colour. */
function luminance([r, g, b]: [number, number, number]): number {
  const f = (v: number) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

/**
 * Whether text in a rendered reader document would be hard to read on the app background: dark
 * text on a dark theme or light text on a light one. The caller then falls back to the white card.
 */
export function hasUnreadableText(doc: Document, dark: boolean): boolean {
  const view = doc.defaultView;
  if (!view || !doc.body) return false;
  let bad = 0;
  let all = 0;
  const els = doc.body.querySelectorAll('*');
  for (let i = 0; i < Math.min(els.length, 3000); i++) {
    const el = els[i]!;
    let chars = 0;
    for (const n of el.childNodes)
      if (n.nodeType === 3) chars += (n.textContent ?? '').trim().length;
    if (!chars) continue;
    const c = channels(view.getComputedStyle(el).color);
    if (!c) continue;
    const l = luminance(c);
    all += chars;
    if (dark ? l < 0.2 : l > 0.6) bad += chars;
  }
  return all > 0 && bad / all > 0.15;
}

/**
 * Whether a rendered (dark-remapped) document still has a large light slab, which means colours the remapper
 * missed (a class-based or unparsed background): the caller then shows the inverted version instead.
 */
export function hasLightSlab(doc: Document): boolean {
  const view = doc.defaultView;
  const root = doc.documentElement;
  if (!view || !root) return false;
  const area = Math.max(1, root.scrollWidth * root.scrollHeight);
  for (const el of doc.body.querySelectorAll('*')) {
    const c = channels(view.getComputedStyle(el).backgroundColor);
    if (!c) continue;
    const a = /rgba\([^)]*,\s*([\d.]+)\)/.exec(view.getComputedStyle(el).backgroundColor);
    if (a && Number(a[1]) < 0.5) continue;
    if (luminance(c) < 0.6) continue;
    const r = el.getBoundingClientRect();
    if (r.width * r.height > area * 0.25) return true;
  }
  return false;
}
