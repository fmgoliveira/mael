import { describe, expect, it } from 'vitest';
import { draftBody, type BodyParts } from './body';
import fixture from '../../../fixtures/compose-body.json';

/**
 * The web composer's draft bodies for fixed inputs, kept in `web/fixtures/compose-body.json`. The
 * Android device test runs the same inputs through the bundled editor and must get the same bytes,
 * so a message composed on Android is the message the web would send.
 *
 * Regenerate after an intended change: `UPDATE_FIXTURES=1 npx vitest run src/lib/compose/body.fixture.test.ts`.
 */
/** Relative to web/, where vitest runs. */
const FILE = 'fixtures/compose-body.json';
const env = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env;

const quote =
  '<div style="margin-top:16px;color:#6B6A66">On 1 Jan 2026, Ada &lt;ada@example.com&gt; wrote:</div>' +
  '<blockquote style="margin:8px 0 0 4px;padding-left:12px;border-left:3px solid #D6D6D3"><p>Original</p></blockquote>';

const cases: { name: string; input: BodyParts }[] = [
  {
    name: 'empty',
    input: {
      editorHtml: '',
      signatureId: null,
      signatureHtml: '',
      quote: null,
      signatureAbove: true,
      signatureDelimiter: false,
    },
  },
  {
    name: 'formatted text',
    input: {
      editorHtml:
        '<p>Hi <strong>Ada</strong>, <em>see</em> <u>this</u> <s>old</s> <a target="_blank" rel="noopener noreferrer" href="https://example.com">link</a>.</p>' +
        '<ul><li><p>one</p></li><li><p>two</p></li></ul><ol><li><p>first</p></li></ol>' +
        '<blockquote><p>quoted</p></blockquote><p><span style="color: rgb(176, 50, 42); font-size: 18px">big red</span> <code>x = 1</code></p>',
      signatureId: null,
      signatureHtml: '',
      quote: null,
      signatureAbove: true,
      signatureDelimiter: false,
    },
  },
  {
    name: 'reply with signature above the quote',
    input: {
      editorHtml: '<p>Thanks!</p>',
      signatureId: 'sig1',
      signatureHtml: '<table><tr><td><b>Ada Lovelace</b><br>Analyst</td></tr></table>',
      quote,
      signatureAbove: true,
      signatureDelimiter: false,
    },
  },
  {
    name: 'reply with signature below the quote and the -- delimiter',
    input: {
      editorHtml: '<p>Thanks!</p>',
      signatureId: 'sig1',
      signatureHtml: '<b>Ada</b>',
      quote,
      signatureAbove: false,
      signatureDelimiter: true,
    },
  },
];

describe('compose body fixture (shared with the Android editor)', () => {
  const now = cases.map((c) => ({ ...c, output: draftBody(c.input) }));

  it('matches web/fixtures/compose-body.json', async () => {
    if (env?.UPDATE_FIXTURES === '1') {
      // Node only, and only when asked; the app itself has no Node types.
      const fsModule = 'node:fs';
      const fs = (await import(/* @vite-ignore */ fsModule)) as {
        writeFileSync(path: string, data: string): void;
      };
      fs.writeFileSync(FILE, JSON.stringify(now, null, 2) + '\n');
      return;
    }
    expect(fixture).toEqual(now);
  });
});
