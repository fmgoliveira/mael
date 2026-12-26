/** Working hours used for "Insert availability" (server settings `calendar.*`, shared by every device). */
import { settings } from '../settings.svelte';
import { deviceZone } from './time';

export const WORK_DAYS = 'calendar.work_days';
export const WORK_START = 'calendar.work_start';
export const WORK_END = 'calendar.work_end';
export const BUFFER = 'calendar.buffer_min';
export const ZONE = 'calendar.time_zone';

/** Days of the week as ISO numbers (Monday = 1), as the server stores them. */
export const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const;

export interface Hours {
  days: number[];
  start: string;
  end: string;
  buffer: number;
  zone: string;
}

const isHm = (v: unknown): v is string => typeof v === 'string' && /^\d{2}:\d{2}$/.test(v);

/** The saved working hours, with the server's defaults where nothing is saved. */
export function hours(prefs: Record<string, unknown> = settings.prefs): Hours {
  const d = prefs[WORK_DAYS];
  const b = prefs[BUFFER];
  const z = prefs[ZONE];
  return {
    days: Array.isArray(d) ? d.filter((x): x is number => typeof x === 'number') : [1, 2, 3, 4, 5],
    start: isHm(prefs[WORK_START]) ? prefs[WORK_START] : '09:00',
    end: isHm(prefs[WORK_END]) ? prefs[WORK_END] : '18:00',
    buffer: typeof b === 'number' ? b : 0,
    zone: typeof z === 'string' && z ? z : deviceZone(),
  };
}

/** Half-hour choices `00:00` … `23:30` for the start and end of the day. */
export const HALF_HOURS: { value: string; label: string }[] = Array.from({ length: 48 }, (_, i) => {
  const v = `${String(Math.floor(i / 2)).padStart(2, '0')}:${i % 2 ? '30' : '00'}`;
  return { value: v, label: v };
});

/** Every zone this browser knows, with the device's zone first. */
export function zoneOptions(current: string): { value: string; label: string }[] {
  let all: string[] = [];
  try {
    all = (Intl as unknown as { supportedValuesOf(k: string): string[] }).supportedValuesOf(
      'timeZone',
    );
  } catch {
    /* older engines: only the device zone */
  }
  const set = new Set([current, deviceZone(), ...all]);
  return [...set].map((z) => ({ value: z, label: z.replaceAll('_', ' ') }));
}
