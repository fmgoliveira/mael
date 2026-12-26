import { describe, expect, it } from 'vitest';
import {
  buildEntries,
  bundleMembers,
  buildGroupedEntries,
  dayLabel,
  indexAt,
  layout,
  navigableIds,
  stackSummary,
  type SmartOptions,
} from './smart';
import { thread } from '../testing/fixtures';

const opts = (over: Partial<SmartOptions> = {}): SmartOptions => ({
  mode: 'rows',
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
  it('puts Pinned first, then the bundled categories with a header each, then the people mail', () => {
    const kinds = buildEntries(sample(), opts()).map((e) =>
      e.kind === 'header'
        ? `H:${e.group}`
        : e.kind === 'thread'
          ? e.thread.id
          : e.kind === 'section'
            ? `S:${e.title}`
            : 'stack',
    );
    expect(kinds).toEqual([
      'H:pinned',
      'd',
      'H:invitations',
      'e',
      'H:notifications',
      'b',
      'f',
      'H:newsletters',
      'c',
      'S:Inbox',
      'a',
    ]);
  });

  it('collapses each bundled category into one summary row, with no header', () => {
    const entries = buildEntries(
      sample(),
      opts({ collapsed: ['invitations', 'notifications', 'newsletters'] }),
    );
    const stacks = entries.filter((e) => e.kind === 'stack');
    expect(stacks).toHaveLength(3);
    expect(entries.filter((e) => e.kind === 'header')).toHaveLength(1); // Pinned only
    expect(stacks[1]).toMatchObject({
      group: 'notifications',
      count: 2,
      summary: 'GitHub and Revolut',
    });
    expect(navigableIds(entries)).toEqual(['d', 'a']);
    // Bundle rows are taller than compact mail rows.
    const { tops } = layout(entries, 'compact');
    const i = entries.findIndex((e) => e.kind === 'stack');
    expect(tops[i + 1]! - tops[i]!).toBe(44);
  });

  it('folds Pinned into one summary row too', () => {
    const entries = buildEntries(sample(), opts({ collapsed: ['pinned'] }));
    expect(entries[0]).toMatchObject({ kind: 'stack', group: 'pinned', count: 1 });
    expect(entries.some((e) => e.kind === 'header' && e.group === 'pinned')).toBe(false);
    const open = buildEntries(sample(), opts());
    expect(open[0]).toMatchObject({
      kind: 'header',
      group: 'pinned',
      collapsible: true,
      bulk: false,
    });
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
  it('places group headers and the Inbox label at 44 px and rows at the density height', () => {
    const entries = buildEntries(sample(), opts());
    const { tops, total } = layout(entries, 'compact');
    expect(tops[1]! - tops[0]!).toBe(44);
    expect(tops[2]! - tops[1]!).toBe(36);
    // Four group headers and the "Inbox" label (it carries the gap above it) are 44 px.
    expect(total).toBe((entries.length - 5) * 36 + 5 * 44);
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

describe('date sections', () => {
  // Wednesday 2026-12-09 15:00 local.
  const now = new Date(2026, 11, 9, 15).getTime();
  const at = (d: number, h = 10) => new Date(2026, 11, d, h).getTime();

  it('labels today, yesterday, weekdays of this week and Before', () => {
    expect(dayLabel(at(9, 1), now, 1)).toBe('Today');
    expect(dayLabel(at(8), now, 1)).toBe('Yesterday');
    expect(dayLabel(at(7), now, 1)).toBe(
      new Date(at(7)).toLocaleDateString(undefined, { weekday: 'long' }),
    );
    expect(dayLabel(at(6), now, 1)).toBe('Before'); // Sunday: previous week when weeks start Monday
    expect(dayLabel(at(6), now, 0)).toBe(
      new Date(at(6)).toLocaleDateString(undefined, { weekday: 'long' }),
    );
    expect(dayLabel(at(1), now, 1)).toBe('Before');
  });

  it('inserts one label per run and keeps threads navigable', () => {
    const ts = [
      thread('a', { last_date: at(9) }),
      thread('b', { last_date: at(9, 8) }),
      thread('c', { last_date: at(8) }),
      thread('d', { last_date: at(2) }),
    ];
    const e = buildEntries(ts, opts({ mode: 'off', dates: true, now }));
    expect(e.map((x) => (x.kind === 'day' ? x.title : x.key))).toEqual([
      'Today',
      'a',
      'b',
      'Yesterday',
      'c',
      'Before',
      'd',
    ]);
    expect(navigableIds(e)).toEqual(['a', 'b', 'c', 'd']);
  });

  it('labels only the people mail in rows mode, not pinned', () => {
    const ts = [
      thread('p', { pinned: true, last_date: at(9) }),
      thread('a', { category: 'people', last_date: at(9) }),
    ];
    const e = buildEntries(ts, opts({ dates: true, now }));
    expect(e.map((x) => x.kind)).toEqual(['header', 'thread', 'day', 'thread']);
  });

  it('adds nothing when dates are off', () => {
    const e = buildEntries([thread('a', { last_date: at(9) })], opts({ mode: 'off', now }));
    expect(e.some((x) => x.kind === 'day')).toBe(false);
  });
});

describe('bundles', () => {
  const mails = () => [
    thread('r1', { category: 'notifications', bundle: 'receipts', last_date: 9, unread: true }),
    thread('d1', { category: 'notifications', bundle: 'deliveries', last_date: 8 }),
    thread('r2', { category: 'notifications', bundle: 'receipts', last_date: 7 }),
    thread('x', { category: 'notifications', last_date: 6 }),
    thread('p', { category: 'people', bundle: 'receipts', last_date: 5 }),
  ];
  const shape = (o: Partial<SmartOptions> = {}) =>
    buildEntries(mails(), opts(o)).map((e) =>
      e.kind === 'bundle'
        ? `B:${e.bundle}:${e.count}:${e.unread}`
        : e.kind === 'thread'
          ? e.thread.id
          : e.kind,
    );

  it('collapses two or more of a bundle into one row where its newest conversation was', () => {
    expect(shape()).toEqual(['header', 'B:receipts:2:1', 'd1', 'x', 'section', 'p']);
  });

  it('leaves a single conversation of a bundle as a normal row', () => {
    const e = buildEntries(mails().slice(0, 2), opts());
    expect(e.some((x) => x.kind === 'bundle')).toBe(false);
  });

  it('never bundles people mail, even with a stale bundle value', () => {
    const kinds = buildEntries([mails()[4]!, mails()[4]!], opts()).map((e) => e.kind);
    expect(kinds).not.toContain('bundle');
  });

  it('shows the conversations right after an opened bundle', () => {
    expect(shape({ expanded: ['b:receipts'] })).toEqual([
      'header',
      'B:receipts:2:1',
      'r1',
      'r2',
      'd1',
      'x',
      'section',
      'p',
    ]);
  });

  it('shows switched-off bundles as normal rows', () => {
    expect(shape({ bundlesOff: ['receipts'] })).toEqual([
      'header',
      'r1',
      'd1',
      'r2',
      'x',
      'section',
      'p',
    ]);
  });

  it('works in tabs mode on the Notifications tab only', () => {
    expect(shape({ mode: 'tabs', tab: 'notifications' })).toContain('B:receipts:2:1');
    expect(shape({ mode: 'tabs', tab: 'people' })).not.toContain('B:receipts:2:1');
  });

  it('is one item for keyboard navigation and carries its conversations for actions', () => {
    const entries = buildEntries(mails(), opts());
    expect(navigableIds(entries)).toEqual(['b:receipts', 'd1', 'x', 'p']);
    expect(bundleMembers(entries)).toEqual({ 'b:receipts': ['r1', 'r2'] });
  });

  it('stays flat when grouping is off (search, saved views)', () => {
    expect(shape({ mode: 'off' })).toEqual(['r1', 'd1', 'r2', 'x', 'p']);
  });
});

describe('buildGroupedEntries', () => {
  const titles = (e: ReturnType<typeof buildGroupedEntries>) =>
    e.map((x) => (x.kind === 'day' ? `# ${x.title}` : x.kind === 'thread' ? x.thread.id : x.kind));

  it('groups by sender in order of the newest thread', () => {
    const t = [
      thread('1', { last_date: 9, participants: [{ name: 'Ann', email: 'a@x.com' }] }),
      thread('2', { last_date: 8, participants: [{ name: 'Bob', email: 'b@x.com' }] }),
      thread('3', { last_date: 7, participants: [{ name: 'Ann', email: 'A@x.com' }] }),
    ];
    expect(titles(buildGroupedEntries(t, 'sender'))).toEqual(['# Ann', '1', '3', '# Bob', '2']);
  });

  it('groups by category in inbox order', () => {
    const t = [
      thread('1', { category: 'newsletters' }),
      thread('2', { category: 'people' }),
      thread('3', { category: 'newsletters' }),
    ];
    expect(titles(buildGroupedEntries(t, 'category'))).toEqual([
      '# People',
      '2',
      '# Newsletters',
      '1',
      '3',
    ]);
  });

  it('groups by label, preferring the ones the person made', () => {
    const boxes: Record<string, { name: string; role: 'inbox' | 'custom' }> = {
      i: { name: 'Inbox', role: 'inbox' },
      w: { name: 'Work', role: 'custom' },
    };
    const t = [
      thread('1', { labels: ['i', 'w'] }),
      thread('2', { labels: ['i'] }),
      thread('3', { labels: [] }),
    ];
    expect(titles(buildGroupedEntries(t, 'label', { mailbox: (id) => boxes[id] }))).toEqual([
      '# Work',
      '1',
      '# Inbox',
      '2',
      '# No label',
      '3',
    ]);
  });

  it('groups by date and names older months', () => {
    const now = new Date(2026, 11, 25, 12).getTime();
    const t = [
      thread('1', { last_date: now - 1000 }),
      thread('2', { last_date: new Date(2026, 9, 3).getTime() }),
      thread('3', { last_date: new Date(2025, 2, 3).getTime() }),
    ];
    const e = buildGroupedEntries(t, 'date', { now });
    expect(e.filter((x) => x.kind === 'day').map((x) => (x as { title: string }).title)).toEqual([
      'Today',
      expect.stringMatching(/Oct/),
      expect.stringMatching(/2025/),
    ]);
  });

  it('keeps a flat list for none', () => {
    expect(titles(buildGroupedEntries([thread('1'), thread('2')], 'none'))).toEqual(['1', '2']);
  });
});
