import { describe, expect, it } from 'vitest';
import type { Account } from '../proto/Account';
import type { Mailbox } from '../proto/Mailbox';
import { operatorAt, operatorNameAt, operatorNames, valueSuggestions } from './suggest';

const box = (name: string, role: Mailbox['role'] = 'custom') =>
  ({
    id: name,
    account_id: 'a1',
    name,
    role,
    parent_id: null,
    unread_count: 0,
    total_count: 0,
  }) as Mailbox;
const ctx = {
  mailboxes: [box('INBOX', 'inbox'), box('Clients'), box('Q1 plans'), box('clients')],
  accounts: [{ id: 'a1', name: 'Work', email: 'me@work.test' }] as Account[],
  now: new Date(2026, 11, 7, 12).getTime(),
};
const tokens = (op: Parameters<typeof valueSuggestions>[0], q: string, neg = '') =>
  valueSuggestions(op, q, ctx, neg).map((s) => s.token);

describe('search suggestions', () => {
  it('finds the operator being typed, with its negation', () => {
    expect(operatorAt('budget -is:un')).toEqual({ neg: '-', op: 'is', q: 'un', start: 7 });
    expect(operatorAt('label:')).toEqual({ neg: '', op: 'label', q: '', start: 0 });
    expect(operatorAt('colour:red')).toBeNull();
    expect(operatorAt('is:unread ')).toBeNull();
  });

  it('completes operator names from two letters', () => {
    expect(operatorNameAt('budget ha')).toEqual({ word: 'ha', start: 7 });
    expect(operatorNameAt('f')).toBeNull();
    expect(operatorNameAt('budget')).toBeNull();
    expect(operatorNames('-ca').map((o) => o.token)).toEqual(['-category:']);
    expect(operatorNames('a').map((o) => o.token)).toEqual(['account:', 'after:']);
  });

  it('offers values for every operator, filtered by what was typed', () => {
    expect(tokens('is', 'un')).toEqual(['is:unread']);
    expect(tokens('is', '', '-')).toContain('-is:read');
    expect(tokens('has', '')).toEqual(['has:attachment']);
    expect(tokens('category', 'news')).toEqual(['category:newsletters']);
    expect(tokens('in', 'done')).toEqual(['in:archive']);
    expect(tokens('in', '')).toEqual(
      expect.arrayContaining(['in:inbox', 'in:spam', 'in:trash', 'in:clients']),
    );
    expect(tokens('in', 'cli')).toEqual(['in:clients']);
    expect(tokens('label', '')).toEqual(['label:clients', 'label:"q1 plans"']);
    expect(tokens('account', 'work')).toEqual(['account:me@work.test']);
    expect(tokens('after', '')[0]).toBe('after:2026-12-07');
    expect(tokens('before', 'yester')).toEqual(['before:2026-12-06']);
    expect(tokens('subject', 'x')).toEqual([]);
  });
});
