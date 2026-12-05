/** Template variables: `{first_name}`, `{name}`, `{email}` filled from the first recipient. */

export interface Person {
  name: string | null;
  email: string;
}

/** First name from a display name, or a readable guess from the address (`ann.lee@x` → `Ann`). */
export function firstName(p: Person | undefined): string {
  if (!p) return '';
  const name = (p.name ?? '').trim();
  if (name) {
    // "Lee, Ann" is a surname first; take what follows the comma.
    const parts = name.includes(',') ? name.split(',').reverse().join(' ') : name;
    return parts.trim().split(/\s+/)[0] ?? '';
  }
  const local = p.email.split('@')[0] ?? '';
  const word = local.split(/[._+-]/)[0] ?? '';
  return word ? word[0]!.toUpperCase() + word.slice(1) : '';
}

function esc(v: string): string {
  return v
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/** Variables a template may use. Unknown `{words}` are left alone. */
export function variables(p: Person | undefined): Record<string, string> {
  return {
    first_name: firstName(p),
    name: (p?.name ?? '').trim() || firstName(p),
    email: p?.email ?? '',
  };
}

/** Fills `{variable}` placeholders. Values are escaped when `html` is true. A variable with no
 * value (no recipient yet) is left as typed, so the person sees what still needs filling. */
export function fill(text: string, p: Person | undefined, html: boolean): string {
  const vars = variables(p);
  return text.replace(/\{([a-z_]+)\}/g, (whole, key: string) => {
    const v = vars[key];
    if (!v) return whole;
    return html ? esc(v) : v;
  });
}
