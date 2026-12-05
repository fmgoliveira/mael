import type { Category } from '../proto/Category';
import type { Op } from '../proto/Op';
import type { ThreadSummary } from '../proto/ThreadSummary';
import { list } from '../list.svelte';
import { mail } from '../sync/mail.svelte';
import { toasts } from '../toast.svelte';

/** Runs `op`, then offers Undo. Undo withdraws the op if it has not left yet, otherwise sends the inverse. */
async function perform(op: Op, message: string, inverse: Op[], toast = true): Promise<void> {
  const queued = await mail.dispatch(op);
  if (!toast) return;
  toasts.show(message, {
    action: {
      label: 'Undo',
      run: async () => {
        if (await mail.cancel(queued.id)) return;
        for (const inv of inverse) await mail.dispatch(inv);
      },
    },
  });
}

const plural = (n: number, one: string, many: string) =>
  n === 1 ? one : many.replace('{n}', String(n));

function threadsOf(ids: string[]): ThreadSummary[] {
  return ids.map((id) => mail.thread(id)).filter((t): t is ThreadSummary => !!t);
}

/** Threads the action applies to. Pass ids explicitly (row buttons) or leave empty to use selection/cursor. */
function resolve(ids?: string[]): ThreadSummary[] {
  return threadsOf(ids?.length ? ids : list.targets());
}

/** Mark as done (archive). */
export async function done(ids?: string[]): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  list.settleAfterRemoval(tids);
  await perform(
    { op: 'archive', thread_ids: tids },
    plural(ts.length, 'Marked as done', '{n} conversations marked as done'),
    [{ op: 'undone', thread_ids: tids }],
  );
}

/** Move done threads back to the inbox. */
export async function notDone(ids?: string[]): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  list.settleAfterRemoval(tids);
  await perform(
    { op: 'undone', thread_ids: tids },
    plural(ts.length, 'Moved back to the inbox', '{n} conversations moved back'),
    [{ op: 'archive', thread_ids: tids }],
  );
}

/** Pin or unpin. With no explicit value, pins unless every target is already pinned. */
export async function pin(ids?: string[], pinned?: boolean): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const value = pinned ?? !ts.every((t) => t.pinned);
  const tids = ts.map((t) => t.id);
  await perform(
    { op: 'pin', thread_ids: tids, pinned: value },
    value ? 'Pinned' : 'Unpinned',
    [{ op: 'pin', thread_ids: tids, pinned: !value }],
    false,
  );
}

/** Mark read or unread. With no explicit value, toggles based on the first target. */
export async function markRead(ids?: string[], read?: boolean): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const value = read ?? ts.some((t) => t.unread);
  await perform({ op: 'mark_read', thread_ids: ts.map((t) => t.id), read: value }, '', [], false);
}

/** Delete (move to Trash). */
export async function trash(ids?: string[]): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  list.settleAfterRemoval(tids);
  // Restore every thread's exact previous labels (and pin) on undo.
  const inverse: Op[] = ts.flatMap((t) => {
    const trashId = mail.mb.find(t.account_id, 'trash');
    const ops: Op[] = [
      { op: 'label', thread_ids: [t.id], add: t.labels, remove: trashId ? [trashId] : [] },
    ];
    if (t.pinned) ops.push({ op: 'pin', thread_ids: [t.id], pinned: true });
    return ops;
  });
  await perform(
    { op: 'trash', thread_ids: tids },
    plural(ts.length, 'Moved to Trash', '{n} conversations moved to Trash'),
    inverse,
  );
}

/** Move to one mailbox. */
export async function move(ids: string[] | undefined, mailboxId: string): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const name = mail.mb.get(mailboxId)?.name ?? 'folder';
  list.settleAfterRemoval(ts.map((t) => t.id));
  const inverse: Op[] = ts.map((t) => ({
    op: 'label',
    thread_ids: [t.id],
    add: t.labels,
    remove: [mailboxId],
  }));
  await perform(
    { op: 'move', thread_ids: ts.map((t) => t.id), mailbox_id: mailboxId },
    `Moved to ${name}`,
    inverse,
  );
}

/** Add and remove labels. */
export async function label(
  ids: string[] | undefined,
  add: string[],
  remove: string[],
): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  await perform({ op: 'label', thread_ids: ts.map((t) => t.id), add, remove }, 'Labels updated', [
    { op: 'label', thread_ids: ts.map((t) => t.id), add: remove, remove: add },
  ]);
}

/** Move to a Smart Inbox category and teach the sender rule. */
export async function setCategory(ids: string[] | undefined, category: Category): Promise<void> {
  const ts = resolve(ids).filter((t) => t.category !== category);
  if (!ts.length) return;
  // Undo per previous category so mixed selections restore exactly.
  const inverse: Op[] = [];
  const byPrev = new Map<Category, string[]>();
  for (const t of ts) byPrev.set(t.category, [...(byPrev.get(t.category) ?? []), t.id]);
  for (const [prev, tids] of byPrev)
    inverse.push({ op: 'set_category', thread_ids: tids, category: prev, apply_to_sender: true });
  await perform(
    { op: 'set_category', thread_ids: ts.map((t) => t.id), category, apply_to_sender: true },
    `Moved to ${category[0]!.toUpperCase()}${category.slice(1)}. Future mail from this sender goes there too.`,
    inverse,
  );
}

/** Actions that take no arguments, by id (for shortcuts and the command palette). */
export type Action = 'done' | 'not_done' | 'pin' | 'toggle_read' | 'trash';

/** Runs a named action on the current selection or cursor. */
export function run(action: Action): Promise<void> {
  switch (action) {
    case 'done':
      return done();
    case 'not_done':
      return notDone();
    case 'pin':
      return pin();
    case 'toggle_read':
      return markRead();
    case 'trash':
      return trash();
  }
}
