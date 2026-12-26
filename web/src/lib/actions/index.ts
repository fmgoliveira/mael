import { markLeave } from '../motion';
import type { BundleChoice } from '../proto/BundleChoice';
import type { Category } from '../proto/Category';
import type { Op } from '../proto/Op';
import type { ThreadSummary } from '../proto/ThreadSummary';
import { list } from '../list.svelte';
import { mail } from '../sync/mail.svelte';
import { whenText } from '../schedule';
import { toasts } from '../toast.svelte';
import { ui } from '../ui.svelte';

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

/** The threads leave the list: the cursor moves to a neighbour and an open conversation closes. */
function leave(tids: string[]): void {
  list.settleAfterRemoval(tids);
  if (tids.length) ui.threadsLeft(tids);
}

/** Mark as done (archive). */
export async function done(ids?: string[]): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  leave(tids);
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
  leave(tids);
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

/**
 * Mark read or unread. With no explicit value, marks read if any target is unread.
 * Marking unread closes an open conversation (reading it would mark it read again).
 * `quiet` is for the automatic mark-read on opening: no toast.
 */
export async function markRead(
  ids?: string[],
  read?: boolean,
  opts: { quiet?: boolean } = {},
): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const value = read ?? ts.some((t) => t.unread);
  const tids = ts.map((t) => t.id);
  if (!value) ui.threadsLeft(tids);
  // Undo restores only the conversations this changed.
  const changed = ts.filter((t) => t.unread === value).map((t) => t.id);
  const inverse: Op[] = changed.length
    ? [{ op: 'mark_read', thread_ids: changed, read: !value }]
    : [];
  await perform(
    { op: 'mark_read', thread_ids: tids, read: value },
    value
      ? plural(ts.length, 'Marked as read', '{n} conversations marked as read')
      : plural(ts.length, 'Marked as unread', '{n} conversations marked as unread'),
    inverse,
    !opts.quiet,
  );
}

/**
 * Operations that put a conversation back where it was. The server's `label` op refuses system
 * mailboxes (Inbox, Archive, Trash, ...), so the folder it sat in (Inbox, else Archive) comes back
 * with a `move` and only its own labels with a `label` op. `remove` are mailboxes to take off again
 * (system ones need no op: the `move` already leaves them).
 */
function restoreOps(t: ThreadSummary, remove: string[]): Op[] {
  const folder =
    t.labels.find((l) => mail.mb.roleOf(l) === 'inbox') ??
    t.labels.find((l) => mail.mb.roleOf(l) === 'archive');
  const own = t.labels.filter((l) => mail.mb.roleOf(l) === 'custom');
  const off = remove.filter((l) => mail.mb.roleOf(l) === 'custom');
  const ops: Op[] = [];
  if (folder) ops.push({ op: 'move', thread_ids: [t.id], mailbox_id: folder });
  if (own.length || off.length)
    ops.push({ op: 'label', thread_ids: [t.id], add: own, remove: off });
  return ops;
}

