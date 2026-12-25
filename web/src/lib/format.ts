import type { Address } from './proto/Address';
import type { ThreadSummary } from './proto/ThreadSummary';

/** Times from the server are Unix milliseconds. Time shown in the list: clock today, weekday this week, "12 Mar" this year, else with the year. */
export function listTime(epochMs: number, now = new Date()): string {
  const d = new Date(epochMs);
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const day = 86_400_000;
  if (d.getTime() >= startOfToday)
    return d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  if (d.getTime() >= startOfToday - 6 * day)
    return d.toLocaleDateString(undefined, { weekday: 'short' });
  if (d.getFullYear() === now.getFullYear())
    return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
  return d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
}

/** Full date for tooltips and message headers. */
export function fullTime(epochMs: number): string {
  return new Date(epochMs).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
}

export function displayName(a: Address | undefined): string {
  if (!a) return 'Unknown';
  return (a.name?.trim() || a.email.split('@')[0] || a.email).trim();
}

/** "Ada, Grace" style sender text for a thread row, without the user's own addresses where possible. */
export function senderText(t: ThreadSummary, own: ReadonlySet<string>): string {
  const others = t.participants.filter((p) => !own.has(p.email.toLowerCase()));
  const list = others.length ? others : t.participants;
  const names = list.slice(0, 2).map((p) => displayName(p).split(' ')[0]!);
  if (list.length === 1) return displayName(list[0]);
  return names.join(', ') + (list.length > 2 ? ` +${list.length - 2}` : '');
}

export function initials(a: Address | undefined): string {
  const name = displayName(a);
  const parts = name.split(/[\s._-]+/).filter(Boolean);
  const letters = parts.length > 1 ? parts[0]![0]! + parts[1]![0]! : name.slice(0, 2);
  return letters.toUpperCase();
}

const HUES = [
  'gray',
  'brown',
  'orange',
  'yellow',
  'green',
  'blue',
  'purple',
  'pink',
  'red',
] as const;
export type Hue = (typeof HUES)[number];

/** A stable label colour for an address (hash of the email). */
export function hueFor(email: string): Hue {
  let h = 0;
  for (let i = 0; i < email.length; i++) h = (h * 31 + email.charCodeAt(i)) >>> 0;
  // Skip gray so avatars are never dull.
  return HUES[1 + (h % (HUES.length - 1))]!;
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`;
}

/** Lower-cased set of the user's own addresses (accounts and send-as identities). */
export function ownAddresses(
  accounts: readonly { email: string }[],
  identities: readonly { email: string }[],
): Set<string> {
  const s = new Set<string>();
  for (const a of accounts) s.add(a.email.toLowerCase());
  for (const i of identities) s.add(i.email.toLowerCase());
  return s;
}
