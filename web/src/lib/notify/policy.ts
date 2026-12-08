/**
 * Which new mail may notify. The same rules as the server's `mael-push` policy (which decides for
 * Android pushes); the desktop app applies them to its toasts, because those are raised by the app
 * itself. Keep the two in step: VIP senders always notify, otherwise the account must be on, the
 * category must be on and it must not be quiet time.
 */

export const NOTIFY_CATEGORIES = 'notify.categories';
export const NOTIFY_MUTED_ACCOUNTS = 'notify.muted_accounts';
export const NOTIFY_VIPS = 'notify.vips';
export const NOTIFY_QUIET = 'notify.quiet';

export const DEFAULT_CATEGORIES = ['people', 'invitations'] as const;
/** Categories in the order the settings page lists them. */
export const ALL_CATEGORIES = ['people', 'invitations', 'notifications', 'newsletters'] as const;

/** A weekly do-not-disturb window in the person's local time. */
export interface QuietHours {
  enabled: boolean;
  /** Minutes after local midnight. */
  start_min: number;
  end_min: number;
  /** Days the window starts on, 0 = Monday … 6 = Sunday. Empty means every day. */
  days: number[];
  /** Local time minus UTC, in minutes. The server has no time zone database, so clients keep this current. */
  utc_offset_min: number;
}

export interface NotifyPolicy {
  categories: string[];
  mutedAccounts: string[];
  vips: string[];
  quiet: QuietHours | null;
}

export const DEFAULT_QUIET: QuietHours = {
  enabled: false,
  start_min: 22 * 60,
  end_min: 7 * 60,
  days: [],
  utc_offset_min: 0,
};

/** Whether `nowMs` falls inside the quiet window. */
export function isQuiet(q: QuietHours | null, nowMs: number): boolean {
  if (!q || !q.enabled || q.start_min === q.end_min) return false;
  const local = Math.floor(nowMs / 1000) + q.utc_offset_min * 60;
  const day = Math.floor(local / 86_400);
  const minute = Math.floor((((local % 86_400) + 86_400) % 86_400) / 60);
  const on = (d: number) => {
    const weekday = (((d + 3) % 7) + 7) % 7; // 1970-01-01 was a Thursday
    return q.days.length === 0 || q.days.includes(weekday);
  };
  if (q.start_min < q.end_min) return on(day) && minute >= q.start_min && minute < q.end_min;
  if (minute >= q.start_min) return on(day);
  if (minute < q.end_min) return on(day - 1);
  return false;
}

export type Verdict = { notify: true } | { notify: false; reason: string };

/** Decides for one conversation. `senders` are the addresses of its latest message's senders. */
export function decide(
  p: NotifyPolicy,
  accountId: string,
  category: string,
  senders: readonly string[],
  nowMs: number,
): Verdict {
  const vip = senders.some((s) => p.vips.includes(s.trim().toLowerCase()));
  if (vip) return { notify: true };
  if (p.mutedAccounts.includes(accountId))
    return { notify: false, reason: 'notifications off for this account' };
  if (!p.categories.includes(category)) return { notify: false, reason: 'category turned off' };
  if (isQuiet(p.quiet, nowMs)) return { notify: false, reason: 'quiet hours' };
  return { notify: true };
}

const strings = (v: unknown): string[] | null =>
  Array.isArray(v) && v.every((x) => typeof x === 'string') ? (v as string[]) : null;

/** Reads the policy from the synced preferences; malformed values fall back to the defaults. */
export function policyFrom(prefs: Readonly<Record<string, unknown>>): NotifyPolicy {
  const q = prefs[NOTIFY_QUIET] as Partial<QuietHours> | undefined;
  const quiet =
    q && typeof q === 'object'
      ? {
          ...DEFAULT_QUIET,
          enabled: q.enabled === true,
          start_min: typeof q.start_min === 'number' ? q.start_min : DEFAULT_QUIET.start_min,
          end_min: typeof q.end_min === 'number' ? q.end_min : DEFAULT_QUIET.end_min,
          days: Array.isArray(q.days)
            ? q.days.filter((d): d is number => typeof d === 'number')
            : [],
          utc_offset_min: typeof q.utc_offset_min === 'number' ? q.utc_offset_min : 0,
        }
      : null;
  return {
    categories: strings(prefs[NOTIFY_CATEGORIES]) ?? [...DEFAULT_CATEGORIES],
    mutedAccounts: strings(prefs[NOTIFY_MUTED_ACCOUNTS]) ?? [],
    vips: (strings(prefs[NOTIFY_VIPS]) ?? []).map((e) => e.trim().toLowerCase()),
    quiet,
  };
}

/** This device's offset from UTC in minutes (positive east of Greenwich). */
export function localOffsetMin(d = new Date()): number {
  return -d.getTimezoneOffset();
}
