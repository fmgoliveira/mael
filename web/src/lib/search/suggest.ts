/**
 * Suggestions for the search box: values for the operator being typed (`is:`, `in:`, `label:`…) and
 * operator names for a word that starts one. Contacts for `from:` / `to:` come from the server.
 */
import type { Account } from '../proto/Account';
import type { Mailbox } from '../proto/Mailbox';

export const OPERATORS = [
  'from',
  'to',
  'subject',
  'note',
  'has',
  'is',
  'in',
  'label',
  'account',
  'category',
  'before',
  'after',
] as const;
export type Operator = (typeof OPERATORS)[number];

const HINT: Record<Operator, string> = {
  from: 'Sender',
  to: 'Recipient',
  subject: 'Words in the subject',
  note: 'Words in your private notes',
  has: 'has:attachment',
  is: 'Unread, read, starred, pinned, draft',
  in: 'Folder: inbox, sent, done…',
  label: 'Your folders and labels',
  account: 'One account',
  category: 'People, invitations, notifications, newsletters',
  before: 'Date (YYYY-MM-DD)',
  after: 'Date (YYYY-MM-DD)',
};

/** The operator being typed at the end of `text`: `-is:un` → { neg: '-', op: 'is', q: 'un' }. */
export function operatorAt(
  text: string,
): { neg: string; op: Operator; q: string; start: number } | null {
  const m = /(?:^|\s)(-?)([a-z]+):([^\s"]*)$/i.exec(text);
  if (!m) return null;
  const op = m[2]!.toLowerCase() as Operator;
  if (!OPERATORS.includes(op)) return null;
  const start = text.length - m[0].trimStart().length;
  return { neg: m[1]!, op, q: m[3]!, start };
}

/** A word at the end of `text` that starts an operator name (`ha` → `has:`). */
export function operatorNameAt(text: string): { word: string; start: number } | null {
  const m = /(?:^|\s)(-?[a-z]{2,})$/i.exec(text);
  if (!m) return null;
  const word = m[1]!;
  const bare = word.replace(/^-/, '').toLowerCase();
  if (!OPERATORS.some((o) => o.startsWith(bare) && o !== bare)) return null;
  return { word, start: text.length - word.length };
}

/** Operator names that complete `word`, with what each one is for. */
export function operatorNames(word: string): { op: Operator; token: string; hint: string }[] {
  const neg = word.startsWith('-') ? '-' : '';
  const bare = word.replace(/^-/, '').toLowerCase();
  return OPERATORS.filter((o) => o.startsWith(bare) && o !== bare).map((op) => ({
    op,
    token: `${neg}${op}:`,
    hint: HINT[op],
  }));
}

export interface SuggestContext {
  mailboxes: readonly Mailbox[];
  accounts: readonly Account[];
  now: number;
}

/** One value suggestion: what the list shows, and the complete token it adds (`label:"q1 plans"`). */
export interface ValueSuggestion {
  label: string;
  sub?: string;
  token: string;
}

const ROLE_NAMES: Partial<Record<Mailbox['role'], string>> = {
  inbox: 'Inbox',
  sent: 'Sent',
  drafts: 'Drafts',
  archive: 'Done',
  snoozed: 'Snoozed',
  spam: 'Spam',
  trash: 'Trash',
};
const CATEGORIES = ['people', 'invitations', 'notifications', 'newsletters'];

/** A value as the server reads it: lower-case, quoted when it has spaces. */
const quoteIf = (v: string) => (/\s/.test(v) ? `"${v}"` : v);

function day(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** Values for `op` matching what was typed so far. Contacts (`from`, `to`) are not here. */
export function valueSuggestions(
  op: Operator,
  q: string,
  ctx: SuggestContext,
  neg = '',
): ValueSuggestion[] {
  const all = ((): { label: string; sub?: string; value: string }[] => {
    switch (op) {
      case 'has':
        return [{ label: 'attachment', sub: 'Has files attached', value: 'attachment' }];
      case 'is':
        return ['unread', 'read', 'starred', 'pinned', 'draft'].map((v) => ({
          label: v,
          value: v,
        }));
      case 'category':
        return CATEGORIES.map((v) => ({ label: v, value: v }));
      case 'in': {
        const roles = Object.entries(ROLE_NAMES).map(([role, name]) => ({
          label: role,
          sub: name !== role ? name : undefined,
          value: role,
        }));
        return [...roles, ...customs(ctx.mailboxes)];
      }
      case 'label':
        return customs(ctx.mailboxes);
      case 'account':
        return ctx.accounts.map((a) => ({ label: a.name, sub: a.email, value: a.email }));
      case 'before':
      case 'after': {
        const d = 86_400_000;
        return [
          { label: 'Today', value: day(ctx.now) },
          { label: 'Yesterday', value: day(ctx.now - d) },
          { label: 'A week ago', value: day(ctx.now - 7 * d) },
          { label: 'A month ago', value: day(ctx.now - 30 * d) },
          { label: 'A year ago', value: day(ctx.now - 365 * d) },
        ].map((x) => ({ label: x.label, sub: x.value, value: x.value }));
      }
      default:
        return [];
    }
  })();
  const needle = q.toLowerCase().replace(/^"/, '');
  return all
    .filter(
      (s) =>
        !needle ||
        s.value.toLowerCase().includes(needle) ||
        s.label.toLowerCase().includes(needle) ||
        (s.sub ?? '').toLowerCase().includes(needle),
    )
    .slice(0, 20)
    .map((s) => ({ label: s.label, sub: s.sub, token: `${neg}${op}:${quoteIf(s.value)}` }));
}

/** Custom folders and labels by name, each name once. */
function customs(mailboxes: readonly Mailbox[]): { label: string; value: string }[] {
  const seen = new Set<string>();
  const out: { label: string; value: string }[] = [];
  for (const m of mailboxes) {
    if (m.role !== 'custom') continue;
    const v = m.name.toLowerCase();
    if (seen.has(v)) continue;
    seen.add(v);
    out.push({ label: m.name, value: v });
  }
  return out.sort((a, b) => a.label.localeCompare(b.label));
}
