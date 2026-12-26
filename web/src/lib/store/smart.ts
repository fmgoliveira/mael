import type { Bundle } from '../proto/Bundle';
import type { Category } from '../proto/Category';
import type { ThreadSummary } from '../proto/ThreadSummary';
import type { Density, SmartInboxMode } from '../settings.svelte';

/** Everything the list renders, flattened so a virtualizer can place it by index. */
export type Entry =
  | {
      kind: 'header';
      key: string;
      group: Group;
      title: string;
      count: number;
      unread: number;
      /** Notifications and Newsletters can be stacked into one row. */
      collapsible: boolean;
      collapsed: boolean;
      /** Show "Mark all done". */
      bulk: boolean;
    }
  | {
      kind: 'stack';
      key: string;
      group: Group;
      summary: string;
      count: number;
      unread: number;
      ids: string[];
    }
  | {
      /** Two or more automated conversations of one bundle (Receipts, Deliveries, Code & dev). */
      kind: 'bundle';
      /** `b:<bundle>`: also the cursor id, so keyboard navigation treats the row as one item. */
      key: string;
      bundle: Bundle;
      title: string;
      summary: string;
      count: number;
      unread: number;
      /** Epoch ms of its newest conversation. */
      date: number;
      expanded: boolean;
      ids: string[];
    }
  | { kind: 'thread'; key: string; thread: ThreadSummary }
  /** Separates the bundled categories from the people mail below them. */
  | { kind: 'section'; key: string; title: string }
  /** A small date label ("Today", "Yesterday", "Monday", "Before") above the mail it covers. */
  | { kind: 'day'; key: string; title: string };

export type Group = 'pinned' | Category;

export const GROUP_ORDER: Group[] = [
  'pinned',
  'people',
  'invitations',
  'notifications',
  'newsletters',
];
export const GROUP_TITLES: Record<Group, string> = {
  pinned: 'Pinned',
  people: 'People',
  invitations: 'Invitations',
  notifications: 'Notifications',
  newsletters: 'Newsletters',
};
const COLLAPSIBLE: Group[] = ['pinned', 'invitations', 'notifications', 'newsletters'];

/** Bundles in the order they are offered in Settings. */
export const BUNDLES: readonly Bundle[] = ['receipts', 'deliveries', 'dev'];
export const BUNDLE_TITLES: Record<Bundle, string> = {
  receipts: 'Receipts',
  deliveries: 'Deliveries',
  dev: 'Code & dev',
};
/** A bundle needs at least this many conversations to become a row; fewer stay normal rows. */
export const BUNDLE_MIN = 2;
export const bundleKey = (b: Bundle): string => `b:${b}`;
export const isBundleKey = (id: string | null | undefined): boolean => !!id && id.startsWith('b:');

/** Row heights in px for each density (tokens `size-row-compact`, `size-row-cozy`, `size-row`). */
export const ROW_HEIGHT: Record<Density, number> = { compact: 36, cozy: 52, comfortable: 68 };
export const HEADER_HEIGHT = 44;
/** Bundle rows are a little taller than mail rows so they read as their own kind of row. */
export const STACK_HEIGHT = 44;
/** The "Inbox" label under the bundles, including the gap above it. */
export const SECTION_HEIGHT = 44;
/** The small date label above a run of mail from one day. */
export const DAY_HEIGHT = 32;

/** Height of an entry of the given kind. */
export function entryHeight(kind: string, density: Density): number {
  if (kind === 'header') return HEADER_HEIGHT;
  if (kind === 'section') return SECTION_HEIGHT;
  if (kind === 'day') return DAY_HEIGHT;
  // At least 44 px, but never as tall as a three-line comfortable row: a bundle is one line.
  if (kind === 'stack' || kind === 'bundle')
    return Math.max(STACK_HEIGHT, Math.min(ROW_HEIGHT[density], 56));
  return ROW_HEIGHT[density];
}

export interface SmartOptions {
  mode: SmartInboxMode;
  collapsed: readonly string[];
  hidden: readonly string[];
  /** Tab shown in tabs mode. */
  tab: Category;
  /** Put "Today / Yesterday / weekday / Before" labels between the dated threads. */
  dates?: boolean;
  /** Bundles the user switched off are shown as normal rows (default: all on). */
  bundlesOff?: readonly Bundle[];
  /** Bundle keys (`b:receipts`) currently opened to show their conversations. */
  expanded?: readonly string[];
  /** Epoch ms treated as now (tests). */
  now?: number;
}

