import { describe, expect, it } from 'vitest';
import type { ThreadSummary } from '../proto/ThreadSummary';
import { savedViewOf, searchOf, sortThreads } from './search.svelte';

const t = (id: string, last_date: number, unread: boolean) =>
  ({ id, last_date, unread }) as unknown as ThreadSummary;

describe('search views', () => {
  it('reads search text and view ids from the route', () => {
    expect(searchOf('search:from:ann is:unread')).toBe('from:ann is:unread');
    expect(searchOf('search:')).toBe('');
    expect(searchOf('pinned')).toBeNull();
    expect(savedViewOf('view:abc')).toBe('abc');
    expect(savedViewOf('search:abc')).toBeNull();
  });

  it('sorts as a view asks', () => {
    const l = [t('a', 3, false), t('b', 1, true), t('c', 2, true)];
    expect(sortThreads(l, 'date_desc').map((x) => x.id)).toEqual(['a', 'b', 'c']);
    expect(sortThreads(l, 'date_asc').map((x) => x.id)).toEqual(['b', 'c', 'a']);
    expect(sortThreads(l, 'unread_first').map((x) => x.id)).toEqual(['c', 'b', 'a']);
  });
});