/** Delete (move to Trash). */
export async function trash(ids?: string[]): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  leave(tids);
  // Restore every thread's exact previous labels (and pin) on undo.
  const inverse: Op[] = ts.flatMap((t) => {
    const ops: Op[] = restoreOps(t, []);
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
  leave(ts.map((t) => t.id));
  const inverse: Op[] = ts.flatMap((t) => restoreOps(t, [mailboxId]));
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

/** A fresh id for a label created on this device. */
export function newLabelId(): string {
  return `mb-${crypto.randomUUID().replace(/-/g, '')}`;
}

/**
 * Creates the label `name` in `accountId` and adds it to the threads of that account, in one batch: the
 * label op uses the new id, which the server gives the mailbox. Returns the new id.
 */
export async function createLabel(
  ids: string[],
  accountId: string,
  name: string,
  id: string = newLabelId(),
): Promise<string> {
  await mail.dispatch({ op: 'create_label', mailbox_id: id, account_id: accountId, name });
  const ts = threadsOf(ids).filter((t) => t.account_id === accountId);
  if (ts.length)
    await mail.dispatch({ op: 'label', thread_ids: ts.map((t) => t.id), add: [id], remove: [] });
  return id;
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

/** Snooze: gone from the inbox until `at` (epoch ms). */
export async function snooze(ids: string[] | undefined, at: number): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  markLeave('snooze');
  leave(tids);
  await perform({ op: 'snooze', thread_ids: tids, until: at }, `Snoozed until ${whenText(at)}`, [
    { op: 'unsnooze', thread_ids: tids },
  ]);
}

/** Bring snoozed conversations back to the inbox now. */
export async function unsnooze(ids?: string[]): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  leave(tids);
  await perform(
    { op: 'unsnooze', thread_ids: tids },
    plural(ts.length, 'Back in the inbox', '{n} conversations back in the inbox'),
    ts
      .filter((t) => t.snoozed_until)
      .map((t) => ({ op: 'snooze', thread_ids: [t.id], until: t.snoozed_until! })),
  );
}

/** Set (or with `null` clear) the "nobody answered" reminder on conversations whose last message is yours. */
export async function remind(ids: string[] | undefined, days: number | null): Promise<void> {
  const ts = resolve(ids);
  if (!ts.length) return;
  const tids = ts.map((t) => t.id);
  await perform(
    { op: 'remind', thread_ids: tids, after_days: days },
    days
      ? `We will remind you in ${days} ${days === 1 ? 'day' : 'days'} if nobody answers.`
      : 'Reminder removed',
    ts.map((t) => ({
      op: 'remind',
      thread_ids: [t.id],
      after_days:
        t.reminder_at && t.reminder_at > Date.now()
          ? Math.max(1, Math.round((t.reminder_at - Date.now()) / 86_400_000))
          : null,
    })),
  );
}

/** Let a sender in from "New senders" (their mail reaches the inbox from now on). */
export async function allowSender(email: string): Promise<void> {
  await perform({ op: 'allow_sender', email }, `Allowed ${email}. Their mail goes to your inbox.`, [
    { op: 'block_sender', email },
  ]);
}

/** Saves the private note of a conversation (empty removes it). Quiet: no toast, the note card shows the state. */
export async function setNote(threadId: string, text: string): Promise<void> {
  await mail.dispatch({ op: 'set_note', thread_id: threadId, text });
}

/** Choose how conversations from a sender are bundled: automatically, never, or always in one bundle. */
export async function setBundle(email: string, choice: BundleChoice): Promise<void> {
  const text: Record<BundleChoice, string> = {
    auto: `Mael decides how to bundle ${email} again.`,
    never: `${email} will no longer be bundled.`,
    receipts: `${email} is always bundled with Receipts.`,
    deliveries: `${email} is always bundled with Deliveries.`,
    dev: `${email} is always bundled with Code & dev.`,
  };
  await perform({ op: 'set_bundle', email, choice }, text[choice], [
    { op: 'set_bundle', email, choice: 'auto' },
  ]);
}

/** Stop phishing warnings for a sender, on every device. Their current warnings go away. */
export async function trustSender(email: string): Promise<void> {
  await mail.dispatch({ op: 'trust_sender', email });
  toasts.show(`Trusted ${email}. Mael will not warn about their mail.`);
}

/** Block a sender: their mail is moved to Spam (or Trash, see Settings → Gatekeeper). `threadIds` leave the list with them. */
export async function blockSender(email: string, threadIds: string[] = []): Promise<void> {
  leave(threadIds);
  await perform({ op: 'block_sender', email }, `Blocked ${email}`, [{ op: 'allow_sender', email }]);
}

/** Leave the mailing list this conversation came from. */
export async function unsubscribe(threadId: string, markDone: boolean): Promise<void> {
  leave(markDone ? [threadId] : []);
  await perform(
    { op: 'unsubscribe', thread_id: threadId, mark_done: markDone },
    markDone ? 'Unsubscribed. Mail from this sender is marked done.' : 'Unsubscribed',
    [],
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
