import { describe, expect, it } from 'vitest';
import type { CalendarEvent } from '../proto/CalendarEvent';
import { agendaFor, onDay, slotText, startOfDay } from './time';

function ev(over: Partial<CalendarEvent>): CalendarEvent {
  return {
    id: 'e',
    account_id: 'a',
    calendar_id: 'c',
    calendar_name: 'Cal',
    color: 1,
    title: 'T',
    start_ms: 0,
    end_ms: 0,
    tz: null,
    all_day: false,
    location: null,
    response: 'accepted',
    busy: true,
    web_link: null,
    attendee_count: 0,
    ...over,
  } as CalendarEvent;
}

const at = (h: number, m = 0, dayOffset = 0) =>
  new Date(2027, 0, 12 + dayOffset, h, m).getTime();

describe('agenda', () => {
  it('shows today only while something is still to come', () => {
    const events = [
      ev({ id: 'a', start_ms: at(9), end_ms: at(10) }),
      ev({ id: 'b', start_ms: at(15), end_ms: at(16) }),
      ev({ id: 'c', start_ms: at(10, 0, 1), end_ms: at(11, 0, 1) }),
    ];
    const noon = agendaFor(events, at(12));
    expect(noon.tomorrow).toBeNull();
    expect(noon.today.timed.map((t) => [t.event.id, t.state])).toEqual([
      ['a', 'past'],
      ['b', 'upcoming'],
    ]);
    const evening = agendaFor(events, at(17));
    expect(evening.tomorrow?.timed.map((t) => t.event.id)).toEqual(['c']);
  });

  it('marks the running event and keeps all-day events on top', () => {
    const day = startOfDay(new Date(at(8)));
    const events = [
      ev({ id: 'x', start_ms: at(9), end_ms: at(11) }),
      ev({
        id: 'ad',
        all_day: true,
        tz: 'UTC',
        start_ms: Date.UTC(2027, 0, 12),
        end_ms: Date.UTC(2027, 0, 13),
      }),
    ];
    const a = agendaFor(events, at(10));
    expect(a.today.timed[0]?.state).toBe('current');
    expect(a.today.allDay.map((e) => e.id)).toEqual(['ad']);
    expect(onDay(events[1]!, day)).toBe(true);
  });

  it('puts an all-day event on its own date whatever the viewer zone', () => {
    // 12 Jan in Tokyo is 11 Jan 15:00 UTC: it must still be "12 Jan", not two days.
    const e = ev({
      all_day: true,
      tz: 'Asia/Tokyo',
      start_ms: Date.UTC(2027, 0, 11, 15),
      end_ms: Date.UTC(2027, 0, 12, 15),
    });
    expect(onDay(e, new Date(2027, 0, 12))).toBe(true);
    expect(onDay(e, new Date(2027, 0, 11))).toBe(false);
    expect(onDay(e, new Date(2027, 0, 13))).toBe(false);
  });

  it('keeps an event that crosses midnight on both days', () => {
    const e = ev({ start_ms: at(23), end_ms: at(1, 0, 1) });
    expect(onDay(e, new Date(2027, 0, 12))).toBe(true);
    expect(onDay(e, new Date(2027, 0, 13))).toBe(true);
    expect(onDay(e, new Date(2027, 0, 14))).toBe(false);
  });
});

describe('slotText', () => {
  it('writes the day and the hours in the given zone', () => {
    const start = Date.UTC(2027, 0, 12, 10, 0);
    expect(slotText(start, start + 30 * 60_000, 'Europe/Lisbon', 'en-GB')).toBe(
      'Tue 12 Jan, 10:00–10:30',
    );
    expect(slotText(start, start + 30 * 60_000, 'Asia/Tokyo', 'en-GB')).toBe(
      'Tue 12 Jan, 19:00–19:30',
    );
  });
});
