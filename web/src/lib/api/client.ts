import type { ApiError } from '../proto/ApiError';
import type { TokenPair } from '../proto/TokenPair';

/** What the client keeps of a session. Shared between tabs through the token store. */
export interface Session {
  accessToken: string;
  /** Epoch milliseconds when the access token stops being valid. */
  accessExpiresAt: number;
  refreshToken: string;
  deviceId: string;
}

/** Where sessions live. The browser implementation uses localStorage; tests use memory. */
export interface TokenStore {
  load(): Session | null;
  save(session: Session): void;
  clear(): void;
}

/** A failed API call. `status` is the HTTP status, `code` the server's stable error code. */
export class ApiException extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly retryAfter: number | null = null,
  ) {
    super(message);
    this.name = 'ApiException';
  }

  /** True for failures that mean "the network or server is unavailable", not a rejected request. */
  get transient(): boolean {
    return this.status === 0 || this.status >= 500 || this.status === 429;
  }
}

export function sessionFromPair(pair: TokenPair, now = Date.now()): Session {
  return {
    accessToken: pair.access_token,
    // Refresh 10 s early so a request in flight never carries an expired token.
    accessExpiresAt: now + pair.access_expires_in * 1000 - 10_000,
    refreshToken: pair.refresh_token,
    deviceId: pair.device_id,
  };
}

export interface ClientOptions {
  store: TokenStore;
  /** Server origin; a function is re-read on every call (the desktop app lets you change server). */
  baseUrl?: string | (() => string);
  fetch?: typeof fetch;
  /** Called once when the session can no longer be refreshed (revoked or expired). */
  onSignedOut?: () => void;
  /** Runs `fn` while holding a cross-tab lock, so only one tab rotates the refresh token. */
  withLock?: <T>(fn: () => Promise<T>) => Promise<T>;
  now?: () => number;
}

/** Runs `fn` under a Web Lock when the browser has them, otherwise directly. */
export function webLock<T>(fn: () => Promise<T>): Promise<T> {
  if (typeof navigator !== 'undefined' && navigator.locks) {
    return navigator.locks.request('mael-token-refresh', fn);
  }
  return fn();
}

export class ApiClient {
  private readonly store: TokenStore;
  private readonly base: () => string;
  private readonly doFetch: typeof fetch;
  private readonly onSignedOut: () => void;
  private readonly withLock: <T>(fn: () => Promise<T>) => Promise<T>;
  private readonly now: () => number;
  private refreshing: Promise<Session | null> | null = null;

  constructor(opts: ClientOptions) {
    this.store = opts.store;
    const b = opts.baseUrl ?? '';
    this.base = typeof b === 'function' ? b : () => b;
    this.doFetch = opts.fetch ?? ((...a) => fetch(...a));
    this.onSignedOut = opts.onSignedOut ?? (() => {});
    this.withLock = opts.withLock ?? ((fn) => fn());
    this.now = opts.now ?? Date.now;
  }

  get session(): Session | null {
    return this.store.load();
  }

  url(path: string): string {
    return `${this.base()}/api/v1${path}`;
  }

