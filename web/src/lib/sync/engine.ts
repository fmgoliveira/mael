import { ApiException } from '../api/client';
import type { AccountId } from '../proto/AccountId';
import type { AccountStatus } from '../proto/AccountStatus';
import type { ChangesResponse } from '../proto/ChangesResponse';
import type { ServerEvent } from '../proto/ServerEvent';
import type { Store } from '../store/types';

/** The slice of `ApiClient` the engine needs. */
export interface SyncApi {
  get<T>(path: string): Promise<T>;
  accessToken(): Promise<string | null>;
  url(path: string): string;
}

/** The slice of `WebSocket` the engine needs. */
export interface Socket {
  send(data: string): void;
  close(): void;
  onopen: (() => void) | null;
  onmessage: ((e: { data: unknown }) => void) | null;
  onclose: ((e: { code: number }) => void) | null;
  onerror: (() => void) | null;
}

export interface EngineOptions {
  api: SyncApi;
  store: Store;
  /** Called with every page after it was persisted. */
  onPage: (page: ChangesResponse, initial: boolean) => void;
  /** The server told us our state is too old: the owner must drop its memory copy. */
  onReset: () => void;
  onAccountStatus?: (id: AccountId, status: AccountStatus) => void;
  /** The socket was closed with 4401: this device was revoked. */
  onRevoked: () => void;
  onSyncing?: (syncing: boolean) => void;
  onOnline?: (online: boolean) => void;
  createSocket?: (url: string) => Socket;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (h: unknown) => void;
  pageSize?: number;
}

/** Close code the server uses for revoked or invalid sessions. */
export const CLOSE_UNAUTHORIZED = 4401;
const BACKOFF = [1000, 2000, 4000, 8000, 15000, 30000];

/**
 * Keeps the local store equal to the server: fetches `/changes` until caught up, reacts to `state`
 * events on the websocket, reconnects with backoff and starts over on `410 resync_required`.
 */
export class SyncEngine {
  state = 0;
  private running = false;
  private inflight: Promise<void> | null = null;
  private again = false;
  private socket: Socket | null = null;
  private retries = 0;
  private reconnectTimer: unknown = null;
  private retryTimer: unknown = null;
  private readonly setTimer: (fn: () => void, ms: number) => unknown;
  private readonly clearTimer: (h: unknown) => void;

  constructor(private readonly o: EngineOptions) {
    this.setTimer = o.setTimer ?? ((fn, ms) => setTimeout(fn, ms));
    this.clearTimer = o.clearTimer ?? ((h) => clearTimeout(h as ReturnType<typeof setTimeout>));
  }

  /** Starts syncing from `state` (the last state held in the store). */
  start(state: number): void {
    this.state = state;
    this.running = true;
    this.connect();
    void this.syncNow();
  }

  stop(): void {
    this.running = false;
    this.clearTimer(this.reconnectTimer);
    this.clearTimer(this.retryTimer);
    const s = this.socket;
    this.socket = null;
    if (s) {
      s.onclose = s.onmessage = s.onopen = s.onerror = null;
      s.close();
    }
  }

  /** Fetches changes until caught up. Calls made meanwhile coalesce into one extra pass. */
  syncNow(): Promise<void> {
    if (this.inflight) {
      this.again = true;
      return this.inflight;
    }
    this.inflight = this.run().finally(() => {
      this.inflight = null;
    });
    return this.inflight;
  }

  private async run(): Promise<void> {
    this.o.onSyncing?.(true);
    try {
      do {
        this.again = false;
        await this.pull();
      } while (this.again && this.running);
      this.o.onOnline?.(true);
      this.retries = 0;
    } catch (e) {
      if (e instanceof ApiException && e.status === 401) return; // the client signs out by itself
      this.o.onOnline?.(false);
      this.scheduleRetry();
    } finally {
      this.o.onSyncing?.(false);
    }
  }

  private async pull(): Promise<void> {
    const limit = this.o.pageSize ?? 500;
    for (;;) {
      const initial = this.state === 0;
      let page: ChangesResponse;
      try {
        page = await this.o.api.get<ChangesResponse>(`/changes?since=${this.state}&limit=${limit}`);
      } catch (e) {
        if (e instanceof ApiException && e.status === 410) {
          await this.o.store.resetSynced();
          this.state = 0;
          this.o.onReset();
          continue;
        }
        throw e;
      }
      await this.o.store.applyChanges(page);
      this.state = page.state;
      this.o.onPage(page, initial);
      if (!page.has_more) return;
    }
  }

  private scheduleRetry(): void {
    if (!this.running) return;
    this.clearTimer(this.retryTimer);
    const ms = BACKOFF[Math.min(this.retries++, BACKOFF.length - 1)]!;
    this.retryTimer = this.setTimer(() => void this.syncNow(), ms);
  }

  private connect(): void {
    if (!this.running) return;
    const make = this.o.createSocket ?? ((u: string) => new WebSocket(u) as unknown as Socket);
    const url = this.o.api.url('/events').replace(/^http/, 'ws');
    const socket = make(
      url.startsWith('ws') ? url : `${location.origin.replace(/^http/, 'ws')}${url}`,
    );
    this.socket = socket;
    socket.onopen = () => {
      void this.o.api.accessToken().then((token) => {
        if (token && this.socket === socket) socket.send(JSON.stringify({ token }));
      });
    };
    socket.onmessage = (e) => {
      let ev: ServerEvent;
      try {
        ev = JSON.parse(String(e.data)) as ServerEvent;
      } catch {
        return;
      }
      this.retries = 0;
      this.revokedStrikes = 0;
      if (ev.t === 'state') {
        if (ev.state !== this.state) void this.syncNow();
      } else if (ev.t === 'account_status') {
        this.o.onAccountStatus?.(ev.account_id, ev.status);
      }
    };
    socket.onclose = (e) => {
      if (this.socket !== socket) return;
      this.socket = null;
      if (e.code === CLOSE_UNAUTHORIZED) {
        // The token may merely have expired: refresh and try once more before concluding revocation.
        void this.o.api
          .accessToken()
          .then((t) => (t ? this.reconnectLater(true) : this.o.onRevoked()))
          .catch(() => this.reconnectLater());
        return;
      }
      this.reconnectLater();
    };
    socket.onerror = () => {
      /* onclose follows */
    };
  }

  private revokedStrikes = 0;

  private reconnectLater(afterAuthClose = false): void {
    if (!this.running) return;
    if (afterAuthClose) {
      // Two auth closes in a row with a token that refreshes fine means revoked-but-not-yet-401.
      if (++this.revokedStrikes >= 2) {
        this.revokedStrikes = 0;
        this.o.onRevoked();
        return;
      }
    } else {
      this.revokedStrikes = 0;
    }
    this.clearTimer(this.reconnectTimer);
    const ms = BACKOFF[Math.min(this.retries++, BACKOFF.length - 1)]!;
    this.reconnectTimer = this.setTimer(
      () => {
        this.connect();
        void this.syncNow();
      },
      afterAuthClose ? 0 : ms,
    );
  }
}