/** First day of the week for the user's locale (0 = Sunday); Monday when the runtime cannot say. */
export function localeWeekStart(): number {
  try {
    const l = new Intl.Locale(navigator.language) as Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    const first = (l.getWeekInfo?.() ?? l.weekInfo)?.firstDay;
    if (first) return first % 7; // Intl: 1 = Monday ... 7 = Sunday
  } catch {
    /* fall through */
  }
  return 1;
}

/**
 * Which date section a time belongs to, in the user's local time zone: Today, Yesterday, the weekday name for
 * earlier days of this week (the week starts on `weekStart`, 0 = Sunday), and "Before" for everything older.
 */
export function dayLabel(epochMs: number, now: number, weekStart = 1): string {
  const d = new Date(epochMs);
  const n = new Date(now);
  const midnight = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate());
  const today = midnight(n);
  // Calendar-day difference (DST safe: both are local midnights).
  const diff = Math.round((today.getTime() - midnight(d).getTime()) / 86_400_000);
  if (diff <= 0) return 'Today';
  if (diff === 1) return 'Yesterday';
  const sinceWeekStart = (today.getDay() - weekStart + 7) % 7;
  if (diff <= sinceWeekStart) return d.toLocaleDateString(undefined, { weekday: 'long' });
  return 'Before';
}

/** Appends `list` (newest first) as thread entries, with a date label wherever the section changes. */
function pushThreads(
  out: Entry[],
  list: readonly ThreadSummary[],
  o: SmartOptions,
  bundled = false,
): void {
  const now = o.now ?? Date.now();
  const weekStart = localeWeekStart();
  const groups = bundled ? bundleGroups(list, o) : new Map<Bundle, ThreadSummary[]>();
  const placed = new Set<Bundle>();
  let last = '';
  for (const t of list) {
    const b = t.bundle && groups.has(t.bundle) ? t.bundle : null;
    if (b && placed.has(b)) continue;
    if (o.dates) {
      const label = dayLabel(t.last_date, now, weekStart);
      if (label !== last) out.push({ kind: 'day', key: `d:${label}`, title: label });
      last = label;
    }
    if (!b) {
      out.push({ kind: 'thread', key: t.id, thread: t });
      continue;
    }
    // The bundle sits where its newest conversation would; opened, its conversations follow.
    placed.add(b);
    const members = groups.get(b)!;
    const expanded = (o.expanded ?? []).includes(bundleKey(b));
    out.push({
      kind: 'bundle',
      key: bundleKey(b),
      bundle: b,
      title: BUNDLE_TITLES[b],
      summary: stackSummary(members),
      count: members.length,
      unread: members.reduce((n, m) => n + (m.unread ? 1 : 0), 0),
      date: members[0]!.last_date,
      expanded,
      ids: members.map((m) => m.id),
    });
    if (expanded) for (const m of members) out.push({ kind: 'thread', key: m.id, thread: m });
  }
}

/** The conversations of each bundle that has enough of them (and is switched on), newest first. */
function bundleGroups(
  list: readonly ThreadSummary[],
  o: SmartOptions,
): Map<Bundle, ThreadSummary[]> {
  const all = new Map<Bundle, ThreadSummary[]>();
  for (const t of list) {
    if (!t.bundle || o.bundlesOff?.includes(t.bundle)) continue;
    const l = all.get(t.bundle);
    if (l) l.push(t);
    else all.set(t.bundle, [t]);
  }
  for (const [b, l] of all) if (l.length < BUNDLE_MIN) all.delete(b);
  return all;
}

