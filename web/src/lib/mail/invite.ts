import type { InviteTime } from '../proto/InviteTime';

/** Milliseconds a zone is ahead of UTC at a given instant, via Intl (no zone database is bundled). */
function zoneOffsetMs(utcMs: number, timeZone: string): number {
  const parts = new Intl.DateTimeFormat('en-US', {
    timeZone,
    hourCycle: 'h23',
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  }).formatToParts(new Date(utcMs));
  const n = (t: string) => Number(parts.find((p) => p.type === t)?.value);
  return Date.UTC(n('year'), n('month') - 1, n('day'), n('hour'), n('minute'), n('second')) - utcMs;
}

/**
 * The instant an invitation time refers to, or null when it cannot be known: a zone name this
 * browser does not know (Outlook sends Windows names like "W. Europe Standard Time"). Floating
 * times (no zone) and whole days are read as the viewer's local time.
 */
export function inviteInstant(t: InviteTime): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}):(\d{2})(Z)?)?$/.exec(t.iso);
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]) - 1, Number(m[3])];
  const [h, mi, s] = [Number(m[4] ?? 0), Number(m[5] ?? 0), Number(m[6] ?? 0)];
  if (m[7]) return new Date(Date.UTC(y, mo, d, h, mi, s));
  if (t.all_day || !t.time_zone) return new Date(y, mo, d, h, mi, s);
  const wall = Date.UTC(y, mo, d, h, mi, s);
  try {
    // Two passes settle the offset across a daylight-saving change.
    let guess = wall - zoneOffsetMs(wall, t.time_zone);
    guess = wall - zoneOffsetMs(guess, t.time_zone);
    return new Date(guess);
  } catch {
    return null;
  }
}

/** "Thu, Dec 5, 3:00 – 4:00 PM" in the viewer's zone, or the wall-clock text when the zone is unknown. */
export function formatInviteTime(
  start: InviteTime | null,
  end: InviteTime | null,
  locale?: string,
): string {
  if (!start) return '';
  const a = inviteInstant(start);
  if (!a) return `${start.iso.replace('T', ' ').replace('Z', ' UTC')} (${start.time_zone ?? ''})`;
  const b = end ? inviteInstant(end) : null;
  const day = new Intl.DateTimeFormat(locale, { weekday: 'short', month: 'short', day: 'numeric' });
  if (start.all_day) {
    const last = b && b.getTime() - a.getTime() > 86_400_000 ? new Date(b.getTime() - 1) : null;
    return last ? `${day.format(a)} – ${day.format(last)}` : day.format(a);
  }
  const time = new Intl.DateTimeFormat(locale, { hour: 'numeric', minute: '2-digit' });
  const sameDay = b && a.toDateString() === b.toDateString();
  if (!b) return `${day.format(a)}, ${time.format(a)}`;
  return sameDay
    ? `${day.format(a)}, ${time.format(a)} – ${time.format(b)}`
    : `${day.format(a)}, ${time.format(a)} – ${day.format(b)}, ${time.format(b)}`;
}
