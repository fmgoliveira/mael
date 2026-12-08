/**
 * Editing a signature for one message, in place: the signature's own markup (tables, fonts, colours, inline
 * styles, links, images) stays exactly as it is and only its text changes. The signature is drawn in a
 * script-free frame; its body is made editable from outside, and every input that would add or change
 * markup is refused (formatting, new paragraphs, pasted or dropped HTML). A new line is a `<br>`, and
 * pasted content goes in as plain text.
 */

/** Input types that only change text (or undo such a change). */
const TEXT_ONLY = new Set([
  'insertText',
  'insertReplacementText',
  'insertCompositionText',
  'insertFromComposition',
  'deleteCompositionText',
  'deleteByComposition',
  'insertLineBreak',
  'deleteContentBackward',
  'deleteContentForward',
  'deleteWordBackward',
  'deleteWordForward',
  'deleteSoftLineBackward',
  'deleteSoftLineForward',
  'deleteHardLineBackward',
  'deleteHardLineForward',
  'deleteEntireSoftLine',
  'deleteByCut',
  'historyUndo',
  'historyRedo',
]);

/** Whether an `InputEvent.inputType` may go ahead in a text-only signature edit. */
export function textOnlyInput(type: string): boolean {
  return TEXT_ONLY.has(type);
}

/**
 * Makes the body of [doc] (the signature's frame) editable for text only and reports its HTML after each
 * change. Returns a function that ends editing.
 */
export function editSignatureText(doc: Document, onchange: (html: string) => void): () => void {
  const body = doc.body;
  const insert = (text: string) => {
    // execCommand keeps the browser's undo history; it is still the only way to do that.
    if (text) doc.execCommand('insertText', false, text);
  };
  const before = (e: InputEvent) => {
    if (e.inputType === 'insertParagraph') {
      e.preventDefault();
      doc.execCommand('insertLineBreak');
      return;
    }
    if (e.inputType === 'insertFromPaste' || e.inputType === 'insertFromDrop') {
      e.preventDefault();
      insert(e.dataTransfer?.getData('text/plain') ?? '');
      return;
    }
    if (!textOnlyInput(e.inputType)) e.preventDefault();
  };
  // Some engines paste without a beforeinput that carries the data: take the plain text here.
  const paste = (e: ClipboardEvent) => {
    e.preventDefault();
    insert(e.clipboardData?.getData('text/plain') ?? '');
  };
  const drop = (e: DragEvent) => e.preventDefault();
  const input = () => onchange(body.innerHTML);
  body.contentEditable = 'true';
  body.spellcheck = true;
  body.addEventListener('beforeinput', before);
  body.addEventListener('paste', paste);
  body.addEventListener('drop', drop);
  body.addEventListener('input', input);
  return () => {
    body.removeEventListener('beforeinput', before);
    body.removeEventListener('paste', paste);
    body.removeEventListener('drop', drop);
    body.removeEventListener('input', input);
    body.removeAttribute('contenteditable');
  };
}
