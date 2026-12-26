import type { Account } from '../proto/Account';
import type { Category } from '../proto/Category';
import type { Mailbox } from '../proto/Mailbox';
import type { Op } from '../proto/Op';
import type { ThreadSummary } from '../proto/ThreadSummary';

/** Pure helpers shared by the store, the actions and the list: views, ordering and the optimistic overlay. */

/** A view id as used in routes and `GET /threads?view=`. */
export type ViewId = string;

export const CATEGORIES: Category[] = ['people', 'invitations', 'notifications', 'newsletters'];

/** Lookup of mailboxes by id and by (account, role), built from the synced mailbox list. */
export class MailboxIndex {
  private byId = new Map<string, Mailbox>();
  private byRole = new Map<string, string>();

  constructor(mailboxes: Iterable<Mailbox>) {
    for (const m of mailboxes) {
      this.byId.set(m.id, m);
      if (m.role !== 'custom') this.byRole.set(`${m.account_id}:${m.role}`, m.id);
    }
  }

  get(id: string): Mailbox | undefined {
    return this.byId.get(id);
  }
  roleOf(id: string): Mailbox['role'] | undefined {
    return this.byId.get(id)?.role;
  }
  /** Mailbox id of `role` in `accountId`, when the account has one. */
  find(accountId: string, role: Mailbox['role']): string | undefined {
    return this.byRole.get(`${accountId}:${role}`);
  }
  hasRole(t: ThreadSummary, role: Mailbox['role']): boolean {
    return t.labels.some((l) => this.byId.get(l)?.role === role);
  }
}

/** Newest first, ties broken by id, exactly like the server's paging order. */
export function compareThreads(a: ThreadSummary, b: ThreadSummary): number {
  return sortDate(b) - sortDate(a) || (a.id < b.id ? 1 : a.id > b.id ? -1 : 0);
}

/** Where a thread sorts: its last message, or later when a snooze or reminder brought it back. */
export function sortDate(t: ThreadSummary): number {
  return Math.max(t.last_date, t.sort_date ?? 0);
}

/** Is the thread in the inbox for display? A reminder brings an answered-or-archived thread back. */
function inInbox(t: ThreadSummary, mb: MailboxIndex): boolean {
  return !t.screened && (mb.hasRole(t, 'inbox') || t.wake_reason === 'reminder');
}

/**
 * Messages a conversation shows. A discarded draft (a draft that is only in Trash) is left out,
 * as Gmail does, unless the conversation is opened from Trash.
 */
export function conversationMessages<
  M extends { flags: { draft: boolean }; mailbox_ids: string[] },
>(messages: M[], mb: MailboxIndex, view: ViewId): M[] {
  if (view === 'trash') return messages;
  const shown = messages.filter(
    (m) =>
      !m.flags.draft ||
      m.mailbox_ids.length === 0 ||
      !m.mailbox_ids.every((id) => mb.get(id)?.role === 'trash'),
  );
  // A conversation that is nothing but discarded drafts still shows them.
  return shown.length ? shown : messages;
}

/** Does `t` belong in `view`? Mirrors `mael_store::threads::list_page`. */
export function inView(t: ThreadSummary, view: ViewId, mb: MailboxIndex): boolean {
  const sep = view.indexOf(':');
  const head = sep < 0 ? view : view.slice(0, sep);
  const arg = sep < 0 ? '' : view.slice(sep + 1);
  switch (head) {
    case 'all_inboxes':
      return inInbox(t, mb);
    case 'snoozed':
      return t.snoozed_until != null;
    case 'new_senders':
      return !!t.screened && mb.hasRole(t, 'inbox');
    case 'account':
      return t.account_id === arg;
    case 'mailbox':
      return t.labels.includes(arg);
    case 'pinned':
      return t.pinned;
    case 'drafts':
      return mb.hasRole(t, 'drafts');
    case 'sent':
      return mb.hasRole(t, 'sent');
    case 'done':
      // Filed away (archive or a folder of its own), nothing left in the inbox.
      return (
        t.snoozed_until == null &&
        (mb.hasRole(t, 'archive') || mb.hasRole(t, 'custom')) &&
        !mb.hasRole(t, 'inbox') &&
        !mb.hasRole(t, 'spam') &&
        !mb.hasRole(t, 'trash')
      );
    case 'spam':
      return mb.hasRole(t, 'spam');
    case 'trash':
      return mb.hasRole(t, 'trash');
    case 'category':
      return t.category === arg && inInbox(t, mb);
    default:
      return false;
  }
}

/** Human title of a view for headers and the command palette. */
export function viewTitle(view: ViewId, accounts: Account[], mailboxes: MailboxIndex): string {
  const sep = view.indexOf(':');
  const head = sep < 0 ? view : view.slice(0, sep);
  const arg = sep < 0 ? '' : view.slice(sep + 1);
  switch (head) {
    case 'all_inboxes':
      return 'All inboxes';
    case 'pinned':
      return 'Pinned';
    case 'snoozed':
      return 'Snoozed';
    case 'scheduled':
      return 'Scheduled';
    case 'new_senders':
      return 'New senders';
    case 'drafts':
      return 'Drafts';
    case 'sent':
      return 'Sent';
    case 'done':
      return 'Done';
    case 'spam':
      return 'Spam';
    case 'trash':
      return 'Trash';
    case 'account':
      return accounts.find((a) => a.id === arg)?.name ?? 'Account';
    case 'mailbox':
      return mailboxes.get(arg)?.name ?? 'Folder';
    case 'search':
      return arg ? `Search: ${arg}` : 'Search';
    case 'view':
      return 'View';
    case 'category':
      return arg.charAt(0).toUpperCase() + arg.slice(1);
    default:
      return view;
  }
}

