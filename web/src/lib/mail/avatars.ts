import { api, ApiException } from '../api';

/** Picture URLs (blob:) by address; `null` once the providers are known to have none. */
const cache = new Map<string, Promise<string | null>>();
const waiting: (() => void)[] = [];
const MAX_PARALLEL = 3;
let running = 0;

async function slot(): Promise<void> {
  if (running >= MAX_PARALLEL) await new Promise<void>((r) => waiting.push(r));
  running++;
}
function release(): void {
  running--;
  waiting.shift()?.();
}

/** A sender's picture from the Google or Microsoft address book, fetched once per session. */
export function avatarUrl(email: string): Promise<string | null> {
  const key = email.trim().toLowerCase();
  let p = cache.get(key);
  if (!p) {
    p = (async () => {
      await slot();
      try {
        const blob = await api.blob(`/avatars?email=${encodeURIComponent(key)}`);
        return blob.type.startsWith('image/') ? URL.createObjectURL(blob) : null;
      } catch (e) {
        // "None" is an answer; a network failure is retried next time.
        if (!(e instanceof ApiException) || e.status >= 500) cache.delete(key);
        return null;
      } finally {
        release();
      }
    })();
    cache.set(key, p);
  }
  return p;
}
