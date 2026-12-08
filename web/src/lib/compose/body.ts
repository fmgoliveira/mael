import { assemble, signatureText, wrapSignature } from '../library/signature';
import { toEmailHtml, toPlainText } from '../editor/serialize';

/** What goes into a draft's body. */
export interface BodyParts {
  /** The editor's own HTML (not yet email-safe). */
  editorHtml: string;
  signatureId: string | null;
  signatureHtml: string;
  /** Quoted history of a reply or forward. */
  quote: string | null;
  /** Settings `signatureAbove` and `signatureDelimiter`. */
  signatureAbove: boolean;
  signatureDelimiter: boolean;
}

/**
 * The draft's HTML and plain-text bodies. The web composer and the Android editor bundle both use
 * this, so a message reads the same wherever it was written.
 */
export function draftBody(p: BodyParts): { html: string; text: string } {
  const own = toEmailHtml(p.editorHtml);
  const sig = wrapSignature(p.signatureId ?? '', p.signatureHtml);
  const html = assemble(own, sig, p.quote, p.signatureAbove);
  const sigText = signatureText(p.signatureHtml, p.signatureDelimiter, toPlainText);
  const text = toPlainText(assemble(own, '', p.quote, true));
  return {
    html,
    text: sigText
      ? p.signatureAbove
        ? `${toPlainText(own)}\n\n${sigText}\n\n${toPlainText(p.quote ?? '')}`.trim()
        : `${text}\n\n${sigText}`
      : text,
  };
}
