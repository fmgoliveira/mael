import type { MessageWarning } from '../proto/MessageWarning';

/** Plain-words reason for one phishing hint. */
export function warningText(w: MessageWarning): string {
  const d = w.detail ?? '';
  switch (w.kind) {
    case 'auth_failed':
      return `The sender checks (${d || 'SPF, DKIM or DMARC'}) failed, so this message may not come from who it says.`;
    case 'reply_to_mismatch':
      return `Replies would go to ${d || 'another domain'}, not to the sender’s own domain.`;
    case 'lookalike_domain':
      return `The sender’s domain looks like ${d || 'one you write to'}, which you have written to.`;
    case 'display_name_spoof':
      return `The sender’s name shows ${d || 'another address'}, which is not the address it was sent from.`;
  }
}

/** Banners the user dismissed in this session, by message id. Trusting a sender persists instead. */
const dismissed = new Set<string>();

/** Whether the banner of a message was dismissed. */
export const isDismissed = (id: string): boolean => dismissed.has(id);

/** Hides the banner of a message until the app is reloaded. */
export const dismissWarnings = (id: string): void => void dismissed.add(id);
