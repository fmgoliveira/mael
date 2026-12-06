import { describe, expect, it } from 'vitest';
import { fullTime, listTime } from './format';

// The server sends Unix milliseconds.
describe('times from the server', () => {
  const ms = Date.UTC(2024, 11, 3, 10, 0, 0);
  it('are read as milliseconds', () => {
    expect(fullTime(ms)).toContain('2024');
  });
  it('show the clock for today and the year for old mail', () => {
    const now = new Date(ms + 3_600_000);
    expect(listTime(ms + 1000, now)).toMatch(/\d{1,2}:\d{2}/);
    expect(listTime(ms, new Date(Date.UTC(2026, 5, 1)))).toContain('2024');
  });
});
