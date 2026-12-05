import type { Address } from '../proto/Address';
import type { Identity } from '../proto/Identity';
import type { Message } from '../proto/Message';
import { displayName, fullTime } from '../format';
import { LIGHT } from '../mail/lightTokens';
import { escapeHtml } from '../mail/render';

export type ReplyKind = 'reply' | 'reply_all' | 'forward';

const lower = (a: Address) => a.email.toLowerCase();

/** De-duplicates by address (first wins), dropping addresses in `exclude`. */
export function uniqueAddresses(
  list: readonly Address[],
  exclude: ReadonlySet<string> = new Set(),
): Address[] {
  const seen = new Set(exclude);
  const out: Address[] = [];
  for (const a of list) {
    const k = lower(a);
    if (!k || seen.has(k)) continue;
    seen.add(k);
    out.push(a);
  }
  return out;
}

/** Who a reply goes to. Replying to your own message answers the people you wrote to. */
export function replyRecipients(
  m: Message,
  kind: Exclude<ReplyKind, 'forward'>,
  own: ReadonlySet<string>,
): { to: Address[]; cc: Address[] } {
  const h = m.headers;
  const fromMe = h.from.some((a) => own.has(lower(a)));
  const primary = fromMe ? h.to : h.reply_to.length ? h.reply_to : h.from;
  if (kind === 'reply') return { to: uniqueAddresses(primary), cc: [] };
  const to = uniqueAddresses([...primary, ...(fromMe ? [] : h.to)], own);
  const cc = uniqueAddresses(h.cc, new Set([...own, ...to.map(lower)]));
  return { to: fromMe ? uniqueAddresses(primary) : to, cc };
}

/** Picks the identity a reply should be sent from: the one the message was addressed to, else the account's default. */
export function pickIdentity(
  identities: readonly Identity[],
  m: Message | undefined,
  accountId: string | undefined,
): Identity | undefined {
  const mine = identities.filter((i) => !accountId || i.account_id === accountId);
  if (m) {
    const addressed = new Set([...m.headers.to, ...m.headers.cc].map(lower));
    const hit = mine.find((i) => addressed.has(i.email.toLowerCase()));
    if (hit) return hit;
  }
  return (
    mine.find((i) => i.is_default) ??
    mine[0] ??
    identities.find((i) => i.is_default) ??
    identities[0]
  );
}

/** "Re: X" / "Fwd: X" without stacking prefixes. */
export function prefixedSubject(subject: string, kind: ReplyKind): string {
  const base = subject.replace(/^\s*((re|fwd?|aw|wg)\s*:\s*)+/i, '').trim();
  return `${kind === 'forward' ? 'Fwd' : 'Re'}: ${base}`;
}

function addr(a: Address): string {
  return a.name ? `${escapeHtml(a.name)} &lt;${escapeHtml(a.email)}&gt;` : escapeHtml(a.email);
}

/**
 * The quoted history appended below the new text. Images are dropped (they are privacy-gated in the reader
 * and cannot be sent without attachment support); everything else the server sanitized is kept.
 */
export function quoteHtml(
  m: Message,
  bodyHtml: string | null,
  bodyText: string | null,
  kind: ReplyKind,
): string {
  const inner = bodyHtml
    ? stripImages(bodyHtml)
    : `<div style="white-space:pre-wrap">${escapeHtml(bodyText ?? '')}</div>`;
  const from = m.headers.from[0];
  if (kind === 'forward') {
    const rows = [
      ['From', m.headers.from.map(addr).join(', ')],
      ['Date', escapeHtml(fullTime(m.headers.date))],
      ['Subject', escapeHtml(m.headers.subject)],
      ['To', m.headers.to.map(addr).join(', ')],
    ]
      .map(([k, v]) => `<div><span style="color:${LIGHT.inkMuted}">${k}:</span> ${v}</div>`)
      .join('');
    return `<div style="margin-top:16px">---------- Forwarded message ----------</div><div style="margin:8px 0 12px">${rows}</div>${inner}`;
  }
  const who = from
    ? from.name
      ? `${escapeHtml(from.name)} &lt;${escapeHtml(from.email)}&gt;`
      : escapeHtml(from.email)
    : 'the sender';
  return (
    `<div style="margin-top:16px;color:${LIGHT.inkMuted}">On ${escapeHtml(fullTime(m.headers.date))}, ${who} wrote:</div>` +
    `<blockquote style="margin:8px 0 0 4px;padding-left:12px;border-left:3px solid ${LIGHT.lineStrong}">${inner}</blockquote>`
  );
}

function stripImages(html: string): string {
  const doc = new DOMParser().parseFromString(html, 'text/html');
  for (const el of doc.querySelectorAll(
    'img, script, iframe, object, embed, form, style, link, meta',
  ))
    el.remove();
  return doc.body.innerHTML;
}

/** Display name used in the pills, e.g. "Ada Lovelace". */
export function pillLabel(a: Address): string {
  return displayName(a);
}