  /** Calls the API with the bearer token, refreshing it once on 401. */
  async request<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    let session = this.store.load();
    if (session && session.accessExpiresAt <= this.now()) {
      session = await this.refresh(session);
    }
    let res = await this.send(method, path, body, session?.accessToken, signal);
    if (res.status === 401 && session) {
      const next = await this.refresh(session);
      if (next) res = await this.send(method, path, body, next.accessToken, signal);
    }
    return this.parse<T>(res);
  }

  /** Downloads a binary endpoint (attachments, inline images) with the bearer token. */
  async blob(path: string): Promise<Blob> {
    let session = this.store.load();
    if (session && session.accessExpiresAt <= this.now()) session = await this.refresh(session);
    let res = await this.send('GET', path, undefined, session?.accessToken);
    if (res.status === 401 && session) {
      const next = await this.refresh(session);
      if (next) res = await this.send('GET', path, undefined, next.accessToken);
    }
    if (!res.ok)
      throw new ApiException(res.status, `http_${res.status}`, `Download failed (${res.status})`);
    return res.blob();
  }

  /** Uploads a file as the raw request body (drafts' attachments and pasted images). */
  async upload<T>(path: string, body: Blob, type: string): Promise<T> {
    const go = (token: string | undefined) => {
      const headers: Record<string, string> = {
        Accept: 'application/json',
        'Content-Type': type || 'application/octet-stream',
      };
      if (token) headers.Authorization = `Bearer ${token}`;
      return this.doFetch(this.url(path), {
        method: 'POST',
        headers,
        body,
        cache: 'no-store',
      }).catch(() => {
        throw new ApiException(0, 'network', 'Cannot reach the server');
      });
    };
    let session = this.store.load();
    if (session && session.accessExpiresAt <= this.now()) session = await this.refresh(session);
    let res = await go(session?.accessToken);
    if (res.status === 401 && session) {
      const next = await this.refresh(session);
      if (next) res = await go(next.accessToken);
    }
    return this.parse<T>(res);
  }

  /** Calls an endpoint that needs no token (login, refresh). */
  async anonymous<T>(method: string, path: string, body?: unknown): Promise<T> {
    return this.parse<T>(await this.send(method, path, body, undefined));
  }

  get<T>(path: string, signal?: AbortSignal): Promise<T> {
    return this.request<T>('GET', path, undefined, signal);
  }
  post<T>(path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    return this.request<T>('POST', path, body, signal);
  }
  put<T>(path: string, body?: unknown): Promise<T> {
    return this.request<T>('PUT', path, body);
  }
  patch<T>(path: string, body?: unknown): Promise<T> {
    return this.request<T>('PATCH', path, body);
  }
  delete<T>(path: string): Promise<T> {
    return this.request<T>('DELETE', path);
  }

  /** Returns a valid access token, refreshing first when needed (used by the WebSocket). */
  async accessToken(): Promise<string | null> {
    let session = this.store.load();
    if (!session) return null;
    if (session.accessExpiresAt <= this.now()) session = await this.refresh(session);
    return session?.accessToken ?? null;
  }

  /**
   * Exchanges the refresh token for a new pair. Single-flight inside a tab, and serialised across
   * tabs by `withLock`; a tab that lost the race finds the winner's session in the store and uses it.
   */
  refresh(stale: Session): Promise<Session | null> {
    this.refreshing ??= this.withLock(() => this.doRefresh(stale)).finally(() => {
      this.refreshing = null;
    });
    return this.refreshing;
  }

  private async doRefresh(stale: Session): Promise<Session | null> {
    const current = this.store.load();
    if (!current) return null;
    // Another tab already rotated the tokens while we waited for the lock.
    if (current.refreshToken !== stale.refreshToken && current.accessExpiresAt > this.now()) {
      return current;
    }
    let res: Response;
    try {
      res = await this.send(
        'POST',
        '/auth/refresh',
        { refresh_token: current.refreshToken },
        undefined,
      );
    } catch {
      // Offline: keep the session, let the caller fail with the network error.
      return current;
    }
    if (res.status === 401 || res.status === 403) {
      this.store.clear();
      this.onSignedOut();
      return null;
    }
    if (!res.ok) return current;
    const next = sessionFromPair((await res.json()) as TokenPair, this.now());
    this.store.save(next);
    return next;
  }

  private async send(
    method: string,
    path: string,
    body: unknown,
    token: string | undefined,
    signal?: AbortSignal,
  ): Promise<Response> {
    const headers: Record<string, string> = { Accept: 'application/json' };
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    if (token) headers.Authorization = `Bearer ${token}`;
    try {
      return await this.doFetch(this.url(path), {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
        signal,
        cache: 'no-store',
      });
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') throw e;
      throw new ApiException(0, 'network', 'Cannot reach the server');
    }
  }

  private async parse<T>(res: Response): Promise<T> {
    if (res.ok) {
      if (res.status === 204) return undefined as T;
      const text = await res.text();
      return (text ? JSON.parse(text) : undefined) as T;
    }
    let err: Partial<ApiError> = {};
    try {
      err = (await res.json()) as ApiError;
    } catch {
      /* body was not JSON */
    }
    throw new ApiException(
      res.status,
      err.code ?? `http_${res.status}`,
      err.message ?? `Request failed (${res.status})`,
      err.retry_after ?? null,
    );
  }
}