/** The thread ids an op touches (empty for ops that are not about threads). */
export function opThreadIds(op: Op): string[] {
  return 'thread_ids' in op ? op.thread_ids : 'thread_id' in op ? [op.thread_id] : [];
}

/**
 * Applies one op to a thread summary the way the server will, so the UI can move at once.
 * Returns the same object when the op has no visible effect on it.
 */
export function applyOp(t: ThreadSummary, op: Op, mb: MailboxIndex): ThreadSummary {
  switch (op.op) {
    case 'archive': {
      const inbox = t.labels.filter((l) => mb.roleOf(l) !== 'inbox');
      const archive = mb.find(t.account_id, 'archive');
      if (archive && !inbox.includes(archive)) inbox.push(archive);
      return { ...t, labels: inbox, snoozed_until: null, wake_reason: null };
    }
    case 'undone': {
      const labels = t.labels.filter((l) => mb.roleOf(l) !== 'archive');
      const inbox = mb.find(t.account_id, 'inbox');
      if (inbox && !labels.includes(inbox)) labels.push(inbox);
      return { ...t, labels };
    }
    case 'trash':
    case 'spam': {
      const target = mb.find(t.account_id, op.op === 'trash' ? 'trash' : 'spam');
      return {
        ...t,
        labels: target ? [target] : [],
        pinned: false,
        snoozed_until: null,
        wake_reason: null,
      };
    }
    case 'move':
      return { ...t, labels: [op.mailbox_id], snoozed_until: null, wake_reason: null };
    case 'label': {
      const labels = t.labels.filter((l) => !op.remove.includes(l));
      for (const a of op.add) if (!labels.includes(a)) labels.push(a);
      return { ...t, labels };
    }
    case 'mark_read':
      return t.unread === !op.read && !(op.read && t.wake_reason)
        ? t
        : { ...t, unread: !op.read, wake_reason: op.read ? null : t.wake_reason };
    case 'snooze':
      return {
        ...t,
        labels: t.labels.filter((l) => mb.roleOf(l) !== 'inbox'),
        snoozed_until: op.until,
        wake_reason: null,
      };
    case 'unsnooze': {
      const inbox = mb.find(t.account_id, 'inbox');
      return {
        ...t,
        labels: inbox && !t.labels.includes(inbox) ? [...t.labels, inbox] : t.labels,
        snoozed_until: null,
      };
    }
    case 'remind':
      return {
        ...t,
        reminder_at: op.after_days ? Date.now() + op.after_days * 86_400_000 : null,
      };
    case 'set_note':
      return (t.note ?? '') === op.text.trim() ? t : { ...t, note: op.text.trim() || undefined };
    case 'pin':
      return t.pinned === op.pinned ? t : { ...t, pinned: op.pinned };
    case 'set_category':
      return t.category === op.category ? t : { ...t, category: op.category };
    default:
      return t;
  }
}

/** Overlays pending ops (oldest first) on the server's truth. */
/** `boxes` plus a mailbox for each pending `create_label` not known yet, so it shows (and ticks) at once. */
export function withPendingLabels(boxes: Mailbox[], pending: readonly Op[]): Mailbox[] {
  const known = new Set(boxes.map((m) => m.id));
  const created: Mailbox[] = [];
  for (const op of pending) {
    if (op.op !== 'create_label' || known.has(op.mailbox_id)) continue;
    known.add(op.mailbox_id);
    created.push({
      id: op.mailbox_id,
      account_id: op.account_id,
      name: op.name,
      role: 'custom',
      parent_id: null,
      unread_count: 0,
      total_count: 0,
    });
  }
  return created.length ? [...boxes, ...created] : boxes;
}

/** Longest label name the server accepts. */
export const MAX_LABEL_NAME = 100;

/**
 * Why `name` cannot be a new label in `accountId`, or null when it can. Same rules as the server's
 * `labels::name_problem`, plus the name must be new in the account (folders count, case ignored).
 */
export function labelNameProblem(name: string, accountId: string, boxes: Mailbox[]): string | null {
  const trimmed = name.trim();
  if (!trimmed) return 'The label needs a name.';
  if (trimmed !== name) return "The name can't start or end with a space.";
  if ([...name].length > MAX_LABEL_NAME) return 'The name is longer than 100 characters.';
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f/\\]/.test(name)) return "The name can't contain / or \\.";
  const lower = name.toLowerCase();
  if (boxes.some((m) => m.account_id === accountId && m.name.toLowerCase() === lower))
    return `A label or folder named ${name} already exists.`;
  return null;
}

export function applyPending(
  base: ThreadSummary,
  pending: readonly Op[],
  mb: MailboxIndex,
): ThreadSummary {
  let t = base;
  for (const op of pending) if (opThreadIds(op).includes(t.id)) t = applyOp(t, op, mb);
  return t;
}

/** The set of thread ids any pending op touches. */
export function touchedIds(pending: readonly Op[]): Set<string> {
  const s = new Set<string>();
  for (const op of pending) for (const id of opThreadIds(op)) s.add(id);
  return s;
}

/** Ids of drafts with a queued save or delete: the server's copy must not overwrite local edits. */
export function draftIdsInQueue(pending: readonly Op[]): Set<string> {
  const s = new Set<string>();
  for (const op of pending) {
    if (op.op === 'save_draft') s.add(op.draft.id);
    if (op.op === 'delete_draft') s.add(op.draft_id);
  }
  return s;
}
