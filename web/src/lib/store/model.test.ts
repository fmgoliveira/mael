import type { Op } from '../proto/Op';
import { describe, expect, it } from 'vitest';
import { MailboxIndex, applyOp, applyPending, compareThreads, inView, touchedIds } from './model';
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
    expect(applyOp(base, { op: 'snooze', thread_ids: ['1'], until: 1 }, mb)).toBe(base);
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
