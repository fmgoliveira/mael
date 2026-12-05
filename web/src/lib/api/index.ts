import { LocalTokenStore } from '../auth/storage';
import { ApiClient, webLock } from './client';

export * from './client';

type SignedOutListener = () => void;
const listeners = new Set<SignedOutListener>();

/** Subscribe to "the session ended" (refresh rejected or device revoked). */
export function onSignedOut(fn: SignedOutListener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export const tokenStore = new LocalTokenStore();

/** The app-wide API client. */
export const api = new ApiClient({
  store: tokenStore,
  withLock: webLock,
  onSignedOut: () => listeners.forEach((fn) => fn()),
});
