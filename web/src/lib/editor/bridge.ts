/**
 * The editor bridge of the Android composer. The Android app hosts the same TipTap editor in a WebView
 * (`npm run build:editor`) and drives it through `window.mael`; the editor reports back through the
 * `MaelBridge.post(json)` interface the app injects. Body assembly, quoting and signatures run the web
 * composer's own code, so a message composed on Android is byte-for-byte what the web would send.
 */
import type { Editor } from '@tiptap/core';
import type { Message } from '../proto/Message';
import { draftBody, type BodyParts } from '../compose/body';
import { quoteHtml, type ReplyKind } from '../compose/recipients';
import { extractSignature } from '../library/signature';
import { TEXT_COLORS } from '../mail/lightTokens';
import { LINK_PATTERN } from './extensions';

/** Formatting commands the native toolbar can send. */
export const COMMANDS = [
  'undo',
  'redo',
  'bold',
  'italic',
  'underline',
  'strike',
  'code',
  'bulletList',
  'orderedList',
  'blockquote',
  'link',
  'unlink',
  'color',
  'size',
  'clear',
] as const;
export type Command = (typeof COMMANDS)[number];

/** Marks and nodes whose "on" state the toolbar shows. */
const ACTIVE = [
  'bold',
  'italic',
  'underline',
  'strike',
  'code',
  'bulletList',
  'orderedList',
  'blockquote',
  'link',
] as const;

const SIZES: Record<string, string | null> = {
  small: '12px',
  normal: null,
  large: '18px',
  huge: '24px',
};

/** Messages to the app. */
export type Event =
  | { type: 'ready' }
  | { type: 'change'; empty: boolean }
  | { type: 'state'; active: string[] }
  /** What follows an `@` being typed (null when no mention is being typed). */
  | { type: 'mention'; query: string | null }
  /** The signature's text was edited in place for this message: its new HTML (same markup, new text). */
  | { type: 'signature'; id: string | null; html: string };

/** Where the signature and quote previews are drawn (sandboxed frames, outside the editable area). */
export interface Previews {
  signature(html: string): void;
  quote(html: string | null): void;
}

export interface BridgeApi {
  setHtml(html: string): void;
  /** The editor's own HTML; empty when nothing was typed. */
  getHtml(): string;
  /** The signature kept with the draft (outside the editor, like on the web). */
  insertSignature(id: string | null, html: string): void;
  /**
   * The signature's text was edited in place (web `editSignatureText`): it stays the chosen signature with
   * this HTML for this message; the saved signature is untouched. The preview already shows it.
   */
  signatureEdited(html: string): void;
  setQuote(html: string | null): void;
  /** Builds the quoted history of a reply or forward (the web composer's `quoteHtml`). */
  quote(
    message: Message,
    bodyHtml: string | null,
    bodyText: string | null,
    kind: ReplyKind,
  ): string;
  /** Splits an existing draft body into its signature and the rest (for reopening a draft). */
  extractSignature(html: string): { id: string | null; html: string; rest: string };
  /** Runs a toolbar command. Returns false when the command or its argument is not accepted. */
  exec(command: string, arg?: string | null): boolean;
  insertImage(src: string, alt: string): boolean;
  /** Replaces the `@query` being typed with a link to the person. */
  insertMention(name: string | null, email: string): boolean;
  /** Inserts a line of text and a bullet list under it at the cursor ("insert availability"). */
  insertList(lead: string, items: string[]): boolean;
  /** The draft's HTML and text bodies (the web composer's `draftBody`). */
  body(signatureAbove: boolean, signatureDelimiter: boolean): { html: string; text: string };
  /** `draftBody` on explicit parts (no editor state): lets the app check it builds what the web builds. */
  draftBody(parts: BodyParts): { html: string; text: string };
  active(): string[];
  focus(): void;
}

export function createBridge(
  editor: Editor,
  previews: Previews,
  post: (e: Event) => void,
): BridgeApi {
  let signatureId: string | null = null;
  let signatureHtml = '';
  let quote: string | null = null;

  const chain = () => editor.chain().focus();
  const active = () => ACTIVE.filter((name) => editor.isActive(name));

  editor.on('update', () => post({ type: 'change', empty: editor.isEmpty }));
  editor.on('transaction', () => post({ type: 'state', active: active() }));

  return {
    setHtml(html) {
      editor.commands.setContent(html, { emitUpdate: false });
    },
    getHtml() {
      return editor.isEmpty ? '' : editor.getHTML();
    },
    insertSignature(id, html) {
      signatureId = id;
      signatureHtml = html;
      previews.signature(html);
    },
    signatureEdited(html) {
      if (html === signatureHtml) return;
      signatureHtml = html;
      post({ type: 'signature', id: signatureId, html });
    },
    setQuote(html) {
      quote = html;
      previews.quote(html);
    },
    quote(message, bodyHtml, bodyText, kind) {
      return quoteHtml(message, bodyHtml, bodyText, kind);
    },
    extractSignature(html) {
      return extractSignature(html);
    },
    exec(command, arg = null) {
      switch (command as Command) {
        case 'undo':
          return chain().undo().run();
        case 'redo':
          return chain().redo().run();
        case 'bold':
          return chain().toggleBold().run();
        case 'italic':
          return chain().toggleItalic().run();
        case 'underline':
          return chain().toggleUnderline().run();
        case 'strike':
          return chain().toggleStrike().run();
        case 'code':
          return chain().toggleCode().run();
        case 'bulletList':
          return chain().toggleBulletList().run();
        case 'orderedList':
          return chain().toggleOrderedList().run();
        case 'blockquote':
          return chain().toggleBlockquote().run();
        case 'link': {
          const href = (arg ?? '').trim();
          if (!LINK_PATTERN.test(href)) return false;
          return chain().extendMarkRange('link').setLink({ href }).run();
        }
        case 'unlink':
          return chain().extendMarkRange('link').unsetLink().run();
        case 'color': {
          const c = TEXT_COLORS.find((x) => x.token === arg);
          if (!c) return false;
          return c.token === 'ink' ? chain().unsetColor().run() : chain().setColor(c.value).run();
        }
        case 'size': {
          if (!arg || !(arg in SIZES)) return false;
          const v = SIZES[arg];
          return v ? chain().setFontSize(v).run() : chain().unsetFontSize().run();
        }
        case 'clear':
          return chain().unsetAllMarks().clearNodes().run();
        default:
          return false;
      }
    },
    insertImage(src, alt) {
      if (!src.startsWith('data:image/')) return false;
      return chain().setImage({ src, alt }).run();
    },
    insertMention(name, email) {
      return editor.commands.insertMention({ name, email });
    },
    insertList(lead, items) {
      const lines = items.filter((t) => t.length > 0);
      if (!lead || lines.length === 0) return false;
      const text = (t: string) => [{ type: 'text', text: t }];
      return chain()
        .insertContent([
          { type: 'paragraph', content: text(lead) },
          {
            type: 'bulletList',
            content: lines.map((t) => ({
              type: 'listItem',
              content: [{ type: 'paragraph', content: text(t) }],
            })),
          },
          { type: 'paragraph' },
        ])
        .run();
    },
    body(signatureAbove, signatureDelimiter) {
      return draftBody({
        editorHtml: editor.isEmpty ? '' : editor.getHTML(),
        signatureId,
        signatureHtml,
        quote,
        signatureAbove,
        signatureDelimiter,
      });
    },
    draftBody(parts) {
      return draftBody(parts);
    },
    active,
    focus() {
      editor.commands.focus('end');
    },
  };
}
