/**
 * Pre-send checks (#119): a forgotten attachment (here), the wrong sending account and unusual
 * recipients (the server, `POST /compose/check`). Findings are advice: the person can always send.
 * Android has the same checks in `ui/composer/PreSend.kt`; keep the wording in step.
 */
import { api } from '../api';
import type { ComposeCheckRequest } from '../proto/ComposeCheckRequest';
import type { ComposeCheckResponse } from '../proto/ComposeCheckResponse';
import type { ComposeKind } from '../proto/ComposeKind';
import type { ComposeWarning } from '../proto/ComposeWarning';
import { settings } from '../settings.svelte';
import { toPlainText } from '../editor/serialize';

/** The server may take this long; after that the message goes without its answer. */
export const CHECK_TIMEOUT_MS = 800;

/** One line in the dialog: what is wrong and why it matters. */
export interface Finding {
  id: string;
  text: string;
  why: string;
  /** Address for "Don't warn about this recipient again". */
  trust?: string;
}

// English and Portuguese. Letters around the word are checked, so "unattached" and "anexos" differ.
const MENTIONS =
  /(?<![\p{L}])(attach(?:ed|ment|ments|ing)?|enclosed|enclosure|anex(?:o|os|ei|ou|ado|ada|ados|adas)|em anexo|segue(?:m)? (?:em )?anexo)(?![\p{L}])/iu;

/** The text the person wrote: quoted replies (`<blockquote>`) are not theirs. The signature is kept apart from the editor. */
function written(editorHtml: string): string {
  const own = editorHtml.replace(/<blockquote\b[\s\S]*?<\/blockquote>/gi, ' ');
  return toPlainText(own);
}

/** Whether the body talks about an attachment while the message carries none. */
export function forgottenAttachment(editorHtml: string, files: { content_id: string | null }[]) {
  if (files.some((f) => !f.content_id)) return false;
  return MENTIONS.test(written(editorHtml));
}

function who(a: string | null | undefined): string {
  return a ?? 'this address';
}

/** The dialog text of a server warning. */
export function describe(w: ComposeWarning): Finding {
  const r = who(w.recipient);
  switch (w.kind) {
    case 'account_not_addressed':
      return {
        id: `acct-${w.other}`,
        text: `The original was sent to ${who(w.other)}, but this reply goes out from another address.`,
        why: 'The other person may not recognise the sender, or may reply to the wrong inbox.',
      };
    case 'account_usual_other':
      return {
        id: `usual-${w.recipient}`,
        text: `You usually write to ${r} from ${who(w.other)}.`,
        why: 'You have not written to them from the address selected in From.',
      };
    case 'recipient_typo':
      return {
        id: `typo-${w.recipient}`,
        text: `${r} is new. Did you mean ${who(w.other)}?`,
        why: 'You have never written to or heard from this address, and it looks like a known one.',
        trust: w.recipient ?? undefined,
      };
    case 'recipient_new_domain':
      return {
        id: `domain-${w.recipient}`,
        text: `${r} is outside this conversation, which has only been with ${who(w.other)}.`,
        why: 'Adding someone from another organisation shares the whole thread with them.',
        trust: w.recipient ?? undefined,
      };
    case 'recipient_reply_all':
      return {
        id: 'reply-all',
        text: `This reply goes to ${w.count ?? 'many'} people.`,
        why: 'Check that everyone needs to see it.',
      };
  }
}

export interface PreSendInput {
  editorHtml: string;
  attachments: { content_id: string | null }[];
  identityId: string;
  kind: ComposeKind;
  source: string | null;
  to: string[];
  cc: string[];
  bcc: string[];
  /** Files sent as download links: they are not attachments, and a talk of "attached" is about them. */
  linked?: number;
  /** Links that would be dead by the time a scheduled message goes out. */
  expiring?: { filename: string; expires_at: number }[];
}

/** All findings for a message about to go out; an unreachable or slow server only means fewer checks. */
export async function preSend(input: PreSendInput): Promise<Finding[]> {
  const out: Finding[] = [];
  const s = settings.value;
  if (
    s.presendAttachment &&
    !input.linked &&
    forgottenAttachment(input.editorHtml, input.attachments)
  ) {
    out.push({
      id: 'attachment',
      text: 'You mention an attachment, but nothing is attached.',
      why: 'Your message says “attached”, “enclosed” or “anexo”.',
    });
  }
  for (const l of input.expiring ?? []) {
    out.push({
      id: `expires-${l.filename}`,
      text: `The link to ${l.filename} stops working on ${new Date(l.expires_at).toLocaleDateString(undefined, { dateStyle: 'long' })}, before this message is sent.`,
      why: 'The person reading it would find a dead link. Make a new link with a longer expiry.',
    });
  }
  if (s.presendAccount || s.presendRecipient) {
    const body: ComposeCheckRequest = {
      identity_id: input.identityId,
      kind: input.kind,
      source: input.source,
      to: input.to,
      cc: input.cc,
      bcc: input.bcc,
      check_account: s.presendAccount,
      check_recipients: s.presendRecipient,
    };
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), CHECK_TIMEOUT_MS);
    try {
      const r = await api.post<ComposeCheckResponse>('/compose/check', body, ctl.signal);
      out.push(...r.warnings.map(describe));
    } catch {
      /* never hold a message back because a check could not run */
    } finally {
      clearTimeout(timer);
    }
  }
  return out;
}

/** "Don't warn about this recipient again". */
export function trustRecipient(email: string): Promise<unknown> {
  return api.post('/compose/trust', { email });
}
