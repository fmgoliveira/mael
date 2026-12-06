/** Time presets for snoozing and scheduled sending. Pure: `now` is passed in so tests are exact. */

export interface Preset {
  id: string;
  label: string;
  /** Epoch ms. */
  at: number;
}

const HOUR = 3_600_000;

function at(base: Date, days: number, hour: number): Date {
  const d = new Date(base);
  d.setDate(d.getDate() + days);
  d.setHours(hour, 0, 0, 0);
  return d;
}

/** Days from `now` until the next `weekday` (0 = Sunday); never today. */
function until(now: Date, weekday: number): number {
  return ((weekday - now.getDay() + 6) % 7) + 1;
}

/**
 * The quick choices, soonest first. "Later today" only shows when it is more than an hour away,
 * and "This weekend" is left out on Saturday and Sunday.
 */
export function presets(now: Date, kind: 'snooze' | 'send'): Preset[] {
  const out: Preset[] = [];
  const evening = at(now, 0, 18);
  if (evening.getTime() - now.getTime() > HOUR) {
    out.push({
      id: 'later',
      label: kind === 'snooze' ? 'Later today' : 'This evening',
      at: evening.getTime(),
    });
  }
  out.push({ id: 'tomorrow', label: 'Tomorrow morning', at: at(now, 1, 8).getTime() });
  const day = now.getDay();
  if (day >= 1 && day <= 5 && kind === 'snooze') {
    out.push({ id: 'weekend', label: 'This weekend', at: at(now, 6 - day, 9).getTime() });
  }
  out.push({ id: 'monday', label: 'Next week', at: at(now, until(now, 1), 8).getTime() });
  if (kind === 'snooze') {
    const m = new Date(now);
    m.setMonth(m.getMonth() + 1, 1);
    out.push({ id: 'month', label: 'In a month', at: at(m, 0, 8).getTime() });
  }
  // Presets never repeat a moment (e.g. Sunday's "tomorrow" is Monday's "next week").
  return out
    .filter((p, i) => out.findIndex((q) => q.at === p.at) === i)
    .sort((a, b) => a.at - b.at);
}

/** `datetime-local` input value for an epoch (local time, minute precision). */
export function toLocalInput(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** Epoch for a `datetime-local` value, or null when it is empty or not a date. */
export function fromLocalInput(v: string): number | null {
  if (!v) return null;
  const t = new Date(v).getTime();
  return Number.isNaN(t) ? null : t;
}

/** "Tomorrow, 08:00", "Mon 9 Dec, 08:00": how a snooze or send time is shown. */
export function whenText(ms: number, now = new Date()): string {
  const d = new Date(ms);
  const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  const dayStart = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((dayStart(d) - dayStart(now)) / 86_400_000);
  if (diff === 0) return `Today, ${time}`;
  if (diff === 1) return `Tomorrow, ${time}`;
  const date = d.toLocaleDateString([], {
    weekday: diff < 7 && diff > 0 ? 'short' : undefined,
    day: 'numeric',
    month: 'short',
    year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric',
  });
  return `${date}, ${time}`;
}

/** The 42 days (six weeks, Monday first) shown for a month. */
export function monthGrid(year: number, month: number): Date[] {
  const first = new Date(year, month, 1);
  const lead = (first.getDay() + 6) % 7;
  return Array.from({ length: 42 }, (_, i) => new Date(year, month, 1 - lead + i));
}

/** Same calendar day? */
export function sameDay(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

/** `ms` moved to the calendar day of `day`, keeping the time. */
export function withDay(ms: number, day: Date): number {
  const n = new Date(ms);
  n.setFullYear(day.getFullYear(), day.getMonth(), day.getDate());
  return n.getTime();
}

/** `ms` with its hour and/or minute replaced. */
export function withTime(ms: number, hour: number | null, minute: number | null): number {
  const n = new Date(ms);
  n.setHours(hour ?? n.getHours(), minute ?? n.getMinutes(), 0, 0);
  return n.getTime();
}

/** `ms` shifted by whole calendar days. */
export function addDays(ms: number, days: number): number {
  const n = new Date(ms);
  n.setDate(n.getDate() + days);
  return n.getTime();
}

/** The starting point of the custom picker: the next full hour that is at least 30 minutes away. */
export function defaultCustomTime(now: number): number {
  return withTime(now + 90 * 60_000, null, 0);
}
