/**
 * Subsequence fuzzy matching for pickers and the command palette.
 * Returns a score (higher is better) or null when `query` does not match `text`.
 * Rewards matches at word starts, consecutive runs and early positions; case-insensitive.
 */
export function fuzzyScore(query: string, text: string): number | null {
  const q = query.trim().toLowerCase();
  if (!q) return 0;
  const t = text.toLowerCase();
  let score = 0;
  let ti = 0;
  let run = 0;
  for (let qi = 0; qi < q.length; qi++) {
    const c = q[qi]!;
    const found = t.indexOf(c, ti);
    if (found < 0) return null;
    const atStart = found === 0 || /[\s\-_/.:]/.test(t[found - 1]!);
    run = found === ti && qi > 0 ? run + 1 : 0;
    score += 1 + (atStart ? 6 : 0) + run * 3 - Math.min(found - ti, 8) * 0.3;
    ti = found + 1;
  }
  // Prefer shorter texts and exact prefixes.
  if (t.startsWith(q)) score += 10;
  return score - t.length * 0.05;
}

/** Filters and ranks `items` by `query`; keeps the original order for an empty query. */
export function fuzzyFilter<T>(query: string, items: readonly T[], text: (item: T) => string): T[] {
  if (!query.trim()) return [...items];
  const scored: [number, number, T][] = [];
  items.forEach((item, i) => {
    const s = fuzzyScore(query, text(item));
    if (s !== null) scored.push([s, i, item]);
  });
  return scored.sort((a, b) => b[0] - a[0] || a[1] - b[1]).map((x) => x[2]);
}
