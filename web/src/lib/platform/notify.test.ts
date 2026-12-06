import { describe, expect, it } from 'vitest';
import type { ThreadSummary } from '../proto/ThreadSummary';
import { isNewMail, toastsFor } from './notify';

const t = (over: Partial<ThreadSummary> = {}): ThreadSummary =>
  ({
    id: 't1',
    account_id: 'a',
    subject: 'Lunch?',
    participants: [
      { name: 'Me', email: 'me@x.io' },
      { name: 'Ana', email: 'ana@x.io' },
    ],
    snippet: 'Are you free',
    last_date: 200,
    unread: true,
    pinned: false,
    category: 'people',
    labels: [],
    has_attachments: false,
    message_count: 1,
    sort_date: 200,
    snoozed_until: null,
    reminder_at: null,
    wake_reason: null,
    screened: false,
    muted: false,
    ...over,
  }) as ThreadSummary;

describe('isNewMail', () => {
  it('notifies for unread people mail never seen before', () => {
    expect(isNewMail(undefined, t())).toBe(true);
  });
  it('notifies when a known thread got a newer message', () => {
    expect(isNewMail(t({ last_date: 100 }), t())).toBe(true);
  });
  it('stays quiet when nothing newer arrived (a flag change)', () => {
    expect(isNewMail(t(), t())).toBe(false);
  });
  it('stays quiet for read, muted, held, snoozed or woken threads', () => {
    expect(isNewMail(undefined, t({ unread: false }))).toBe(false);
    expect(isNewMail(undefined, t({ muted: true }))).toBe(false);
    expect(isNewMail(undefined, t({ screened: true }))).toBe(false);
    expect(isNewMail(undefined, t({ snoozed_until: 999 }))).toBe(false);
    expect(isNewMail(undefined, t({ wake_reason: 'snooze' as never }))).toBe(false);
  });
  it('lets invitations through but not newsletters or notifications', () => {
    expect(isNewMail(undefined, t({ category: 'invitations' }))).toBe(true);
    expect(isNewMail(undefined, t({ category: 'newsletters' }))).toBe(false);
    expect(isNewMail(undefined, t({ category: 'notifications' }))).toBe(false);
  });
});

describe('toastsFor', () => {
  const own = (e: string) => e === 'me@x.io';
  it('names the other person, not you', () => {
    const [x] = toastsFor([t()], own);
    expect(x).toEqual({ thread_id: 't1', title: 'Ana', body: 'Lunch?', detail: 'Are you free' });
  });
  it('falls back to the address, then a generic title', () => {
    expect(toastsFor([t({ participants: [{ name: null, email: 'z@x.io' }] })], own)[0]!.title).toBe(
      'z@x.io',
    );
    expect(
      toastsFor([t({ participants: [{ name: 'Me', email: 'me@x.io' }] })], own)[0]!.title,
    ).toBe('New message');
  });
  it('caps the list and mentions the rest', () => {
    const many = [1, 2, 3, 4, 5].map((n) => t({ id: `t${n}` }));
    const out = toastsFor(many, own, 3);
    expect(out).toHaveLength(3);
    expect(out[2]!.detail).toBe('and 2 more new conversations');
  });
});
