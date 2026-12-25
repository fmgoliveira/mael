import { describe, expect, it } from 'vitest';
import { ago, duration } from './health';

describe('health formatters', () => {
  const now = 1_000_000_000_000;
  it('says how long ago something happened', () => {
    expect(ago(null, now)).toBe('never');
    expect(ago(now - 10_000, now)).toBe('just now');
    expect(ago(now - 5 * 60_000, now)).toBe('5 min ago');
    expect(ago(now - 3 * 3_600_000, now)).toBe('3 h ago');
    expect(ago(now - 3 * 86_400_000, now)).toBe('3 d ago');
  });
  it('formats durations', () => {
    expect(duration(45)).toBe('45 s');
    expect(duration(720)).toBe('12 min');
    expect(duration(3 * 3600 + 5 * 60)).toBe('3 h 5 min');
    expect(duration(2 * 86400 + 4 * 3600)).toBe('2 d 4 h');
  });
});
