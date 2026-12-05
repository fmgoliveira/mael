import { describe, expect, it } from 'vitest';
import {
  buildEntries,
  indexAt,
  layout,
  navigableIds,
  stackSummary,
  type SmartOptions,
} from './smart';
import { thread } from '../testing/fixtures';

const opts = (over: Partial<SmartOptions> = {}): SmartOptions => ({
  mode: 'groups',
  collapsed: [],
  hidden: [],
  tab: 'people',
  ...over,
});

const sample = () => [
  thread('a', { category: 'people', last_date: 9 }),
  thread('b', {
    category: 'notifications',
    last_date: 8,
    participants: [{ name: 'GitHub', email: 'n@github.com' }],
  }),
  thread('c', {
    category: 'newsletters',
    last_date: 7,
    participants: [{ name: 'Pragmatic', email: 'n@p.com' }],
  }),
  thread('d', { category: 'people', pinned: true, last_date: 6 }),
  thread('e', { category: 'invitations', last_date: 5, unread: true }),
  thread('f', {
    category: 'notifications',
    last_date: 4,
    participants: [{ name: 'Revolut', email: 'r@r.com' }],
  }),
];

describe('buildEntries', () => {
  it('puts Pinned first, then the categories in order, each with a header', () => {
    const kinds = buildEntries(sample(), opts()).map((e) =>
      e.kind === 'header' ? `H:${e.group}` : e.kind === 'thread' ? e.thread.id : 'stack',
    );
    expect(kinds).toEqual([
      'H:pinned',
      'd',
      'H:people',
      'a',
      'H:invitations',
      'e',
      'H:notifications',
      'b',
      'f',
      'H:newsletters',
      'c',
    ]);
  });

  it('collapses notifications and newsletters into one stacked row each', () => {
    const entries = buildEntries(sample(), opts({ collapsed: ['notifications', 'newsletters'] }));
    const stacks = entries.filter((e) => e.kind === 'stack');
    expect(stacks).toHaveLength(2);
    expect(stacks[0]).toMatchObject({
      group: 'notifications',
      count: 2,
      summary: 'GitHub and Revolut',
    });
    expect(navigableIds(entries)).toEqual(['d', 'a', 'e']);
  });

  it('does not collapse People even if listed', () => {
    const entries = buildEntries(sample(), opts({ collapsed: ['people'] }));
    expect(entries.some((e) => e.kind === 'stack')).toBe(false);
  });

  it('hides hidden groups', () => {
    const entries = buildEntries(sample(), opts({ hidden: ['newsletters'] }));
    expect(navigableIds(entries)).not.toContain('c');
  });

  it('plain mode is chronological with no headers', () => {
    const entries = buildEntries(sample(), opts({ mode: 'off' }));
    expect(entries.every((e) => e.kind === 'thread')).toBe(true);
    expect(navigableIds(entries)).toEqual(['a', 'b', 'c', 'd', 'e', 'f']);
  });

  it('tabs mode shows pinned plus the active category only', () => {
    const entries = buildEntries(sample(), opts({ mode: 'tabs', tab: 'notifications' }));
    expect(navigableIds(entries)).toEqual(['d', 'b', 'f']);
  });

  it('counts unread per group', () => {
    const h = buildEntries(sample(), opts()).find(
      (e) => e.kind === 'header' && e.group === 'invitations',
    );
    expect(h).toMatchObject({ count: 1, unread: 1 });
  });
});

describe('stackSummary', () => {
  it('names two senders and counts the rest', () => {
    const ts = ['A', 'B', 'C', 'D', 'E'].map((n) =>
      thread(n, { participants: [{ name: n, email: `${n}@x` }] }),
    );
    expect(stackSummary(ts)).toBe('A, B and 3 more');
  });
});

describe('layout', () => {
  it('places headers at 32 px and rows at the density height', () => {
    const entries = buildEntries(sample(), opts());
    const { tops, total } = layout(entries, 'compact');
    expect(tops[1]! - tops[0]!).toBe(32);
    expect(tops[2]! - tops[1]!).toBe(32);
    expect(total).toBe(entries.length * 32);
    const cozy = layout(entries, 'cozy');
    expect(cozy.tops[2]! - cozy.tops[1]!).toBe(52);
  });

  it('finds the entry at a scroll offset', () => {
    const { tops } = layout(buildEntries(sample(), opts({ mode: 'off' })), 'cozy');
    expect(indexAt(tops, 0)).toBe(0);
    expect(indexAt(tops, 51)).toBe(0);
    expect(indexAt(tops, 52)).toBe(1);
    expect(indexAt(tops, 10_000)).toBe(5);
  });
});
