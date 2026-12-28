import type { Session, TokenStore } from '../api/client';
import { syncSessionToShell } from '../platform/session';

const KEY = 'mael.session';

/**
 * Sessions live in localStorage so every tab shares them and a reload keeps you signed in.
 * See docs/web.md for why this beats a cookie for this deployment.
 */
export class LocalTokenStore implements TokenStore {
  load(): Session | null {
    try {
      const raw = localStorage.getItem(KEY);
      return raw ? (JSON.parse(raw) as Session) : null;
    } catch {
      return null;
    }
  }
  save(session: Session): void {
    localStorage.setItem(KEY, JSON.stringify(session));
    syncSessionToShell(session);
  }
  clear(): void {
    localStorage.removeItem(KEY);
    syncSessionToShell(null);
  }
}

/** In-memory store for tests. */
export class MemoryTokenStore implements TokenStore {
  constructor(private session: Session | null = null) {}
  load(): Session | null {
    return this.session ? { ...this.session } : null;
  }
  save(session: Session): void {
    this.session = { ...session };
  }
  clear(): void {
    this.session = null;
  }
}
