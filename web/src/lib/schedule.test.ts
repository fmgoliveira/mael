import { describe, expect, it } from 'vitest';
import { fromLocalInput, presets, toLocalInput, whenText } from './schedule';

// Wednesday 4 December 2024, 10:30 local time.
const wed = new Date(2024, 11, 4, 10, 30);

describe('presets', () => {
  it('offers later today only when it is over an hour away', () => {
    expect(presets(wed, 'snooze')[0]).toMatchObject({ id: 'later' });
    expect(new Date(presets(wed, 'snooze')[0]!.at).getHours()).toBe(18);
    expect(presets(new Date(2024, 11, 4, 17, 15), 'snooze').some((p) => p.id === 'later')).toBe(
      false,
    );
  });

  it('puts tomorrow at 08:00 and next week on Monday', () => {
    const p = presets(wed, 'snooze');
    const tomorrow = new Date(p.find((x) => x.id === 'tomorrow')!.at);
    expect([tomorrow.getDate(), tomorrow.getHours()]).toEqual([5, 8]);
    const monday = new Date(p.find((x) => x.id === 'monday')!.at);
    expect([monday.getDay(), monday.getDate(), monday.getHours()]).toEqual([1, 9, 8]);
  });

  it('adds the weekend on weekdays only, and the month for snoozes only', () => {
    const p = presets(wed, 'snooze');
    expect(new Date(p.find((x) => x.id === 'weekend')!.at).getDay()).toBe(6);
    expect(p.some((x) => x.id === 'month')).toBe(true);
    expect(presets(wed, 'send').map((x) => x.id)).toEqual(['later', 'tomorrow', 'monday']);
    const sat = new Date(2024, 11, 7, 10, 0);
    expect(presets(sat, 'snooze').some((x) => x.id === 'weekend')).toBe(false);
  });

  it('is sorted, in the future and free of repeats', () => {
    for (const day of [0, 1, 2, 3, 4, 5, 6]) {
      const now = new Date(2024, 11, 1 + day, 21, 0);
      const p = presets(now, 'snooze');
      expect(p.every((x) => x.at > now.getTime())).toBe(true);
      expect(p.map((x) => x.at)).toEqual([...p.map((x) => x.at)].sort((a, b) => a - b));
      expect(new Set(p.map((x) => x.at)).size).toBe(p.length);
    }
  });

  it('on Sunday the next week is tomorrow', () => {
    const sun = new Date(2024, 11, 1, 9, 0);
    const p = presets(sun, 'send');
    expect(p.filter((x) => x.id === 'tomorrow' || x.id === 'monday')).toHaveLength(1);
  });
});

describe('local input values', () => {
  it('round-trips at minute precision', () => {
    const ms = new Date(2024, 11, 4, 9, 5).getTime();
    expect(toLocalInput(ms)).toBe('2024-12-04T09:05');
    expect(fromLocalInput('2024-12-04T09:05')).toBe(ms);
  });
  it('rejects empty and invalid values', () => {
    expect(fromLocalInput('')).toBeNull();
    expect(fromLocalInput('nope')).toBeNull();
  });
});

describe('whenText', () => {
  it('names today and tomorrow', () => {
    expect(whenText(new Date(2024, 11, 4, 18, 0).getTime(), wed)).toMatch(/^Today, /);
    expect(whenText(new Date(2024, 11, 5, 8, 0).getTime(), wed)).toMatch(/^Tomorrow, /);
  });
  it('gives a date further out', () => {
    expect(whenText(new Date(2024, 11, 20, 8, 0).getTime(), wed)).toMatch(/20/);
  });
});

describe('monthGrid', () => {
  it('starts on the Monday on or before the 1st and covers six weeks', async () => {
    const { monthGrid } = await import('./schedule');
    const g = monthGrid(2026, 11); // December 2026 starts on a Tuesday
    expect(g).toHaveLength(42);
    expect(g[0]!.getDay()).toBe(1);
    expect([g[0]!.getMonth(), g[0]!.getDate()]).toEqual([10, 30]);
    expect(g.filter((d) => d.getMonth() === 11)).toHaveLength(31);
  });
});

describe('date helpers', () => {
  it('moves the day, the time and whole days', async () => {
    const { withDay, withTime, addDays, defaultCustomTime } = await import('./schedule');
    const t = new Date(2024, 11, 4, 10, 30).getTime();
    expect(new Date(withDay(t, new Date(2025, 0, 2))).toISOString()).toBe(
      new Date(2025, 0, 2, 10, 30).toISOString(),
    );
    expect(new Date(withTime(t, 9, null)).getMinutes()).toBe(30);
    expect(new Date(withTime(t, null, 5)).getHours()).toBe(10);
    expect(new Date(addDays(t, 30)).getDate()).toBe(3);
    // 10:30 + 90 min = 12:00 exactly; 10:45 + 90 = 12:15 -> 12:00.
    expect(new Date(defaultCustomTime(t)).getHours()).toBe(12);
    expect(new Date(defaultCustomTime(t)).getMinutes()).toBe(0);
  });
});
