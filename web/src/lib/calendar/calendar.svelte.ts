/**
 * The agenda (read-only): today's events and what the agenda settings say. The server holds the
 * events and refreshes them from Google and Microsoft; this keeps the last answer on the device so
 * the panel still shows something offline.
 */
import { api } from '../api';
import { settings } from '../settings.svelte';
import type { Agenda } from '../proto/Agenda';
import type { AgendaStatus } from '../proto/AgendaStatus';
import type { CalendarEvent } from '../proto/CalendarEvent';
import { startOfDay } from './time';

const KEY = 'mael.agenda';
/** Setting (synced) that shows the Today panel. */
export const PANEL_PREF = 'calendar.agenda_panel';
export const ZONE_PREF = 'calendar.time_zone';

interface Cache {
  at: number;
  status: AgendaStatus;
  events: CalendarEvent[];
}

function load(): Cache | null {
  try {
    const raw = localStorage.getItem(KEY);
    return raw ? (JSON.parse(raw) as Cache) : null;
  } catch {
    return null;
  }
}

class CalendarStore {
  private cached = load();
  status = $state<AgendaStatus | null>(this.cached?.status ?? null);
  events = $state<CalendarEvent[]>(this.cached?.events ?? []);
  /** When the answer on screen was fetched (ms), 0 before any. */
  fetchedAt = $state(this.cached?.at ?? 0);
  loading = $state(false);
  error = $state('');
  /** Ticks every minute so the running event and "tomorrow" follow the clock. */
  now = $state(Date.now());

  /** At least one account can be read: the panel and "Insert availability" make sense. */
  enabled = $derived(this.status?.any_enabled ?? false);
  /** Some Google or Microsoft account has to be reconnected to share its calendar. */
  needsReconnect = $derived(
    (this.status?.accounts ?? []).some((a) => a.state === 'needs_reconnect'),
  );
  /** The person wants the panel (default: on, once there is a calendar). */
  panelOn = $derived(settings.prefs[PANEL_PREF] !== false && this.enabled);

  stateOf(accountId: string): 'enabled' | 'needs_reconnect' | 'unsupported' | null {
    return this.status?.accounts.find((a) => a.account_id === accountId)?.state ?? null;
  }

  togglePanel(): void {
    settings.setPref(PANEL_PREF, settings.prefs[PANEL_PREF] === false);
  }

  /** Today and tomorrow, fetched from the server. Keeps the old answer when it fails. */
  async refresh(): Promise<void> {
    this.loading = true;
    try {
      const day = startOfDay(new Date());
      const from = day.getTime();
      const to = startOfDay(day, 2).getTime();
      const a = await api.get<Agenda>(`/agenda?from=${from}&to=${to}`);
      this.status = a.status;
      this.events = a.events;
      this.fetchedAt = Date.now();
      this.error = '';
      this.save();
    } catch {
      this.error = 'Could not load the agenda.';
    } finally {
      this.loading = false;
    }
  }

  private save(): void {
    try {
      const c: Cache = { at: this.fetchedAt, status: this.status!, events: this.events };
      localStorage.setItem(KEY, JSON.stringify(c));
    } catch {
      /* it lasts for this tab */
    }
  }

  /** Forgets everything on this device (signing out). */
  clear(): void {
    this.status = null;
    this.events = [];
    this.fetchedAt = 0;
    try {
      localStorage.removeItem(KEY);
    } catch {
      /* nothing to remove */
    }
  }

  /** Refreshes now and every few minutes, and ticks the clock each minute. Returns the stop function. */
  watch(refreshMs = 5 * 60_000): () => void {
    void this.refresh();
    const r = setInterval(() => void this.refresh(), refreshMs);
    const t = setInterval(() => (this.now = Date.now()), 60_000);
    return () => {
      clearInterval(r);
      clearInterval(t);
    };
  }
}

export const calendar = new CalendarStore();
