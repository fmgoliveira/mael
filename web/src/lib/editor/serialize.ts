import { LIGHT } from '../mail/lightTokens';

/**
 * Converts the editor's HTML into email-safe HTML: inline styles only, no classes, ids or data attributes,
 * so Gmail, Outlook and Apple Mail render it as composed. Also derives the plain-text alternative.
 */

const FONT = `-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif`;
const MONO = `ui-monospace,Consolas,'Courier New',monospace`;

const STYLES: Record<string, string> = {
  p: 'margin:0 0 10px 0',
  ul: 'margin:0 0 10px 0;padding-left:24px',
  ol: 'margin:0 0 10px 0;padding-left:24px',
  li: 'margin:0 0 4px 0',
  blockquote: `margin:8px 0 10px 4px;padding-left:12px;border-left:3px solid ${LIGHT.lineStrong};color:${LIGHT.inkMuted}`,
  pre: `margin:0 0 10px 0;padding:8px 12px;border-radius:4px;background:${LIGHT.bgInset};font-family:${MONO};font-size:13px;white-space:pre-wrap`,
  hr: `border:0;border-top:1px solid ${LIGHT.lineStrong};margin:12px 0`,
  h1: 'margin:0 0 10px 0;font-size:22px;line-height:1.3',
  h2: 'margin:0 0 10px 0;font-size:18px;line-height:1.3',
  h3: 'margin:0 0 10px 0;font-size:16px;line-height:1.3',
};

/** Style properties allowed to survive on a <span> (the editor's colour and size marks). */
const KEEP_SPAN = ['color', 'font-size'];

function keepStyle(el: Element, props: string[]): string {
  const out: string[] = [];
  for (const p of props) {
    const v = (el as HTMLElement).style.getPropertyValue(p);
    if (v) out.push(`${p}:${v}`);
  }
  return out.join(';');
}

function clean(el: Element): void {
  const tag = el.tagName.toLowerCase();
  const style = keepStyle(el, KEEP_SPAN);
  const href = tag === 'a' ? el.getAttribute('href') : null;
  const src = tag === 'img' ? el.getAttribute('src') : null;
  const alt = tag === 'img' ? el.getAttribute('alt') : null;
  for (const a of [...el.attributes]) el.removeAttribute(a.name);
  if (href) el.setAttribute('href', href);
  if (src) el.setAttribute('src', src);
  if (alt !== null && alt !== undefined) el.setAttribute('alt', alt);
  if (tag === 'span' && style) el.setAttribute('style', style);
  else if (tag === 'a')
    el.setAttribute('style', `color:${LIGHT.accentInk};text-decoration:underline`);
  else if (tag === 'code' && el.parentElement?.tagName.toLowerCase() !== 'pre')
    el.setAttribute(
      'style',
      `font-family:${MONO};font-size:13px;background:${LIGHT.bgInset};padding:1px 4px;border-radius:3px`,
    );
  else if (tag === 'img') el.setAttribute('style', 'max-width:100%;height:auto');
  else if (STYLES[tag]) el.setAttribute('style', STYLES[tag]!);
}

/** List items wrap their text in <p>; unwrap it so bullets do not get double spacing. */
function unwrapListParagraphs(root: Element): void {
  for (const p of root.querySelectorAll('li > p')) {
    const frag = p.ownerDocument.createDocumentFragment();
    while (p.firstChild) frag.append(p.firstChild);
    p.replaceWith(frag);
  }
}

/** Email-safe HTML for the editor's `getHTML()` output. Empty editors give an empty string. */
export function toEmailHtml(editorHtml: string): string {
  const doc = new DOMParser().parseFromString(editorHtml, 'text/html');
  const body = doc.body;
  for (const bad of body.querySelectorAll('script, style, iframe, object, embed, form, link, meta'))
    bad.remove();
  unwrapListParagraphs(body);
  for (const el of body.querySelectorAll('*')) clean(el);
  const inner = body.innerHTML.trim();
  if (!textContentOf(body).trim() && !body.querySelector('img, hr')) return '';
  return `<div style="font-family:${FONT};font-size:14px;line-height:1.5;color:${LIGHT.ink}">${inner}</div>`;
}

function textContentOf(el: Element): string {
  return el.textContent ?? '';
}

const BLOCKS = new Set([
  'p',
  'div',
  'li',
  'ul',
  'ol',
  'blockquote',
  'pre',
  'h1',
  'h2',
  'h3',
  'tr',
  'hr',
]);

/** Plain-text alternative: paragraphs, "- " bullets, "> " quotes, links as "text (url)". */
export function toPlainText(html: string): string {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const lines: string[] = [];
  let line = '';
  const flush = (blank = false) => {
    if (line.trim() || blank) lines.push(line.replace(/\s+$/g, ''));
    line = '';
  };
  const walk = (node: Node, prefix: string, listIndex: { n: number } | null): void => {
    if (node.nodeType === Node.TEXT_NODE) {
      line += (node.textContent ?? '').replace(/\s+/g, ' ');
      return;
    }
    if (!(node instanceof Element)) return;
    const tag = node.tagName.toLowerCase();
    if (tag === 'br') {
      flush(true);
      return;
    }
    if (tag === 'hr') {
      flush();
      lines.push('---');
      return;
    }
    const quote = tag === 'blockquote' ? '> ' : '';
    let marker = '';
    let childList = listIndex;
    if (tag === 'ul') childList = { n: 0 };
    if (tag === 'ol') childList = { n: 1 };
    if (tag === 'li') {
      flush();
      marker =
        node.parentElement?.tagName.toLowerCase() === 'ol'
          ? `${listIndex ? listIndex.n++ : 1}. `
          : '- ';
    }
    const isBlock = BLOCKS.has(tag);
    if (isBlock && tag !== 'li') flush();
    const start = lines.length;
    if (marker) line += marker;
    for (const c of node.childNodes) walk(c, prefix + quote, childList);
    if (tag === 'a') {
      const href = node.getAttribute('href');
      const text = node.textContent ?? '';
      if (href && href !== text && !href.startsWith('mailto:')) line += ` (${href})`;
    }
    if (isBlock) {
      flush();
      if (quote)
        for (let i = start; i < lines.length; i++) if (lines[i]) lines[i] = `${quote}${lines[i]}`;
      if (tag === 'p' || tag === 'ul' || tag === 'ol' || tag === 'blockquote' || tag === 'pre')
        lines.push('');
    }
  };
  walk(doc.body, '', null);
  flush();
  return lines
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}
