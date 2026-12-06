/**
 * What the UI needs to know about the shell it runs in. In a browser the app is served by the
 * Mael server itself, so every URL is relative. In the Windows app (Tauri) the UI is loaded from
 * disk and must be told which server to talk to.
 */

const SERVER_KEY = 'mael.server';

/** True inside the Tauri shell (the Windows app). */
export function isDesktop(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/** The client kind reported to the server at sign-in. */
export function clientPlatform(): 'web' | 'windows' {
  return isDesktop() ? 'windows' : 'web';
}

/**
 * Turns what a person typed into a base URL: adds `https://` when no scheme is given (plain
 * `http://` only when typed, e.g. for a LAN host) and drops a trailing slash or path.
 * Returns `null` when it cannot be a server address.
 */
export function normalizeServerUrl(input: string): string | null {
  const raw = input.trim();
  if (!raw) return null;
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(raw) ? raw : `https://${raw}`;
  try {
    const u = new URL(withScheme);
    if (u.protocol !== 'https:' && u.protocol !== 'http:') return null;
    if (!u.hostname) return null;
    return u.origin;
  } catch {
    return null;
  }
}

/** The configured server's base URL: `''` (same origin) in a browser, the saved one on desktop. */
export function serverBase(): string {
  if (!isDesktop()) return '';
  try {
    return localStorage.getItem(SERVER_KEY) ?? '';
  } catch {
    return '';
  }
}

/** True when this shell still needs a server address before it can sign in. */
export function needsServer(): boolean {
  return isDesktop() && serverBase() === '';
}

export function saveServer(url: string): void {
  localStorage.setItem(SERVER_KEY, url);
}

export function forgetServer(): void {
  localStorage.removeItem(SERVER_KEY);
}

/** Asks `url` for its health endpoint; resolves when it answers like a Mael server. */
export async function checkServer(url: string, doFetch: typeof fetch = fetch): Promise<boolean> {
  try {
    const res = await doFetch(`${url}/api/v1/health`, { cache: 'no-store' });
    if (!res.ok) return false;
    const body = (await res.json()) as { status?: unknown };
    return typeof body.status === 'string';
  } catch {
    return false;
  }
}
