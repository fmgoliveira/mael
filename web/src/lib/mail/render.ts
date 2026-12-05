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
}

export interface Rendered {
  srcdoc: string;
  /** Number of remote images that were held back. */
  blockedImages: number;
  /** Whether a trailing quote was folded behind "•••". */
  hasQuote: boolean;
}

import { LIGHT } from './lightTokens';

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

const BASE_CSS = `
  :root { color-scheme: light; }
  html, body { margin: 0; padding: 0; background: ${LIGHT.bg}; }
  html { overflow-y: hidden; }
  body { font: 15px/1.55 Inter, "Segoe UI Variable Text", "Segoe UI", Roboto, system-ui, sans-serif; color: ${LIGHT.ink}; overflow-wrap: anywhere; word-break: break-word; }
  body > * { max-width: 100%; }
  img { max-width: 100%; height: auto; }
  table { max-width: 100%; }
  a { color: ${LIGHT.accentInk}; }
  pre, code { white-space: pre-wrap; font-family: ui-monospace, Consolas, "JetBrains Mono", monospace; }
  img[data-mael-src]:not([src]) { display: inline-block; min-width: 24px; min-height: 24px; background: ${LIGHT.bgInset}; outline: 1px dashed ${LIGHT.lineStrong}; }
  details.mael-quote { margin-top: 12px; }
  details.mael-quote > summary { display: inline-block; cursor: pointer; padding: 0 8px; border-radius: 4px; background: ${LIGHT.bgInset}; color: ${LIGHT.inkMuted}; list-style: none; line-height: 18px; user-select: none; }
  details.mael-quote > summary::-webkit-details-marker { display: none; }
  details.mael-quote[open] > summary { background: ${LIGHT.accentSoft}; color: ${LIGHT.accentInk}; }
  details.mael-quote > :not(summary) { opacity: .92; }
  blockquote { margin: 8px 0 8px 4px; padding-left: 12px; border-left: 3px solid ${LIGHT.lineStrong}; color: ${LIGHT.inkMuted}; }
`;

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
        img.setAttribute('src', remote);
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
  const hasQuote = foldQuote(doc);
  return { srcdoc: wrap(doc.body.innerHTML, o.origin), blockedImages: blocked, hasQuote };
}

/** Plain-text bodies: escaped, links made clickable, line breaks kept. */
export function renderText(text: string, o: Pick<RenderOptions, 'origin'>): Rendered {
  const escaped = escapeHtml(text).replace(
    /\bhttps?:\/\/[^\s<>"')]+/g,
    (u) => `<a href="${u}" target="_blank" rel="noopener noreferrer nofollow">${u}</a>`,
  );
  return {
    srcdoc: wrap(`<div style="white-space:pre-wrap">${escaped}</div>`, o.origin),
    blockedImages: 0,
    hasQuote: false,
  };
}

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

function wrap(bodyHtml: string, origin: string): string {
  return (
    `<!doctype html><html><head><meta charset="utf-8">` +
    `<meta http-equiv="Content-Security-Policy" content="${escapeHtml(readerCsp(origin))}">` +
    `<meta name="referrer" content="no-referrer"><base target="_blank">` +
    `<style>${BASE_CSS}</style></head><body>${bodyHtml}</body></html>`
  );
}
