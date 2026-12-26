/** Time helpers for the agenda and the availability list. Pure functions: no clock, no DOM. */
import type { CalendarEvent } from '../proto/CalendarEvent';

const pad = (n: number) => String(n).padStart(2, '0');

/** `YYYY-MM-DD` of a local calendar day. */
export function dayKey(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Midnight of the local day `offset` days from `now`. DST-safe (builds the date, not 24 h sums). */
export function startOfDay(now: Date, offset = 0): Date {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset);
}

/** The date an instant falls on in `timeZone` (UTC when unknown or invalid). */
function dateIn(ms: number, timeZone: string | null): string {
  try {
    return new Intl.DateTimeFormat('en-CA', {
      timeZone: timeZone ?? 'UTC',
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).format(new Date(ms));
  } catch {
    return new Date(ms).toISOString().slice(0, 10);
  }
}

/** Whether an event is on the local day `day` (all-day events by their date, never shifted by a zone). */
export function onDay(e: CalendarEvent, day: Date): boolean {
  if (e.all_day) {
    const k = dayKey(day);
    // End is exclusive: a one-day event ends at the next midnight.
    return dateIn(e.start_ms, e.tz) <= k && k < dateIn(e.end_ms, e.tz);
  }
  const from = startOfDay(day).getTime();
  const to = startOfDay(day, 1).getTime();
  return e.start_ms < to && e.end_ms > from;
}

export type EventState = 'past' | 'current' | 'upcoming';

export interface AgendaDay {
  /** Local midnight of the day. */
  day: Date;
  allDay: CalendarEvent[];
  timed: { event: CalendarEvent; state: EventState }[];
}

function dayOf(events: CalendarEvent[], day: Date, now: number): AgendaDay {
  const here = events.filter((e) => onDay(e, day));
  return {
    day,
    allDay: here.filter((e) => e.all_day),
    timed: here
      .filter((e) => !e.all_day)
      .sort((a, b) => a.start_ms - b.start_ms || a.end_ms - b.end_ms)
      .map((event) => ({
        event,
        state: event.end_ms <= now ? 'past' : event.start_ms <= now ? 'current' : 'upcoming',
      })),
  };
}

/**
 * Today, and tomorrow once today has nothing left (every timed event is over, or there are none).
 * `tomorrow` is null while today still has something to come.
 */
export function agendaFor(
  events: CalendarEvent[],
  nowMs: number,
): { today: AgendaDay; tomorrow: AgendaDay | null } {
  const now = new Date(nowMs);
  const today = dayOf(events, startOfDay(now), nowMs);
  const over = today.timed.every((t) => t.state === 'past');
  return { today, tomorrow: over ? dayOf(events, startOfDay(now, 1), nowMs) : null };
}

/** "10:00 – 11:00" in the viewer's zone. */
export function timeRange(e: CalendarEvent, locale?: string): string {
  if (e.all_day) return 'All day';
  const f = new Intl.DateTimeFormat(locale, { hour: 'numeric', minute: '2-digit' });
  return `${f.format(e.start_ms)} – ${f.format(e.end_ms)}`;
}

/** "Tue 6 Jan, 10:00–10:30" in `timeZone`. */
export function slotText(
  startMs: number,
  endMs: number,
  timeZone: string,
  locale?: string,
): string {
  const day = new Intl.DateTimeFormat(locale, {
    timeZone,
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  }).format(startMs);
  const t = new Intl.DateTimeFormat(locale, { timeZone, hour: '2-digit', minute: '2-digit' });
  return `${day}, ${t.format(startMs)}–${t.format(endMs)}`;
}

/** The device's IANA zone. */
export function deviceZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
}
