import { describe, expect, it } from 'vitest';
import { availabilityHtml, preselect } from './availability';

const slot = (iso: string, mins = 30) => {
  const s = Date.parse(iso);
  return { start_ms: s, end_ms: s + mins * 60_000 };
};

describe('availability', () => {
  const slots = [
    slot('2027-01-12T09:00:00Z'),
    slot('2027-01-12T10:00:00Z'),
    slot('2027-01-12T11:00:00Z'),
    slot('2027-01-13T09:00:00Z'),
    slot('2027-01-13T10:00:00Z'),
    slot('2027-01-14T09:00:00Z'),
    slot('2027-01-14T10:00:00Z'),
    slot('2027-01-14T11:00:00Z'),
  ];

  it('ticks at most five, one per day first', () => {
    const picked = [...preselect(slots, 'UTC')].sort((a, b) => a - b);
    expect(picked).toEqual([0, 1, 3, 4, 5]);
    expect(preselect(slots.slice(0, 2), 'UTC').size).toBe(2);
    expect(preselect([], 'UTC').size).toBe(0);
  });

  it('writes the zone and one bullet per slot, escaping text', () => {
    const html = availabilityHtml(slots.slice(0, 2), 'Europe/Lisbon', 'en-GB');
    expect(html).toBe(
      "<p>I'm free at these times (Europe/Lisbon):</p><ul>" +
        '<li><p>Tue 12 Jan, 09:00–09:30</p></li><li><p>Tue 12 Jan, 10:00–10:30</p></li></ul><p></p>',
    );
    expect(availabilityHtml([], 'A<b>', 'en-GB')).toContain('A&lt;b&gt;');
  });
});
