import { api } from '../api';
import type { MessageBody } from '../proto/MessageBody';
import { isDesktop } from '../platform';
import { saveAs, saveDownload } from '../platform/download';
import { mail } from '../sync/mail.svelte';

const bodies = new Map<string, Promise<MessageBody>>();
const MAX_CACHED = 100;

/**
 * Cache first (the Windows app keeps bodies on disk, so mail reads offline), then the server.
 * A body that had to be fetched is written back to the cache.
 */
async function fetchBody(messageId: string): Promise<MessageBody> {
  const store = mail.cache;
  const cached = await store?.getBody?.(messageId).catch(() => undefined);
  if (cached) return cached;
  const body = await api.get<MessageBody>(`/messages/${encodeURIComponent(messageId)}/body`);
  void store?.putBody?.(body).catch(() => {});
  return body;
}

/** Message bodies, fetched once and kept for the session (the server caches them too). */
export function loadBody(messageId: string): Promise<MessageBody> {
  let p = bodies.get(messageId);
  if (!p) {
    p = fetchBody(messageId);
    bodies.set(messageId, p);
    // Failed fetches must not stick.
    p.catch(() => bodies.delete(messageId));
    if (bodies.size > MAX_CACHED) bodies.delete(bodies.keys().next().value!);
  }
  return p;
}

function toDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.onerror = () => reject(r.error);
    r.readAsDataURL(blob);
  });
}

/** Fetches inline images (they need the bearer token, which `<img>` cannot send) as data: URLs. */
export async function loadInline(urls: string[]): Promise<Map<string, string>> {
  const out = new Map<string, string>();
  await Promise.all(
    urls.slice(0, 40).map(async (u) => {
      try {
        const blob = await api.blob(u.replace(/^\/api\/v1/, ''));
        if (blob.type.startsWith('image/') && blob.size <= 5 * 1024 * 1024)
          out.set(u, await toDataUrl(blob));
      } catch {
        /* a missing inline image stays blank */
      }
    }),
  );
  return out;
}

export async function fetchAttachment(messageId: string, attachmentId: string): Promise<Blob> {
  return api.blob(
    `/messages/${encodeURIComponent(messageId)}/attachments/${encodeURIComponent(attachmentId)}`,
  );
}

function browserDownload(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** Saves an attachment: in the browser as a download, in the Windows app to Downloads, then opened. */
export async function downloadAttachment(
  messageId: string,
  attachmentId: string,
  filename: string,
): Promise<void> {
  const blob = await fetchAttachment(messageId, attachmentId);
  if (isDesktop()) await saveDownload(blob, filename);
  else browserDownload(blob, filename);
}

/** Saves an attachment where the person chooses ("Save as…"). */
export async function saveAttachmentAs(
  messageId: string,
  attachmentId: string,
  filename: string,
): Promise<void> {
  const blob = await fetchAttachment(messageId, attachmentId);
  await saveAs(blob, filename, () => browserDownload(blob, filename), isDesktop());
}
