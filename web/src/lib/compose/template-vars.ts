/**
 * Template variables (#118). Resolved on the client when a template is inserted; the server only
 * stores the text. `android/.../ui/composer/TemplateVars.kt` behaves identically and both run the
 * cases in `web/fixtures/template-vars.json`: change them together.
 *
 * Syntax: `{{first_name}}` built-ins, `{{?label}}` / `{{?label|default}}` blanks, `\{{` literal braces.
 * The single-brace `{first_name}` of the first templates still works for those three names.
 */
import { firstName, type Person } from '../library/templates';

export type { Person };

export interface VarContext {
  /** First To recipient. */
  to?: Person;
  /** The sending identity. */
  me?: Person;
  subject?: string;
  now?: Date;
  locale?: string;
  timeZone?: string;
}

/** A value the person has to type before the template can be inserted. */
export interface Blank {
  key: string;
  label: string;
  default: string;
}

export type VarKind = 'builtin' | 'blank' | 'unknown';
export interface Detected {
  /** As written between the braces, e.g. `first_name` or `?Deadline`. */
  token: string;
  kind: VarKind;
}

export const BUILTINS = [
  'first_name',
  'name',
  'email',
  'my_name',
  'my_email',
  'date',
  'today',
  'weekday',
  'time',
  'subject',
] as const;

/** One-line descriptions, shown in the template editor's help. */
export const BUILTIN_HELP: Record<(typeof BUILTINS)[number], string> = {
  first_name: 'First name of the first recipient',
  name: 'Full name of the first recipient',
  email: 'Address of the first recipient',
  my_name: 'Your name on the sending identity',
  my_email: 'Your sending address',
  date: 'Today, long (25 December 2026)',
  today: 'Today, short (25/12/2026)',
  weekday: 'Day of the week',
  time: 'Current time',
  subject: 'Subject of the message',
};

type Piece =
  | { t: 'text'; s: string }
  | { t: 'var'; name: string; raw: string }
  | { t: 'blank'; label: string; def: string; raw: string };

