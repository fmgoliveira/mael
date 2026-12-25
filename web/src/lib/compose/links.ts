/**
 * Large attachments sent as download links (#120). The server hosts the file; the message carries
 * a block with the name, size, address and expiry. The block is ordinary paragraphs in the body
 * (the editor keeps them as they are, and the plain-text part shows the full address).
 * Android builds the same block in `ui/composer/Links.kt`.
 */

/** One file that went out as a link, for this composing session. */
export interface LinkedFile {
  id: string;
  filename: string;
  size: number;
  url: string;
  expires_at: number;
}

/** Expiry choices, in days; the server accepts exactly these. */
export const EXPIRY_DAYS = [1, 7, 14, 30] as const;
export const DEFAULT_EXPIRY_DAYS = 14;
/** Offer a link above this much attachment data, in MB (a setting). */
export const THRESHOLD_CHOICES_MB = [5, 10, 20, 25, 50] as const;
export const DEFAULT_THRESHOLD_MB = 20;
/** The most one ordinary upload can be; bigger files can only travel as a link. */
export const MAX_ATTACHMENT_BYTES = 30 * 1024 * 1024;

const esc = (v: string) =>
  v.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

export function expiryLabel(days: number): string {
  return days === 1 ? '1 day' : `${days} days`;
}

function size(n: number): string {
  if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(1)} GB`;
}

/** The body block for these links, built for a reader in `locale`. */
export function linksBlock(items: readonly LinkedFile[], locale?: string): string {
  if (!items.length) return '';
  const fmt = (ms: number) =>
    new Intl.DateTimeFormat(locale, { dateStyle: 'long' }).format(new Date(ms));
  const rows = items
    .map(
      (f) =>
        `<p><strong>${esc(f.filename)}</strong> (${size(f.size)}, link works until ${esc(fmt(f.expires_at))})<br><a href="${esc(f.url)}">${esc(f.url)}</a></p>`,
    )
    .join('');
  return `<p>${items.length === 1 ? 'Download link:' : 'Download links:'}</p>${rows}`;
}
