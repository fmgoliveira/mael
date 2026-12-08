/**
 * Entry of the editor bundle hosted by the Android composer (built with `npm run build:editor` into
 * the app's assets). The page holds only the editor; the app draws every other field natively.
 */
import { Editor } from '@tiptap/core';
import { editorExtensions } from '../lib/editor/extensions';
import { LIGHT } from '../lib/mail/lightTokens';
import { readerTheme } from '../lib/mail/render';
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
function frame(host: HTMLElement, look: () => string): (html: string) => void {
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
  return (html) => {
    f.srcdoc = `<!doctype html><html><head><meta charset="utf-8"><meta name="referrer" content="no-referrer"><style>${look()}img{max-width:100%;height:auto}</style></head><body>${html}</body></html>`;
  };
}

/** Quoted mail is styled mail: like the reader, it sits on the light card in either theme. */
const quoteLook = () =>
  `html,body{margin:0;background:${LIGHT.bg};color:${LIGHT.ink};font:14px/1.5 Inter,Roboto,sans-serif;overflow-wrap:anywhere}`;

/**
 * The signature is the person's own: no background of its own unless its HTML sets one, text in the app's
 * colours (web `SignaturePreview`). The colour scheme must match the app's, or the frame is painted white.
 */
const signatureLook = () => {
  const t = readerTheme();
  return `:root{color-scheme:${t.dark ? 'dark' : 'light'}}html,body{margin:0;background:transparent;color:${t.ink};font:14px/1.5 Inter,Roboto,sans-serif;overflow-wrap:anywhere}a{color:${t.accentInk}}`;
};

const sigHost = document.getElementById('signature')!;
const sigFrame = document.getElementById('signature-frame')!;
const quoteHost = document.getElementById('quote')!;
const toggle = document.getElementById('quote-toggle')!;
const showSignature = frame(sigFrame, signatureLook);
const showQuote = frame(quoteHost, quoteLook);
let signature = '';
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
      signature = html;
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

// Edit (or a tap anywhere on the signature) moves it into the text, as on the web.
for (const el of [
  document.getElementById('signature-edit')!,
  document.getElementById('signature-hit')!,
])
  el.addEventListener('click', () => bridge.editSignature());

window.mael = {
  ...bridge,
  setTheme(dark) {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    // The signature takes the app's colours: draw it again in the new ones.
    if (signature.trim()) showSignature(signature);
  },
};
post({ type: 'ready' });
