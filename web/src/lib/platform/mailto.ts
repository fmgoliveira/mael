import type { ComposeRequest } from '../ui.svelte';

/**
 * Turns a `mailto:` link into what the composer should open with (RFC 6068): addresses in the path
 * and in `to=`, plus `cc`, `bcc`, `subject` and `body`. Returns null for anything else.
 */
export function parseMailto(url: string): Extract<ComposeRequest, { kind: 'new' }> | null {
  if (!/^mailto:/i.test(url.trim())) return null;
  const rest = url.trim().slice('mailto:'.length);
  const q = rest.indexOf('?');
  const decode = (s: string) => {
    try {
      return decodeURIComponent(s.replace(/\+/g, ' '));
    } catch {
      return s;
    }
  };
  const list = (s: string | undefined) =>
    (s ?? '')
      .split(',')
      .map((a) => decode(a).trim())
      .filter((a) => /^[^\s@<>]+@[^\s@<>]+$/.test(a));
  const params = new Map<string, string>();
  if (q >= 0) {
    for (const part of rest.slice(q + 1).split('&')) {
      const eq = part.indexOf('=');
      const key = (eq < 0 ? part : part.slice(0, eq)).toLowerCase();
      if (key && !params.has(key)) params.set(key, eq < 0 ? '' : part.slice(eq + 1));
    }
  }
  const to = [...list(q >= 0 ? rest.slice(0, q) : rest), ...list(params.get('to'))];
  const text = (k: string) => {
    const v = params.get(k);
    // Headers cannot carry line breaks: a crafted link must not inject one.
    return v === undefined
      ? undefined
      : decode(v)
          .replace(/[\r\n]+/g, ' ')
          .trim();
  };
  const req: Extract<ComposeRequest, { kind: 'new' }> = { kind: 'new' };
  if (to.length) req.to = to.join(', ');
  const cc = list(params.get('cc'));
  if (cc.length) req.cc = cc.join(', ');
  const bcc = list(params.get('bcc'));
  if (bcc.length) req.bcc = bcc.join(', ');
  const subject = text('subject');
  if (subject) req.subject = subject;
  const body = params.get('body');
  if (body !== undefined) req.body = decode(body).replace(/\r\n?/g, '\n');
  return req;
}