// `\{{` | `{{ ?label|default }}` | legacy `{first_name}`. Content may not contain braces, so nested or
// unclosed braces never match and stay as typed.
const TOKEN =
  /\\\{\{|\{\{\s*(\?)?([^{}|]*?)\s*(?:\|([^{}]*))?\}\}|(?<!\{)\{(first_name|name|email)\}(?!\})/g;

function scan(text: string): Piece[] {
  const out: Piece[] = [];
  let last = 0;
  for (const m of text.matchAll(TOKEN)) {
    const at = m.index ?? 0;
    if (at > last) out.push({ t: 'text', s: text.slice(last, at) });
    last = at + m[0].length;
    if (m[0] === '\\{{') out.push({ t: 'text', s: '{{' });
    else if (m[4]) out.push({ t: 'var', name: m[4], raw: m[0] });
    else if (m[1]) {
      const label = decodeEntities(m[2] ?? '').trim();
      if (label) out.push({ t: 'blank', label, def: decodeEntities(m[3] ?? ''), raw: m[0] });
      else out.push({ t: 'text', s: m[0] });
    } else if ((BUILTINS as readonly string[]).includes(m[2] ?? ''))
      out.push({ t: 'var', name: m[2]!, raw: m[0] });
    else out.push({ t: 'text', s: m[0] });
  }
  if (last < text.length) out.push({ t: 'text', s: text.slice(last) });
  return out;
}

const ENTITIES: Record<string, string> = {
  '&amp;': '&',
  '&lt;': '<',
  '&gt;': '>',
  '&quot;': '"',
  '&#39;': "'",
  '&nbsp;': ' ',
};
/** Template HTML holds escaped text; the prompt shows and re-escapes plain text. */
function decodeEntities(s: string): string {
  return s.replace(/&(?:amp|lt|gt|quot|#39|nbsp);/g, (e) => ENTITIES[e] ?? e);
}

function esc(v: string): string {
  return v
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function fmt(now: Date, locale: string | undefined, timeZone: string | undefined, o: object) {
  return new Intl.DateTimeFormat(locale, { ...o, timeZone }).format(now);
}

/** Value of a built-in, or '' when it is not known yet (it then becomes a blank). */
function builtin(name: string, c: VarContext): string {
  const now = c.now ?? new Date();
  switch (name) {
    case 'first_name':
      return firstName(c.to);
    case 'name':
      return (c.to?.name ?? '').trim() || firstName(c.to);
    case 'email':
      return c.to?.email ?? '';
    case 'my_name':
      return (c.me?.name ?? '').trim();
    case 'my_email':
      return c.me?.email ?? '';
    case 'date':
      return fmt(now, c.locale, c.timeZone, { dateStyle: 'long' });
    case 'today':
      return fmt(now, c.locale, c.timeZone, { dateStyle: 'short' });
    case 'weekday':
      return fmt(now, c.locale, c.timeZone, { weekday: 'long' });
    case 'time':
      return fmt(now, c.locale, c.timeZone, { timeStyle: 'short' });
    case 'subject':
      return (c.subject ?? '').trim();
    default:
      return '';
  }
}

function humanize(name: string): string {
  const s = name.replace(/_/g, ' ');
  return s[0]!.toUpperCase() + s.slice(1);
}

/** What still needs typing for these texts (subject and body), in order of appearance, one per key. */
export function blanksFor(texts: string[], ctx: VarContext): Blank[] {
  const seen = new Map<string, Blank>();
  for (const text of texts)
    for (const p of scan(text)) {
      if (p.t === 'blank') {
        const key = '?' + p.label;
        if (!seen.has(key)) seen.set(key, { key, label: p.label, default: p.def });
      } else if (p.t === 'var' && !builtin(p.name, ctx) && !seen.has(p.name))
        seen.set(p.name, { key: p.name, label: humanize(p.name), default: '' });
    }
  return [...seen.values()];
}

/**
 * Fills the variables. `values` answers the blanks by key; a missing answer falls back to the
 * default (or nothing). Values are escaped when `html`, so a name cannot inject markup.
 */
export function resolveTemplate(
  text: string,
  ctx: VarContext,
  values: Record<string, string>,
  html: boolean,
): string {
  const put = (v: string) => (html ? esc(v) : v);
  return scan(text)
    .map((p) => {
      if (p.t === 'text') return p.s;
      if (p.t === 'blank') return put(values['?' + p.label] ?? p.def);
      return put(builtin(p.name, ctx) || (values[p.name] ?? ''));
    })
    .join('');
}

/** Variables used in a text, for the editor's chips: known names, blanks, and unknown ones to flag. */
export function detect(text: string): Detected[] {
  const out: Detected[] = [];
  const seen = new Set<string>();
  const add = (token: string, kind: VarKind) => {
    if (!seen.has(token)) {
      seen.add(token);
      out.push({ token, kind });
    }
  };
  for (const p of scan(text)) {
    if (p.t === 'var') add(p.name, 'builtin');
    else if (p.t === 'blank') add('?' + p.label, 'blank');
  }
  // Unknown names stay as text after scan(); find them separately so the editor can flag them.
  for (const m of text.matchAll(/(?<!\\)\{\{\s*([^{}?|\s][^{}|]*?)\s*(?:\|[^{}]*)?\}\}/g)) {
    const name = m[1]!;
    if (!(BUILTINS as readonly string[]).includes(name)) add(name, 'unknown');
  }
  return out;
}

/** Plausible values for "Preview with sample values". */
export function sampleContext(): VarContext {
  return {
    to: { name: 'Ada Lovelace', email: 'ada@example.com' },
    me: { name: 'Francisco', email: 'me@example.com' },
    subject: 'Quarterly plan',
  };
}
