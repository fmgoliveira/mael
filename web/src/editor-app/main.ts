/**
 * Entry of the editor bundle hosted by the Android composer (built with `npm run build:editor` into
 * the app's assets). The page holds only the editor; the app draws every other field natively.
 */
import { Editor } from '@tiptap/core';
import { editorExtensions } from '../lib/editor/extensions';
import { LIGHT } from '../lib/mail/lightTokens';
import { createBridge, type BridgeApi, type Event } from '../lib/editor/bridge';
import './editor.css';

declare global {
  interface Window {
    /** Injected by the Android app. */
    MaelBridge?: { post(json: string): void };
    mael?: BridgeApi & { setTheme(dark: boolean): void };
  }
}

const post = (e: Event) => window.MaelBridge?.post(JSON.stringify(e));

/** Untrusted HTML (quoted mail) and the signature are shown in script-free frames, never in this page. */
function frame(host: HTMLElement): (html: string) => void {
  const f = document.createElement('iframe');
  f.setAttribute('sandbox', 'allow-same-origin');
  f.setAttribute('referrerpolicy', 'no-referrer');
  f.title = host.id;
  host.append(f);
  const fit = () => {
    const doc = f.contentDocument;
    if (doc?.documentElement) f.style.height = `${Math.ceil(doc.documentElement.scrollHeight)}px`;
  };
  // Fit on load and again whenever the frame's content changes size (fonts, late layout, a resized
  // WebView): a single measure at load can catch a page that is not laid out yet and stay at 0.
  let watch: ResizeObserver | null = null;
  f.addEventListener('load', () => {
    fit();
    watch?.disconnect();
    const root = f.contentDocument?.documentElement;
    if (root && 'ResizeObserver' in window) {
      watch = new ResizeObserver(fit);
      watch.observe(root);
    }
  });
  window.addEventListener('resize', fit);
  // Signatures and quotes are styled mail: like the reader, they sit on the light card in either theme.
  return (html) => {
    f.srcdoc = `<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;background:${LIGHT.bg};color:${LIGHT.ink};font:14px/1.5 Inter,Roboto,sans-serif;overflow-wrap:anywhere}img{max-width:100%;height:auto}</style></head><body>${html}</body></html>`;
  };
}

const sigHost = document.getElementById('signature')!;
const quoteHost = document.getElementById('quote')!;
const toggle = document.getElementById('quote-toggle')!;
const showSignature = frame(sigHost);
const showQuote = frame(quoteHost);
quoteHost.classList.add('folded');
toggle.addEventListener('click', () => {
  const open = quoteHost.classList.toggle('folded') === false;
  toggle.setAttribute('aria-expanded', String(open));
  toggle.setAttribute('aria-label', open ? 'Hide quoted text' : 'Show quoted text');
});

const editor = new Editor({
  element: document.getElementById('editor')!,
  extensions: editorExtensions(),
  editorProps: {
    attributes: {
      class: 'prose',
      role: 'textbox',
      'aria-multiline': 'true',
      'aria-label': 'Message body',
    },
  },
});

const bridge = createBridge(
  editor,
  {
    signature(html) {
      sigHost.hidden = !html.trim();
      showSignature(html);
    },
    quote(html) {
      quoteHost.hidden = !html;
      showQuote(html ?? '');
    },
  },
  post,
);

window.mael = {
  ...bridge,
  setTheme(dark) {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  },
};
post({ type: 'ready' });
