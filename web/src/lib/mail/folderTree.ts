import type { Mailbox } from '../proto/Mailbox';

export interface Folder {
  m: Mailbox;
  depth: number;
  /** Last path segment for nested "Parent/Child" names. */
  label: string;
}

const roleOrder: Mailbox['role'][] = [
  'inbox',
  'drafts',
  'sent',
  'archive',
  'spam',
  'trash',
  'custom',
];

/** Folders as a depth-first tree: parent_id nests them, and so does a "Parent/Child" name when no parent is set. */
export function folderTree(all: Mailbox[]): Folder[] {
  const byId = new Map(all.map((m) => [m.id, m]));
  const byName = new Map(all.map((m) => [m.name, m]));
  const parentOf = (m: Mailbox): Mailbox | undefined => {
    if (m.role !== 'custom') return undefined;
    const p = m.parent_id ? byId.get(m.parent_id) : undefined;
    if (p && p.id !== m.id) return p;
    const cut = m.name.lastIndexOf('/');
    return cut > 0 ? byName.get(m.name.slice(0, cut)) : undefined;
  };
  const kids = new Map<string | null, Mailbox[]>();
  for (const m of all) {
    const key = parentOf(m)?.id ?? null;
    kids.set(key, [...(kids.get(key) ?? []), m]);
  }
  const order = (a: Mailbox, b: Mailbox) =>
    roleOrder.indexOf(a.role) - roleOrder.indexOf(b.role) || (a.name < b.name ? -1 : 1);
  const out: Folder[] = [];
  const seen = new Set<string>();
  const walk = (key: string | null, depth: number) => {
    for (const m of (kids.get(key) ?? []).sort(order)) {
      if (seen.has(m.id)) continue;
      seen.add(m.id);
      const cut = m.name.lastIndexOf('/');
      out.push({ m, depth, label: depth > 0 && cut >= 0 ? m.name.slice(cut + 1) : m.name });
      walk(m.id, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}
