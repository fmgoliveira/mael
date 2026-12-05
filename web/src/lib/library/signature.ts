/**
 * Signature blocks inside a message body.
 *
 * A signature travels as `<div data-mael-signature="<id>">…</div>` so the composer can find it
 * again and swap it without touching what the person typed. The block is the signature's own
 * table-based, inline-styled HTML, untouched.
 */

export const SIG_ATTR = 'data-mael-signature';

function esc(v: string): string {
  return v.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
}

/** Wraps a signature's HTML in its marker block. Empty input gives an empty string. */
export function wrapSignature(id: string, html: string): string {
  const body = html.trim();
  return body ? `<div ${SIG_ATTR}="${esc(id)}">${body}</div>` : '';
}

/** The marker block of a body, if any: its id and inner HTML, and the body without it. */
export function extractSignature(html: string): {
  id: string | null;
  html: string;
  rest: string;
} {
  if (typeof DOMParser === 'undefined' || !html.includes(SIG_ATTR))
    return { id: null, html: '', rest: html };
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html');
  const el = doc.body.querySelector(`[${SIG_ATTR}]`);
  if (!el) return { id: null, html: '', rest: html };
  const id = el.getAttribute(SIG_ATTR);
  const inner = el.innerHTML;
  el.remove();
  return { id, html: inner, rest: doc.body.innerHTML };
}

/** Where the signature goes relative to quoted history. */
export function assemble(
  own: string,
  signature: string,
  quote: string | null,
  above: boolean,
): string {
  const q = quote ?? '';
  return above ? own + signature + q : own + q + signature;
}

/** Text for the plain-text alternative: the signature's text, behind `-- ` when asked. */
export function signatureText(
  html: string,
  delimiter: boolean,
  toText: (h: string) => string,
): string {
  const t = toText(html).trim();
  if (!t) return '';
  return delimiter ? `-- \n${t}` : t;
}
