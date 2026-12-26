import type { ConflictRef } from '../proto/ConflictRef';

const MAX_NAMED = 2;

/** "Conflicts with: Planning, 10:00 – 11:00 and Lunch, 12:00 – 13:00" (all-day events say "all day"). */
export function conflictLine(list: readonly ConflictRef[], locale?: string): string {
  const f = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' });
  const one = (c: ConflictRef) => {
    const title = c.title.trim() || 'Busy';
    return c.all_day
      ? `${title}, all day`
      : `${title}, ${f.format(c.start_ms)} – ${f.format(c.end_ms)}`;
  };
  const shown = list.slice(0, MAX_NAMED).map(one);
  const more = list.length - shown.length;
  return `Conflicts with: ${shown.join(' and ')}${more > 0 ? ` and ${more} more` : ''}`;
}
