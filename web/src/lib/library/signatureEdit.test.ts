import { describe, expect, it } from 'vitest';
import { editSignatureText, textOnlyInput } from './signatureEdit';
import { STYLED_SIGNATURE } from './signatureEdit.fixture';

function frameDoc(html: string): Document {
  const doc = document.implementation.createHTMLDocument('signature');
  doc.body.innerHTML = html;
  return doc;
}

function textNode(doc: Document, text: string): Text {
  const walk = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    if (n.textContent?.includes(text)) return n as Text;
  }
  throw new Error(`no text "${text}"`);
}

function beforeInput(doc: Document, inputType: string): boolean {
  const e = new InputEvent('beforeinput', { inputType, cancelable: true, bubbles: true });
  doc.body.dispatchEvent(e);
  return !e.defaultPrevented;
}

describe('signatureEdit', () => {
  it('allows typing and deleting, never formatting or new markup', () => {
    for (const t of ['insertText', 'insertCompositionText', 'deleteContentBackward', 'historyUndo'])
      expect(textOnlyInput(t)).toBe(true);
    for (const t of [
      'formatBold',
      'formatItalic',
      'formatFontColor',
      'formatRemove',
      'insertParagraph',
      'insertOrderedList',
      'insertFromPaste',
      'insertFromDrop',
      'insertLink',
      'insertHorizontalRule',
    ])
      expect(textOnlyInput(t)).toBe(false);
  });

  it('edits one word and keeps every table, font, colour, link and picture as it was', () => {
    const doc = frameDoc(STYLED_SIGNATURE);
    // The frame's own parse is the baseline: the markup is compared as the browser holds it.
    const before = doc.body.innerHTML;
    expect(before).toBe(STYLED_SIGNATURE);
    const seen: string[] = [];
    editSignatureText(doc, (h) => seen.push(h));
    expect(doc.body.isContentEditable || doc.body.contentEditable === 'true').toBe(true);

    expect(beforeInput(doc, 'insertText')).toBe(true);
    const word = textNode(doc, 'Lead Engineer');
    word.data = word.data.replace('Engineer', 'Architect');
    doc.body.dispatchEvent(new Event('input', { bubbles: true }));

    expect(seen).toEqual([STYLED_SIGNATURE.replace('Lead Engineer', 'Lead Architect')]);
    // Formatting asked for by the keyboard (Ctrl+B) or a menu does not happen.
    expect(beforeInput(doc, 'formatBold')).toBe(false);
    expect(beforeInput(doc, 'formatFontName')).toBe(false);
    expect(beforeInput(doc, 'insertUnorderedList')).toBe(false);
  });

  it('turns Enter into a line break and pastes plain text only', () => {
    const doc = frameDoc('<p>Ada</p>');
    const commands: [string, string | undefined][] = [];
    doc.execCommand = (c: string, _ui?: boolean, v?: string) => {
      commands.push([c, v]);
      return true;
    };
    editSignatureText(doc, () => {});
    expect(beforeInput(doc, 'insertParagraph')).toBe(false);
    const paste = new Event('paste', { cancelable: true, bubbles: true }) as ClipboardEvent;
    Object.defineProperty(paste, 'clipboardData', {
      value: { getData: (t: string) => (t === 'text/plain' ? 'Lovelace' : '<b>Lovelace</b>') },
    });
    doc.body.dispatchEvent(paste);
    expect(paste.defaultPrevented).toBe(true);
    expect(commands).toEqual([
      ['insertLineBreak', undefined],
      ['insertText', 'Lovelace'],
    ]);
  });

  it('stops reporting and is no longer editable once editing ends', () => {
    const doc = frameDoc('<p>Ada</p>');
    const seen: string[] = [];
    const stop = editSignatureText(doc, (h) => seen.push(h));
    stop();
    expect(doc.body.hasAttribute('contenteditable')).toBe(false);
    doc.body.dispatchEvent(new Event('input', { bubbles: true }));
    expect(beforeInput(doc, 'formatBold')).toBe(true);
    expect(seen).toEqual([]);
  });
});
