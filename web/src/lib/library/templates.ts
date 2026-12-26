/** Name helpers for template variables (the resolver is `compose/template-vars.ts`). */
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
