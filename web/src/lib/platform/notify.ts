import type { Address } from '../proto/Address';
import type { ThreadSummary } from '../proto/ThreadSummary';

/** What a toast shows; `thread_id` comes back with the button the person pressed. */
export interface ToastRequest {
  thread_id: string;
  title: string;
  body: string;
  detail: string;
}

/** Categories that interrupt: People and Invitations. Newsletters and notifications stay quiet. */
const LOUD = new Set(['people', 'invitations']);

/**
 * True when `next` is a thread that just got a new unread message worth a toast: not the first
 * sight of old mail (callers skip the initial sync), not muted, held by the Gatekeeper or snoozed,
 * and not a snooze or reminder waking up.
 */
export function isNewMail(prev: ThreadSummary | undefined, next: ThreadSummary): boolean {
  if (!next.unread || next.muted || next.screened) return false;
  if (!LOUD.has(next.category)) return false;
  if (next.snoozed_until || next.wake_reason) return false;
  return prev ? next.last_date > prev.last_date : true;
}

function who(t: ThreadSummary, own: (email: string) => boolean): string {
  const a: Address | undefined = [...t.participants].reverse().find((p) => !own(p.email));
  return a?.name?.trim() || a?.email || 'New message';
}

/** Toast contents for the threads that got new mail. At most `max`; the rest are summarised. */
export function toastsFor(
  threads: ThreadSummary[],
  own: (email: string) => boolean,
  max = 3,
): ToastRequest[] {
  const shown = threads.slice(0, max).map((t) => ({
    thread_id: t.id,
    title: who(t, own),
    body: t.subject || '(no subject)',
    detail: t.snippet,
  }));
  const more = threads.length - shown.length;
  if (more > 0 && shown.length) {
    const last = shown[shown.length - 1]!;
    shown[shown.length - 1] = { ...last, detail: `and ${more} more new conversations` };
  }
  return shown;
}
