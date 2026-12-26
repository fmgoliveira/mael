/** Turning free slots into the short list that goes into a message. */
import type { FreeSlot } from '../proto/FreeSlot';
import { slotText } from './time';

const escapeHtml = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Local date key of an instant in `zone`, to tell the days apart. */
function dayIn(ms: number, zone: string): string {
  return new Intl.DateTimeFormat('en-CA', { timeZone: zone }).format(ms);
}

/**
 * Which slots start out ticked: at most `n`, spread over the days (the first slot of every day,
 * then the second of every day, …), returned as indexes into `slots`.
 */
export function preselect(slots: readonly FreeSlot[], zone: string, n = 5): Set<number> {
  const byDay = new Map<string, number[]>();
  slots.forEach((s, i) => {
    const k = dayIn(s.start_ms, zone);
    byDay.set(k, [...(byDay.get(k) ?? []), i]);
  });
  const lists = [...byDay.values()];
  const out = new Set<number>();
  for (let round = 0; out.size < n; round++) {
    let any = false;
    for (const l of lists) {
      const i = l[round];
      if (i !== undefined) {
        any = true;
        if (out.size < n) out.add(i);
      }
    }
    if (!any) break;
  }
  return out;
}

/** "I'm free at these times (Europe/Lisbon):" and a bullet list, as the HTML the editor inserts. */
export function availabilityHtml(
  slots: readonly FreeSlot[],
  zone: string,
  locale?: string,
): string {
  const items = slots
    .map((s) => `<li><p>${escapeHtml(slotText(s.start_ms, s.end_ms, zone, locale))}</p></li>`)
    .join('');
  return `<p>I'm free at these times (${escapeHtml(zone)}):</p><ul>${items}</ul><p></p>`;
}
