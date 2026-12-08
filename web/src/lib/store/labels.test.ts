import { describe, expect, it } from 'vitest';
import type { Op } from '../proto/Op';
import { labelNameProblem, withPendingLabels } from './model';
import { mailbox, mailboxes } from '../testing/fixtures';

const boxes = [...mailboxes('a1'), { ...mailbox('work', 'a1', 'custom'), name: 'Work' }];

describe('new labels', () => {
  it('follow the server rules and must be new in the account', () => {
    expect(labelNameProblem('Receipts', 'a1', boxes)).toBeNull();
    expect(labelNameProblem('  ', 'a1', boxes)).toBe('The label needs a name.');
    expect(labelNameProblem(' Receipts', 'a1', boxes)).toBe(
      "The name can't start or end with a space.",
    );
    expect(labelNameProblem('x'.repeat(101), 'a1', boxes)).toBe(
      'The name is longer than 100 characters.',
    );
    expect(labelNameProblem('x'.repeat(100), 'a1', boxes)).toBeNull();
    for (const bad of ['a/b', 'a\\b', 'a\tb', 'a\u0085b'])
      expect(labelNameProblem(bad, 'a1', boxes)).toBe("The name can't contain / or \\.");
    expect(labelNameProblem('work', 'a1', boxes)).toBe(
      'A label or folder named work already exists.',
    );
    expect(labelNameProblem('SPAM', 'a1', boxes)).toBe(
      'A label or folder named SPAM already exists.',
    );
    expect(labelNameProblem('Work', 'a2', boxes)).toBeNull();
  });

  it('show at once while the create_label op is pending, and once only after sync', () => {
    const pending: Op[] = [
      { op: 'create_label', mailbox_id: 'mb-new', account_id: 'a1', name: 'Receipts' },
      { op: 'label', thread_ids: ['t'], add: ['mb-new'], remove: [] },
    ];
    const shown = withPendingLabels(boxes, pending);
    expect(shown.at(-1)).toMatchObject({ id: 'mb-new', name: 'Receipts', role: 'custom' });
    expect(shown).toHaveLength(boxes.length + 1);
    const synced = [...boxes, mailbox('mb-new', 'a1', 'custom')];
    expect(withPendingLabels(synced, pending)).toBe(synced);
  });
});
