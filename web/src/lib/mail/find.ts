/**
 * Find in conversation (Ctrl+F inside an open conversation).
 *
 * Matches are found in the page and inside the message iframes (same-origin, script-free), in
 * reading order, and painted with the CSS Custom Highlight API, so the mail DOM is never changed.
 */
import { LIGHT } from './lightTokens';
import { invertHex } from './render';

/** Never searched: not visible text, or the find bar itself. */
const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'TITLE', 'HEAD']);

/** Every case-insensitive occurrence of `query` in the text under `root`, iframes included, in document order. */
export function findRanges(root: Node, query: string): Range[] {
  const q = query.trim().toLocaleLowerCase();
  if (!q) return [];
  const out: Range[] = [];
  walk(root, q, out);
  return out;
}

function walk(root: Node, q: string, out: Range[]): void {
  const doc = root.ownerDocument ?? (root as Document);
  const walker = doc.createTreeWalker(root, 0x1 | 0x4 /* SHOW_ELEMENT | SHOW_TEXT */, {
    acceptNode(n) {
      if (n.nodeType === 3) return 1; // FILTER_ACCEPT
      const el = n as Element;
      if (SKIP.has(el.tagName) || el.hasAttribute('data-find-skip')) return 2; // FILTER_REJECT
      return 3; // FILTER_SKIP: look inside
    },
  });
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.nodeType !== 3) continue;
    const text = (n.nodeValue ?? '').toLocaleLowerCase();
    for (let i = text.indexOf(q); i >= 0; i = text.indexOf(q, i + q.length)) {
      const r = doc.createRange();
      r.setStart(n, i);
      r.setEnd(n, i + q.length);
      out.push(r);
    }
  }
  // Message bodies: an iframe is an element without children, so its document is searched here,
  // then the matches are put back in reading order.
  const frames =
    root instanceof Element || root instanceof Document ? root.querySelectorAll('iframe') : [];
  if (!frames.length) return;
  for (const f of frames) {
    const body = f.contentDocument?.body;
    if (!body) continue;
    const inner: Range[] = [];
    walk(body, q, inner);
    // Insert after the last page match that comes before the frame.
    let at = out.length;
    for (let i = 0; i < out.length; i++) {
      const owner = out[i]!.startContainer;
      if (owner.ownerDocument !== doc) continue;
      if (f.compareDocumentPosition(owner) & 0x2 /* PRECEDING */) continue;
      at = i;
      break;
    }
    out.splice(at, 0, ...inner);
  }
}

/** Fill colours for matches inside one document: the app's own, or the light/inverted ones a mail frame needs. */
export interface FindColours {
  match: string;
  current: string;
}

/** The colours for matches in `frame` (null = the app page). */
export function coloursFor(frame: HTMLIFrameElement | null): FindColours {
  const cs = getComputedStyle(document.documentElement);
  const app = {
    match: cs.getPropertyValue('--find-match').trim() || LIGHT.findMatch,
    current: cs.getPropertyValue('--find-current').trim() || LIGHT.findCurrent,
  };
  if (!frame || frame.classList.contains('native')) return app;
  // An inverted frame shows every colour flipped: pre-flip the dark ones so they look right.
  if (frame.classList.contains('inverted'))
    return { match: invertHex(app.match), current: invertHex(app.current) };
  return { match: LIGHT.findMatch, current: LIGHT.findCurrent };
}

type HighlightCtor = new (...ranges: Range[]) => unknown;
type Registry = { set(name: string, h: unknown): void; delete(name: string): void };

function registry(doc: Document): { reg: Registry; Ctor: HighlightCtor } | null {
  const w = doc.defaultView as
    (Window & { Highlight?: HighlightCtor; CSS?: { highlights?: Registry } }) | null;
  if (!w?.Highlight || !w.CSS?.highlights) return null;
  return { reg: w.CSS.highlights, Ctor: w.Highlight };
}

const STYLE_ID = 'mael-find-style';

/** Paints `ranges` (the one at `current` stronger). Pass an empty list to clear. Returns the documents touched. */
export function paint(
  ranges: Range[],
  current: number,
  docs: Iterable<{ doc: Document; frame: HTMLIFrameElement | null }>,
): void {
  for (const { doc, frame } of docs) {
    const r = registry(doc);
    if (!r) continue;
    const mine = ranges.filter((x) => x.startContainer.ownerDocument === doc);
    const cur = ranges[current];
    if (!mine.length) {
      r.reg.delete('mael-find');
      r.reg.delete('mael-find-current');
      continue;
    }
    const c = coloursFor(frame);
    let style = doc.getElementById(STYLE_ID);
    if (!style) {
      style = doc.createElement('style');
      style.id = STYLE_ID;
      (doc.head ?? doc.documentElement).appendChild(style);
    }
    style.textContent =
      `::highlight(mael-find){background-color:${c.match};color:inherit}` +
      `::highlight(mael-find-current){background-color:${c.current};color:inherit}`;
    r.reg.set('mael-find', new r.Ctor(...mine.filter((x) => x !== cur)));
    r.reg.set('mael-find-current', new r.Ctor(...mine.filter((x) => x === cur)));
  }
}

/** The page and every message frame under `root`. */
export function documentsUnder(
  root: Element,
): { doc: Document; frame: HTMLIFrameElement | null }[] {
  const out: { doc: Document; frame: HTMLIFrameElement | null }[] = [
    { doc: root.ownerDocument, frame: null },
  ];
  for (const f of root.querySelectorAll('iframe'))
    if (f.contentDocument) out.push({ doc: f.contentDocument, frame: f });
  return out;
}

/** Scrolls `scroller` so `range` sits a third of the way down, following it into its iframe. */
export function reveal(range: Range, scroller: HTMLElement): void {
  const doc = range.startContainer.ownerDocument;
  let top = range.getBoundingClientRect().top;
  if (doc && doc !== scroller.ownerDocument) {
    const frame = [...scroller.querySelectorAll('iframe')].find((f) => f.contentDocument === doc);
    if (frame) top += frame.getBoundingClientRect().top;
  }
  const box = scroller.getBoundingClientRect();
  if (top >= box.top + 40 && top <= box.bottom - 60) return;
  scroller.scrollTop += top - box.top - box.height / 3;
}