/** "GitHub, Revolut and 11 more" from the first participants of the newest threads. */
export function stackSummary(threads: readonly ThreadSummary[]): string {
  const names: string[] = [];
  for (const t of threads) {
    const p = t.participants[0];
    const name = (p?.name || p?.email || 'Unknown').trim();
    if (!names.includes(name)) names.push(name);
    if (names.length === 3) break;
  }
  const rest = threads.length - Math.min(threads.length, names.length);
  const total = new Set(threads.map((t) => t.participants[0]?.email ?? t.id)).size;
  if (total <= names.length)
    return names.length > 1
      ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`
      : (names[0] ?? '');
  void rest;
  const shown = names.slice(0, 2);
  return `${shown.join(', ')} and ${total - shown.length} more`;
}

/** The flat list for a Smart Inbox view. `threads` must already be sorted newest first. */
export function buildEntries(threads: readonly ThreadSummary[], o: SmartOptions): Entry[] {
  if (o.mode === 'off') {
    const flat: Entry[] = [];
    pushThreads(flat, threads, o);
    return flat;
  }
  const pinned: ThreadSummary[] = [];
  const byCat = new Map<Category, ThreadSummary[]>();
  for (const t of threads) {
    if (t.pinned) {
      pinned.push(t);
      continue;
    }
    let l = byCat.get(t.category);
    if (!l) byCat.set(t.category, (l = []));
    l.push(t);
  }
  const out: Entry[] = [];
  if (o.mode === 'tabs') {
    pushGroup(out, 'pinned', pinned, o, false);
    pushThreads(out, byCat.get(o.tab) ?? [], o, o.tab === 'notifications');
    return out;
  }
  // Rows (Spark style): Pinned, then one row per bundled category, then the people mail underneath.
  pushGroup(out, 'pinned', pinned, o, false);
  for (const g of ['invitations', 'notifications', 'newsletters'] as Category[]) {
    if (o.hidden.includes(g)) continue;
    pushGroup(out, g, byCat.get(g) ?? [], o, true);
  }
  if (!o.hidden.includes('people')) {
    const people = byCat.get('people') ?? [];
    // The date labels double as the divider under the bundles.
    if (people.length && out.length && !o.dates)
      out.push({ kind: 'section', key: 'sec:people', title: 'Inbox' });
    pushThreads(out, people, o);
  }
  return out;
}

function pushGroup(
  out: Entry[],
  group: Group,
  list: ThreadSummary[],
  o: SmartOptions,
  header: boolean,
): void {
  if (!list.length) return;
  const unread = list.reduce((n, t) => n + (t.unread ? 1 : 0), 0);
  const collapsible = COLLAPSIBLE.includes(group);
  const collapsed = collapsible && o.collapsed.includes(group);
  // A collapsed bundle is just its summary row; an open one gets a header to fold it again.
  if ((header || group === 'pinned') && !collapsed) {
    out.push({
      kind: 'header',
      key: `h:${group}`,
      group,
      title: GROUP_TITLES[group],
      count: list.length,
      unread,
      collapsible,
      collapsed,
      bulk: collapsible && group !== 'pinned',
    });
  }
  if (collapsed) {
    out.push({
      kind: 'stack',
      key: `s:${group}`,
      group,
      summary: stackSummary(list),
      count: list.length,
      unread,
      ids: list.map((t) => t.id),
    });
    return;
  }
  pushThreads(out, list, { ...o, dates: false }, group === 'notifications');
}

/** Vertical offsets of each entry plus the total height. */
export function layout(
  entries: readonly Entry[],
  density: Density,
): { tops: Float64Array; total: number } {
  const tops = new Float64Array(entries.length);
  let y = 0;
  for (let i = 0; i < entries.length; i++) {
    tops[i] = y;
    y += entryHeight(entries[i]!.kind, density);
  }
  return { tops, total: y };
}

/** Index of the entry covering vertical position `y` (binary search over `tops`). */
export function indexAt(tops: Float64Array, y: number): number {
  let lo = 0;
  let hi = tops.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (tops[mid]! <= y) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** The thread ids a user can step through with J/K, in display order (stacked rows are skipped). */
export function navigableIds(entries: readonly Entry[]): string[] {
  const ids: string[] = [];
  for (const e of entries) {
    if (e.kind === 'thread') ids.push(e.thread.id);
    else if (e.kind === 'bundle') ids.push(e.key);
  }
  return ids;
}

/** Bundle row key → the conversations it holds, so actions on the row apply to all of them. */
export function bundleMembers(entries: readonly Entry[]): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const e of entries) if (e.kind === 'bundle') out[e.key] = e.ids;
  return out;
}
