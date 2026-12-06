import { describe, expect, it } from 'vitest';
import type { Mailbox } from '../proto/Mailbox';
import { folderTree } from './folderTree';

const mb = (id: string, name: string, parent_id: string | null = null): Mailbox =>
  ({ id, account_id: 'a', name, role: 'custom', parent_id, unread_count: 0 }) as unknown as Mailbox;

describe('folderTree', () => {
  it('nests by parent_id and by "Parent/Child" names, children right under their parent', () => {
    const t = folderTree([mb('c', 'Uni/RC'), mb('a', 'Uni'), mb('b', 'Zed'), mb('d', 'Sub', 'b')]);
    expect(t.map((f) => [f.label, f.depth])).toEqual([
      ['Uni', 0],
      ['RC', 1],
      ['Zed', 0],
      ['Sub', 1],
    ]);
  });
  it('keeps a folder whose parent is missing at the top', () => {
    expect(folderTree([mb('x', 'Lost', 'gone')]).map((f) => f.depth)).toEqual([0]);
  });
});
