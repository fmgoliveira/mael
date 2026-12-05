import type { Address } from '../proto/Address';
import type { ThreadSummary } from '../proto/ThreadSummary';

export interface Contact extends Address {
  /** How many threads mention the address. */
  count: number;
  /** Newest thread date (seconds). */
  last: number;
}

/** Builds an address book from the participants of the synced threads (no extra network call). */
export function buildContacts(
  threads: readonly ThreadSummary[],
  own: ReadonlySet<string>,
): Contact[] {
  const map = new Map<string, Contact>();
  for (const t of threads) {
    for (const p of t.participants) {
      const k = p.email.toLowerCase();
      if (!k || own.has(k)) continue;
      const c = map.get(k);
      if (c) {
        c.count++;
        c.last = Math.max(c.last, t.last_date);
        if (!c.name && p.name) c.name = p.name;
      } else map.set(k, { name: p.name, email: p.email, count: 1, last: t.last_date });
    }
  }
  return [...map.values()];
}

/** Top matches for `query` (name or address), recent and frequent first. */
export function suggest(
  contacts: readonly Contact[],
  query: string,
  exclude: ReadonlySet<string>,
  limit = 6,
): Contact[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const scored: [number, Contact][] = [];
  for (const c of contacts) {
    if (exclude.has(c.email.toLowerCase())) continue;
    const name = (c.name ?? '').toLowerCase();
    const email = c.email.toLowerCase();
    let s: number;
    if (name.startsWith(q) || email.startsWith(q)) s = 100;
    else if (name.split(/\s+/).some((w) => w.startsWith(q))) s = 80;
    else if (email.includes(q) || name.includes(q)) s = 40;
    else continue;
    scored.push([s + Math.min(c.count, 20) + c.last / 1e10, c]);
  }
  return scored
    .sort((a, b) => b[0] - a[0])
    .slice(0, limit)
    .map((x) => x[1]);
}

/** Parses "Ada <ada@x.com>", "ada@x.com" or a list separated by commas/semicolons. */
export function parseAddresses(input: string): Address[] {
  const out: Address[] = [];
  for (const part of input.split(/[,;\n]+/)) {
    const s = part.trim();
    if (!s) continue;
    const m =
      /^(?:"?([^"<]*?)"?\s*)?<([^<>\s]+@[^<>\s]+)>$/.exec(s) ?? /^()([^<>\s]+@[^<>\s]+)$/.exec(s);
    if (m) out.push({ name: m[1]?.trim() || null, email: m[2]! });
  }
  return out;
}
