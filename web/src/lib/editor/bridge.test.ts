import { afterEach, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import type { Message } from '../proto/Message';
import { createBridge, type Event } from './bridge';
import { editorExtensions } from './extensions';
import { draftBody } from '../compose/body';
import { quoteHtml } from '../compose/recipients';

let editor: Editor | undefined;

function setup() {
  const host = document.createElement('div');
  document.body.append(host);
  editor = new Editor({ element: host, extensions: editorExtensions() });
  const events: Event[] = [];
  const previews = { signature: [] as string[], quote: [] as (string | null)[] };
  const bridge = createBridge(
    editor,
    { signature: (h) => previews.signature.push(h), quote: (h) => previews.quote.push(h) },
    (e) => events.push(e),
  );
  return { bridge, events, previews, editor };
}

afterEach(() => {
  editor?.destroy();
  editor = undefined;
  document.body.innerHTML = '';
});

const message: Message = {
  id: 'm1',
  thread_id: 't1',
  account_id: 'a1',
  mailbox_ids: [],
  headers: {
    message_id: null,
    subject: 'Plans',
    from: [{ name: 'Ada', email: 'ada@example.com' }],
    to: [{ name: null, email: 'me@example.com' }],
    cc: [],
    bcc: [],
    reply_to: [],
    date: 1_700_000_000_000,
    in_reply_to: null,
    references: [],
  },
  flags: { seen: true, flagged: false, draft: false, answered: false },
  snippet: 'Hi',
  has_attachments: false,
  size: 10,
};

describe('editor bridge', () => {
  it('sets and gets the editor HTML; an empty editor gives an empty string', () => {
    const { bridge } = setup();
    expect(bridge.getHtml()).toBe('');
    bridge.setHtml('<p>Hello <strong>there</strong></p>');
    expect(bridge.getHtml()).toBe('<p>Hello <strong>there</strong></p>');
  });

  it('reports changes and the active marks', () => {
    const { bridge, events } = setup();
    bridge.setHtml('<p>Hi</p>');
    bridge.focus();
    editor!.commands.selectAll();
    expect(bridge.exec('bold')).toBe(true);
    expect(events).toContainEqual({ type: 'change', empty: false });
    expect(bridge.active()).toContain('bold');
    expect(events.filter((e) => e.type === 'state').at(-1)).toEqual({
      type: 'state',
      active: ['bold'],
    });
  });

  it('runs the formatting commands', () => {
    const { bridge } = setup();
    bridge.setHtml('<p>one</p>');
    editor!.commands.selectAll();
    for (const c of ['italic', 'underline', 'strike']) expect(bridge.exec(c)).toBe(true);
    expect(bridge.getHtml()).toBe('<p><em><s><u>one</u></s></em></p>');
    expect(bridge.exec('bulletList')).toBe(true);
    expect(bridge.getHtml()).toContain('<ul><li>');
    expect(bridge.exec('clear')).toBe(true);
    // Lifting the list out leaves TipTap's trailing empty paragraph; every mark and the list are gone.
    expect(bridge.getHtml()).toMatch(/^<p>one<\/p>(<p><\/p>)?$/);
  });

  it('accepts only web and mail links, known colours and sizes', () => {
    const { bridge } = setup();
    bridge.setHtml('<p>site</p>');
    editor!.commands.selectAll();
    expect(bridge.exec('link', 'javascript:alert(1)')).toBe(false);
    expect(bridge.exec('link', 'https://example.com')).toBe(true);
    expect(bridge.getHtml()).toContain('href="https://example.com"');
    expect(bridge.exec('color', 'not-a-token')).toBe(false);
    expect(bridge.exec('color', 'label-red-ink')).toBe(true);
    expect(bridge.getHtml()).toContain('color: rgb(176, 50, 42)');
    expect(bridge.exec('size', '99px')).toBe(false);
    expect(bridge.exec('size', 'large')).toBe(true);
    expect(bridge.getHtml()).toContain('font-size: 18px');
    expect(bridge.exec('nonsense')).toBe(false);
  });

  it('inserts only data: images', () => {
    const { bridge } = setup();
    expect(bridge.insertImage('https://evil.example/x.png', '')).toBe(false);
    expect(bridge.insertImage('data:image/png;base64,iVBORw0KGgo=', 'pic')).toBe(true);
    expect(bridge.getHtml()).toContain('src="data:image/png;base64,iVBORw0KGgo="');
  });

  it('builds the same body as the web composer, signature and quote included', () => {
    const { bridge, previews } = setup();
    bridge.setHtml('<p>Thanks!</p>');
    bridge.insertSignature('sig1', '<b>Ada</b>');
    const quote = bridge.quote(message, '<p>Original</p>', null, 'reply');
    expect(quote).toBe(quoteHtml(message, '<p>Original</p>', null, 'reply'));
    bridge.setQuote(quote);
    expect(previews.signature).toEqual(['<b>Ada</b>']);
    expect(previews.quote).toEqual([quote]);
    for (const [above, delimiter] of [
      [true, false],
      [false, true],
    ] as const) {
      expect(bridge.body(above, delimiter)).toEqual(
        draftBody({
          editorHtml: '<p>Thanks!</p>',
          signatureId: 'sig1',
          signatureHtml: '<b>Ada</b>',
          quote,
          signatureAbove: above,
          signatureDelimiter: delimiter,
        }),
      );
    }
    expect(bridge.body(true, false).html).toContain('data-mael-signature="sig1"');
    const parts = {
      editorHtml: '<p>x</p>',
      signatureId: null,
      signatureHtml: '',
      quote: null,
      signatureAbove: true,
      signatureDelimiter: false,
    };
    expect(bridge.draftBody(parts)).toEqual(draftBody(parts));
  });

  it('splits a saved draft into its signature and the rest', () => {
    const { bridge } = setup();
    expect(
      bridge.extractSignature('<p>Hi</p><div data-mael-signature="s1"><b>Ada</b></div>'),
    ).toEqual({
      id: 's1',
      html: '<b>Ada</b>',
      rest: '<p>Hi</p>',
    });
  });

  it('keeps an in-place signature edit as the signature, block and id included', () => {
    const { bridge, events, previews } = setup();
    bridge.setHtml('<p>Hi</p>');
    bridge.insertSignature('s1', '<p><b>Ada</b> · Engines</p>');
    bridge.signatureEdited('<p><b>Ada</b> · Looms</p>');
    expect(events).toContainEqual({
      type: 'signature',
      id: 's1',
      html: '<p><b>Ada</b> · Looms</p>',
    });
    // The preview already shows what was typed: it is not drawn again (that would lose the caret).
    expect(previews.signature).toEqual(['<p><b>Ada</b> · Engines</p>']);
    // The text typed in the body is untouched, and the signature keeps its own block and id.
    expect(bridge.getHtml()).toBe('<p>Hi</p>');
    const html = bridge.body(true, false).html;
    expect(html).toContain('data-mael-signature="s1"');
    expect(html).toContain('<b>Ada</b> · Looms');
    expect(html).not.toContain('Engines');
    // The same HTML again is no change.
    const count = events.length;
    bridge.signatureEdited('<p><b>Ada</b> · Looms</p>');
    expect(events.length).toBe(count);
  });
});
