const KEY = 'mael.recent-searches';
const MAX = 8;

/** Searches the person ran lately, newest first (kept on this device). */
export function recentSearches(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '[]') as unknown;
    return Array.isArray(v)
      ? v.filter((x): x is string => typeof x === 'string').slice(0, MAX)
      : [];
  } catch {
    return [];
  }
}

/** Remembers a search (moving it to the front). */
export function rememberSearch(q: string): void {
  const t = q.trim();
  if (!t) return;
  const next = [t, ...recentSearches().filter((x) => x !== t)].slice(0, MAX);
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* kept for this tab only */
  }
}
