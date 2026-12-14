import type { Op } from '../proto/Op';
import { describe, expect, it } from 'vitest';
import {
  MailboxIndex,
  applyOp,
  applyPending,
  compareThreads,
  conversationMessages,
  inView,
  touchedIds,
} from './model';
import { mailboxes, thread } from '../testing/fixtures';

const mb = new MailboxIndex(mailboxes('a1'));

describe('views', () => {
  it('matches the server rules', () => {
    const inbox = thread('1');
    const done = thread('2', { labels: ['archive-a1'] });
    const pinned = thread('3', { pinned: true, labels: ['archive-a1'] });
    expect(inView(inbox, 'all_inboxes', mb)).toBe(true);
    expect(inView(done, 'all_inboxes', mb)).toBe(false);
    expect(inView(done, 'done', mb)).toBe(true);
    expect(inView(pinned, 'pinned', mb)).toBe(true);
    expect(inView(inbox, 'category:people', mb)).toBe(true);
    expect(inView(done, 'category:people', mb)).toBe(false);
    expect(inView(inbox, 'account:a1', mb)).toBe(true);
    expect(inView(inbox, 'account:zz', mb)).toBe(false);
    expect(inView(inbox, 'mailbox:inbox-a1', mb)).toBe(true);
    expect(inView(inbox, 'nonsense', mb)).toBe(false);
  });

  it('screened threads wait in New senders, not in the inbox or categories', () => {
    const held = thread('1', { screened: true });
    expect(inView(held, 'all_inboxes', mb)).toBe(false);
    expect(inView(held, 'category:people', mb)).toBe(false);
    expect(inView(held, 'new_senders', mb)).toBe(true);
    expect(inView(thread('2'), 'new_senders', mb)).toBe(false);
  });

  it('a reminder brings an archived thread back to the inbox', () => {
    const t = thread('1', { labels: ['archive-a1'], wake_reason: 'reminder' });
    expect(inView(t, 'all_inboxes', mb)).toBe(true);
  });

  it('sorts by the later of last date and the moment a snooze or reminder returned it', () => {
    const old = thread('a', { last_date: 5, sort_date: 20 });
    const fresh = thread('b', { last_date: 10, sort_date: 10 });
    expect([fresh, old].sort(compareThreads).map((t) => t.id)).toEqual(['a', 'b']);
  });

  it('orders newest first and breaks ties by id', () => {
    const a = thread('a', { last_date: 5 });
    const b = thread('b', { last_date: 5 });
    const c = thread('c', { last_date: 9 });
    expect([a, b, c].sort(compareThreads).map((t) => t.id)).toEqual(['c', 'b', 'a']);
  });
});

describe('optimistic ops', () => {
  it('archive moves a thread from the inbox to Done', () => {
    const t = applyOp(thread('1'), { op: 'archive', thread_ids: ['1'] }, mb);
    expect(inView(t, 'all_inboxes', mb)).toBe(false);
    expect(inView(t, 'done', mb)).toBe(true);
  });

  it('undone reverses archive', () => {
    const ops: Op[] = [
      { op: 'archive', thread_ids: ['1'] },
      { op: 'undone', thread_ids: ['1'] },
    ];
    const t = applyPending(thread('1'), ops, mb);
    expect(inView(t, 'all_inboxes', mb)).toBe(true);
    expect(inView(t, 'done', mb)).toBe(false);
  });

  it('pin, read and category change the summary and leave others alone', () => {
    const base = thread('1', { unread: true });
    expect(applyOp(base, { op: 'pin', thread_ids: ['1'], pinned: true }, mb).pinned).toBe(true);
    expect(applyOp(base, { op: 'mark_read', thread_ids: ['1'], read: true }, mb).unread).toBe(
      false,
    );
    expect(
      applyOp(
        base,
        { op: 'set_category', thread_ids: ['1'], category: 'newsletters', apply_to_sender: true },
        mb,
      ).category,
    ).toBe('newsletters');
  });

  it('snooze takes a thread out of the inbox into Snoozed, unsnooze brings it back', () => {
    const snoozed = applyOp(thread('1'), { op: 'snooze', thread_ids: ['1'], until: 5 }, mb);
    expect(snoozed.snoozed_until).toBe(5);
    expect(inView(snoozed, 'all_inboxes', mb)).toBe(false);
    expect(inView(snoozed, 'snoozed', mb)).toBe(true);
    expect(inView(snoozed, 'done', mb)).toBe(false);
    const back = applyOp(snoozed, { op: 'unsnooze', thread_ids: ['1'] }, mb);
    expect(back.snoozed_until).toBeNull();
    expect(inView(back, 'all_inboxes', mb)).toBe(true);
    expect(inView(back, 'snoozed', mb)).toBe(false);
  });

  it('archiving a snoozed thread ends the snooze', () => {
    const snoozed = applyOp(thread('1'), { op: 'snooze', thread_ids: ['1'], until: 5 }, mb);
    const done = applyOp(snoozed, { op: 'archive', thread_ids: ['1'] }, mb);
    expect(done.snoozed_until).toBeNull();
    expect(inView(done, 'done', mb)).toBe(true);
  });

  it('a reminder can be set and cleared', () => {
    const set = applyOp(thread('1'), { op: 'remind', thread_ids: ['1'], after_days: 3 }, mb);
    expect(set.reminder_at).toBeGreaterThan(Date.now() + 2 * 86_400_000);
    expect(
      applyOp(set, { op: 'remind', thread_ids: ['1'], after_days: null }, mb).reminder_at,
    ).toBeNull();
  });

  it('reading clears the "came back" chip', () => {
    const woke = thread('1', { unread: true, wake_reason: 'snooze' });
    expect(
      applyOp(woke, { op: 'mark_read', thread_ids: ['1'], read: true }, mb).wake_reason,
    ).toBeNull();
  });

  it('trash leaves only the trash mailbox and unpins', () => {
    const t = applyOp(thread('1', { pinned: true }), { op: 'trash', thread_ids: ['1'] }, mb);
    expect(t.labels).toEqual(['trash-a1']);
    expect(t.pinned).toBe(false);
  });

  it('only overlays ops that name the thread', () => {
    const ops: Op[] = [{ op: 'pin', thread_ids: ['2'], pinned: true }];
    expect(applyPending(thread('1'), ops, mb).pinned).toBe(false);
    expect([...touchedIds(ops)]).toEqual(['2']);
  });
});

describe('conversationMessages', () => {
  const msg = (id: string, draft: boolean, mailbox_ids: string[]) => ({
    id,
    flags: { draft },
    mailbox_ids,
  });

  it('leaves out drafts that were discarded to Trash', () => {
    const list = [
      msg('m1', false, ['inbox-a1']),
      msg('d1', true, ['trash-a1']),
      msg('d2', true, ['drafts-a1']),
      msg('m2', false, ['sent-a1']),
    ];
    expect(conversationMessages(list, mb, 'all_inboxes').map((m) => m.id)).toEqual([
      'm1',
      'd2',
      'm2',
    ]);
  });

  it('keeps them when the conversation is opened from Trash, or when nothing else is left', () => {
    const list = [msg('m1', false, ['trash-a1']), msg('d1', true, ['trash-a1'])];
    expect(conversationMessages(list, mb, 'trash')).toHaveLength(2);
    const only = [msg('d1', true, ['trash-a1'])];
    expect(conversationMessages(only, mb, 'all_inboxes')).toHaveLength(1);
  });
});
