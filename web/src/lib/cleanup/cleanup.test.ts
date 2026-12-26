import { describe, expect, it } from 'vitest';
import type { NewsletterSender } from '../proto/NewsletterSender';
import type { CleanupResult } from '../proto/CleanupResult';
import type { MailboxId } from '../proto/MailboxId';
import type { ThreadId } from '../proto/ThreadId';
import { confirmText, newsletterPath, senderStats, summarize, toggled, undoOps } from './cleanup';

const sender = (over: Partial<NewsletterSender> = {}): NewsletterSender => ({
  email: 'daily@a.example',
  domain: 'a.example',
  received: 12,
  conversations: 10,
  read: 1,
  unread: 11,
  open_rate: 1 / 12,
  per_month: 4,
  last_received: 0,
  ...over,
});
const mb = (s: string) => s as MailboxId;
const th = (s: string) => s as ThreadId;

describe('newsletterPath', () => {
  it('sends only what is set', () => {
    expect(
      newsletterPath({ window: '90', sort: 'volume', account: '', includePeople: false }),
    ).toBe('/senders/newsletters?window=90&sort=volume');
    expect(
      newsletterPath({
        window: 'all',
        sort: 'open_rate',
        account: 'a1',
        includePeople: true,
        cursor: '50',
      }),
    ).toBe(
      '/senders/newsletters?window=all&sort=open_rate&account=a1&include_people=true&cursor=50',
    );
  });
});

describe('confirmText', () => {
  const five = Array.from({ length: 5 }, (_, i) =>
    sender({ email: `s${i}@x.example`, conversations: i === 0 ? 102 : 10 }),
  );
  it('gives exact counts for a move to Trash', () => {
    expect(confirmText(five, { unsubscribe: false, trash: true, trashFuture: false })).toBe(
      'Move 142 conversations from 5 senders to Trash?',
    );
  });
  it('says what else happens', () => {
    expect(
      confirmText(five.slice(0, 1), { unsubscribe: true, trash: true, trashFuture: false }),
    ).toBe('Unsubscribe from 1 sender and move 102 conversations to Trash?');
    expect(
      confirmText(five.slice(0, 2), { unsubscribe: true, trash: false, trashFuture: false }),
    ).toBe('Unsubscribe from 2 senders?');
    expect(
      confirmText(five.slice(0, 2), { unsubscribe: false, trash: true, trashFuture: true }),
    ).toBe(
      'Move 112 conversations from 2 senders to Trash and send their future mail to Trash too?',
    );
  });
});

describe('senderStats', () => {
  it('reads like a sentence', () => {
    expect(senderStats(sender())).toBe('12 messages · 8% opened · 4 a month');
    expect(senderStats(sender({ received: 1, open_rate: 1, per_month: 0.33 }))).toBe(
      '1 message · 100% opened · 0.3 a month',
    );
  });
});

describe('summarize', () => {
  const r = (over: Partial<CleanupResult>): CleanupResult => ({
    email: 'a@x.example',
    unsubscribe: 'skipped',
    trashed: [],
    rule: false,
    ...over,
  });
  it('counts what was done and keeps the problems apart', () => {
    const s = summarize([
      r({ unsubscribe: 'done', trashed: [{ id: th('t1'), labels: [] }] }),
      r({ email: 'b@x.example', unsubscribe: 'page', page_url: 'https://x.example/leave' }),
      r({ email: 'c@x.example', unsubscribe: 'failed', reason: 'no unsubscribe option' }),
    ]);
    expect(s.text).toBe(
      'Unsubscribed from 1 sender · 1 conversation moved to Trash · 1 list needs a web page · 1 could not be finished',
    );
    expect(s.pages).toEqual([{ email: 'b@x.example', url: 'https://x.example/leave' }]);
    expect(s.failed).toEqual([{ email: 'c@x.example', reason: 'no unsubscribe option' }]);
    expect(s.trashed).toBe(1);
  });
});

describe('undoOps', () => {
  const roles = new Map([
    ['inbox', 'inbox'],
    ['archive', 'archive'],
    ['trash', 'trash'],
    ['news', 'custom'],
  ]);
  it('moves each conversation back to its folder and re-adds its own labels', () => {
    const ops = undoOps(
      [
        { id: th('t1'), labels: [mb('inbox')] },
        { id: th('t2'), labels: [mb('inbox')] },
        { id: th('t3'), labels: [mb('archive'), mb('news')] },
      ],
      roles,
    );
    expect(ops).toEqual([
      { op: 'move', thread_ids: ['t1', 't2'], mailbox_id: 'inbox' },
      { op: 'move', thread_ids: ['t3'], mailbox_id: 'archive' },
      { op: 'label', thread_ids: ['t3'], add: ['news'], remove: [] },
    ]);
  });
  it('splits big groups', () => {
    const many = Array.from({ length: 250 }, (_, i) => ({
      id: th(`t${i}`),
      labels: [mb('inbox')],
    }));
    expect(undoOps(many, roles)).toHaveLength(3);
  });
});

describe('toggled', () => {
  it('adds and removes without touching the original', () => {
    const a = new Set(['x']);
    expect([...toggled(a, 'y')]).toEqual(['x', 'y']);
    expect([...toggled(a, 'x')]).toEqual([]);
    expect([...a]).toEqual(['x']);
  });
});
