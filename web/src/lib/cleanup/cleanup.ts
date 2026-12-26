import type { CleanupResult } from '../proto/CleanupResult';
import type { MailboxId } from '../proto/MailboxId';
import type { NewsletterSender } from '../proto/NewsletterSender';
import type { NewsletterSort } from '../proto/NewsletterSort';
import type { Op } from '../proto/Op';
import type { ThreadId } from '../proto/ThreadId';
import type { TrashedThread } from '../proto/TrashedThread';

export type CleanupWindow = '30' | '90' | '365' | 'all';

export const WINDOWS: { value: CleanupWindow; label: string }[] = [
  { value: '30', label: 'Last 30 days' },
  { value: '90', label: 'Last 90 days' },
  { value: '365', label: 'Last year' },
  { value: 'all', label: 'All time' },
];

export const SORTS: { value: NewsletterSort; label: string }[] = [
  { value: 'volume', label: 'Most mail' },
  { value: 'open_rate', label: 'Least opened' },
  { value: 'last_received', label: 'Most recent' },
];

/** Path and query of `GET /senders/newsletters`. */
export function newsletterPath(p: {
  window: CleanupWindow;
  sort: NewsletterSort;
  account: string;
  includePeople: boolean;
  cursor?: string | null;
}): string {
  const q = new URLSearchParams({ window: p.window, sort: p.sort });
  if (p.account) q.set('account', p.account);
  if (p.includePeople) q.set('include_people', 'true');
  if (p.cursor) q.set('cursor', p.cursor);
  return `/senders/newsletters?${q}`;
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** The exact question asked before anything moves: "Move 142 conversations from 5 senders to Trash?". */
export function confirmText(
  senders: readonly NewsletterSender[],
  o: { unsubscribe: boolean; trash: boolean; trashFuture: boolean },
): string {
  const n = plural(senders.length, 'sender', 'senders');
  const conversations = senders.reduce((sum, s) => sum + s.conversations, 0);
  const clauses: string[] = [];
  if (o.unsubscribe) clauses.push(`Unsubscribe from ${n}`);
  if (o.trash) {
    const moved = plural(conversations, 'conversation', 'conversations');
    clauses.push(
      `${clauses.length ? 'move' : 'Move'} ${moved}${o.unsubscribe ? '' : ` from ${n}`} to Trash`,
    );
  }
  if (o.trashFuture)
    clauses.push(
      o.trash ? 'send their future mail to Trash too' : `Send future mail from ${n} to Trash`,
    );
  return `${clauses.join(' and ')}?`;
}

/** A sender line: "12 messages, 8% opened, 3 a month". */
export function senderStats(s: NewsletterSender): string {
  const pct = Math.round(s.open_rate * 100);
  const perMonth = s.per_month >= 10 ? Math.round(s.per_month) : Math.round(s.per_month * 10) / 10;
  return `${plural(s.received, 'message', 'messages')} · ${pct}% opened · ${perMonth} a month`;
}

/** What a cleanup did, for the toast and the report under the list. */
export function summarize(results: readonly CleanupResult[]): {
  text: string;
  pages: { email: string; url: string }[];
  failed: { email: string; reason: string }[];
  trashed: number;
} {
  const trashed = results.reduce((n, r) => n + r.trashed.length, 0);
  const left = results.filter((r) => r.unsubscribe === 'done' || r.unsubscribe === 'already');
  const pages = results.flatMap((r) =>
    r.unsubscribe === 'page' && r.page_url ? [{ email: r.email, url: r.page_url }] : [],
  );
  const failed = results.flatMap((r) => (r.reason ? [{ email: r.email, reason: r.reason }] : []));
  const bits: string[] = [];
  if (left.length) bits.push(`Unsubscribed from ${plural(left.length, 'sender', 'senders')}`);
  if (trashed) bits.push(`${plural(trashed, 'conversation', 'conversations')} moved to Trash`);
  if (pages.length) bits.push(`${plural(pages.length, 'list needs', 'lists need')} a web page`);
  if (failed.length) bits.push(`${failed.length} could not be finished`);
  return { text: bits.join(' · ') || 'Nothing to do', pages, failed, trashed };
}

/**
 * Operations that put trashed conversations back where they were. A conversation's old labels are
 * split: the folder it sat in (Inbox, or Archive) is restored with a `move`, because the server's
 * `label` op refuses system mailboxes; its own labels come back with one `label` op. Conversations
 * with the same labels share ops (at most 100 conversations each).
 */
export function undoOps(
  trashed: readonly TrashedThread[],
  roles: ReadonlyMap<string, string>,
): Op[] {
  const groups = new Map<string, { labels: MailboxId[]; ids: string[] }>();
  for (const t of trashed) {
    const key = [...t.labels].sort().join('|');
    const g = groups.get(key) ?? { labels: t.labels, ids: [] };
    g.ids.push(t.id);
    groups.set(key, g);
  }
  return [...groups.values()].flatMap((g) => {
    const system = g.labels.filter((l) => (roles.get(l) ?? 'custom') !== 'custom');
    const own = g.labels.filter((l) => !system.includes(l));
    const folder =
      system.find((l) => roles.get(l) === 'inbox') ??
      system.find((l) => roles.get(l) === 'archive');
    const ops: Op[] = [];
    // `label` and `move` ops take at most the ids of one request; keep them modest.
    for (let i = 0; i < g.ids.length; i += 100) {
      const ids = g.ids.slice(i, i + 100) as ThreadId[];
      if (folder) ops.push({ op: 'move', thread_ids: ids, mailbox_id: folder });
      if (own.length) ops.push({ op: 'label', thread_ids: ids, add: own, remove: [] });
    }
    return ops;
  });
}

/** Toggles `key` in a selection; returns a new set. */
export function toggled<T>(set: ReadonlySet<T>, key: T): Set<T> {
  const next = new Set(set);
  if (next.has(key)) next.delete(key);
  else next.add(key);
  return next;
}
