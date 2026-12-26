import { describe, expect, it } from 'vitest';
import { conflictLine } from './conflicts';

const c = (title: string, h: number, all_day = false) => ({
  title,
  start_ms: new Date(2027, 0, 12, h).getTime(),
  end_ms: new Date(2027, 0, 12, h + 1).getTime(),
  all_day,
});

describe('conflictLine', () => {
  it('names one or two events and counts the rest', () => {
    expect(conflictLine([c('Planning', 10)], 'en-GB')).toBe(
      'Conflicts with: Planning, 10:00 – 11:00',
    );
    expect(conflictLine([c('A', 9), c('B', 10), c('C', 11), c('D', 12)], 'en-GB')).toBe(
      'Conflicts with: A, 09:00 – 10:00 and B, 10:00 – 11:00 and 2 more',
    );
  });
  it('handles all-day and untitled events', () => {
    expect(conflictLine([c('', 0, true)], 'en-GB')).toBe('Conflicts with: Busy, all day');
  });
});
