import type { TrackerHit } from '../proto/TrackerHit';
import type { TrackerKind } from '../proto/TrackerKind';

/** One-line explanation of how a tracker was found. */
export const trackerKindText: Record<TrackerKind, string> = {
  pixel: 'Tracking image: tells the sender you opened this message.',
  beacon: 'Hidden image: loads from the sender’s server when the message is opened.',
  link: 'Tracked link: the sender learns when you click it.',
};

/** Short name of a tracker kind. */
export const trackerKindName: Record<TrackerKind, string> = {
  pixel: 'Pixel',
  beacon: 'Beacon',
  link: 'Link',
};

/**
 * Text of the chip, or `null` when there is nothing to show. Images are blocked by Mael until
 * allowed, so pixels and beacons count as blocked; tracked links are only reported. The list is a
 * heuristic, so the wording says "known trackers".
 */
export function trackerChipText(hits: TrackerHit[] | null | undefined): string | null {
  if (!hits || hits.length === 0) return null;
  const blocked = hits.filter((h) => h.kind !== 'link').length;
  const links = hits.length - blocked;
  const part = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  if (blocked && links) return `${part(hits.length, 'known tracker', 'known trackers')}`;
  if (blocked) return `${part(blocked, 'tracker', 'trackers')} blocked`;
  return `${part(links, 'tracked link', 'tracked links')}`;
}
