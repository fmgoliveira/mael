import { settings } from '../settings.svelte';
import { NOTIFY_QUIET, localOffsetMin, policyFrom, type QuietHours } from './policy';

/** Saves quiet hours, stamped with this device's current offset from UTC. */
export function saveQuiet(q: QuietHours): void {
  settings.setPref(NOTIFY_QUIET, { ...q, utc_offset_min: localOffsetMin() });
}

/**
 * The server judges quiet hours in UTC plus a stored offset. When this device's offset has moved
 * (daylight saving, travel) the stored one is refreshed, so the window follows the person.
 */
export function refreshQuietOffset(): void {
  const q = policyFrom(settings.prefs).quiet;
  if (q && q.utc_offset_min !== localOffsetMin()) saveQuiet(q);
}
