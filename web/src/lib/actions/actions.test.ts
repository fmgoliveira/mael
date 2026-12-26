import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Op } from '../proto/Op';
import type { ThreadSummary } from '../proto/ThreadSummary';
import { MailboxIndex } from '../store/model';
import { mailboxes, thread } from '../testing/fixtures';

// A stand-in for the reactive mail state: threads by id, the mailbox index, and a recording dispatch.
const state = vi.hoisted(() => ({
  threads: new Map<string, unknown>(),
  dispatched: [] as unknown[],
  cancelled: [] as string[],
  cancelResult: true,
  mb: null as unknown,
}));

vi.mock('../sync/mail.svelte', () => ({
  mail: {
    thread: (id: string) => state.threads.get(id),
    get mb() {
      return state.mb;
    },
    dispatch: async (op: unknown) => {
      state.dispatched.push(op);
      return { id: `q${state.dispatched.length}`, op };
    },
    cancel: async (id: string) => {
      state.cancelled.push(id);
      return state.cancelResult;
    },
  },
}));

import { toasts } from '../toast.svelte';
import { list } from '../list.svelte';
import { ui } from '../ui.svelte';
import * as actions from './index';

const ops = () => state.dispatched as Op[];

beforeEach(() => {
  state.threads.clear();
  state.dispatched = [];
  state.cancelled = [];
  state.cancelResult = true;
  state.mb = new MailboxIndex(mailboxes('a1'));
  toasts.items = [];
  list.clearSelection();
  list.setCursor(null);
  for (const t of [
    thread('1'),
    thread('2', { pinned: true }),
    thread('3', { category: 'newsletters' }),
  ] as ThreadSummary[])
    state.threads.set(t.id, t);
});

describe('action → op mapping', () => {
  it('done archives the threads and offers undo', async () => {
    await actions.done(['1', '2']);
    expect(ops()).toEqual([{ op: 'archive', thread_ids: ['1', '2'] }]);
    expect(toasts.items[0]!.message).toBe('2 conversations marked as done');
    expect(toasts.items[0]!.action?.label).toBe('Undo');
  });

  it('undo withdraws a queued op instead of sending an inverse', async () => {
    await actions.done(['1']);
    toasts.undoLatest();
    await vi.waitFor(() => expect(state.cancelled).toEqual(['q1']));
    expect(ops()).toHaveLength(1);
  });

  it('undo sends the inverse when the op already left', async () => {
    state.cancelResult = false;
    await actions.done(['1']);
    toasts.undoLatest();
    await vi.waitFor(() => expect(ops()).toHaveLength(2));
    expect(ops()[1]).toEqual({ op: 'undone', thread_ids: ['1'] });
  });

  it('not done moves threads back to the inbox', async () => {
    await actions.notDone(['1']);
    expect(ops()[0]).toEqual({ op: 'undone', thread_ids: ['1'] });
  });

  it('pin toggles: pins unless everything is already pinned, and has no toast', async () => {
    await actions.pin(['1', '2']);
    expect(ops()[0]).toEqual({ op: 'pin', thread_ids: ['1', '2'], pinned: true });
    await actions.pin(['2']);
    expect(ops()[1]).toEqual({ op: 'pin', thread_ids: ['2'], pinned: false });
    expect(toasts.items).toHaveLength(0);
  });

  it('delete undo restores exact labels and pin', async () => {
    state.cancelResult = false;
    await actions.trash(['2']);
    expect(ops()[0]).toEqual({ op: 'trash', thread_ids: ['2'] });
    toasts.undoLatest();
    await vi.waitFor(() => expect(ops()).toHaveLength(3));
    // The server's label op refuses system mailboxes, so the inbox comes back with a move.
    expect(ops()[1]).toEqual({ op: 'move', thread_ids: ['2'], mailbox_id: 'inbox-a1' });
    expect(ops()[2]).toEqual({ op: 'pin', thread_ids: ['2'], pinned: true });
  });

  it('moving to a category teaches the sender and undo restores each previous category', async () => {
    state.cancelResult = false;
    await actions.setCategory(['1', '3'], 'notifications');
    expect(ops()[0]).toEqual({
      op: 'set_category',
      thread_ids: ['1', '3'],
      category: 'notifications',
      apply_to_sender: true,
    });
    toasts.undoLatest();
    await vi.waitFor(() => expect(ops()).toHaveLength(3));
    expect(ops().slice(1)).toEqual([
      { op: 'set_category', thread_ids: ['1'], category: 'people', apply_to_sender: true },
      { op: 'set_category', thread_ids: ['3'], category: 'newsletters', apply_to_sender: true },
    ]);
  });

  it('mark read follows the first unread state when no value is given', async () => {
    state.threads.set('9', thread('9', { unread: true }));
    await actions.markRead(['9']);
    expect(ops()[0]).toEqual({ op: 'mark_read', thread_ids: ['9'], read: true });
  });

  it('read and unread show a toast whose undo restores each conversation', async () => {
    state.cancelResult = false;
    state.threads.set('9', thread('9', { unread: true }));
    await actions.markRead(['9', '1'], true);
    expect(toasts.items[0]!.message).toBe('2 conversations marked as read');
    toasts.undoLatest();
    await vi.waitFor(() => expect(ops()).toHaveLength(2));
    expect(ops()[1]).toEqual({ op: 'mark_read', thread_ids: ['9'], read: false });
    await actions.markRead(['1'], false);
    expect(toasts.items.at(-1)!.message).toBe('Marked as unread');
  });

  it('the automatic mark-read on opening is quiet', async () => {
    state.threads.set('9', thread('9', { unread: true }));
    await actions.markRead(['9'], true, { quiet: true });
    expect(toasts.items).toEqual([]);
  });

  it('closes an open conversation when it leaves the list, or is marked unread', async () => {
    const left: string[][] = [];
    ui.threadsLeft = (ids) => left.push(ids);
    await actions.done(['1']);
    await actions.trash(['2']);
    await actions.snooze(['3'], Date.now() + 3_600_000);
    await actions.markRead(['1'], false);
    await actions.markRead(['1'], true);
    await actions.pin(['1']);
    await actions.blockSender('x@y.z', ['2']);
    expect(left).toEqual([['1'], ['2'], ['3'], ['1'], ['2']]);
    ui.threadsLeft = () => {};
  });

  it('uses the selection, else the cursor, when no ids are passed', async () => {
    list.setCursor('1');
    await actions.done();
    expect(ops()[0]).toEqual({ op: 'archive', thread_ids: ['1'] });
    list.selected = ['2', '3'];
    await actions.done();
    expect(ops()[1]).toEqual({ op: 'archive', thread_ids: ['2', '3'] });
  });

  it('does nothing without targets', async () => {
    await actions.done();
    expect(ops()).toEqual([]);
  });

  it('move undo puts the conversation back in the folder it came from', async () => {
    state.cancelResult = false;
    await actions.move(['1'], 'archive-a1');
    expect(ops()[0]).toEqual({ op: 'move', thread_ids: ['1'], mailbox_id: 'archive-a1' });
    toasts.undoLatest();
    await vi.waitFor(() =>
      expect(ops()[1]).toEqual({ op: 'move', thread_ids: ['1'], mailbox_id: 'inbox-a1' }),
    );
  });
});

describe('list state after removal', () => {
  it('lands the cursor on the neighbour when its thread leaves', () => {
    list.order = ['a', 'b', 'c'];
    list.setCursor('b');
    list.settleAfterRemoval(['b']);
    expect(list.cursorId).toBe('c');
    list.order = ['a', 'c'];
    list.setCursor('c');
    list.settleAfterRemoval(['c']);
    expect(list.cursorId).toBe('a');
  });
});

describe('shortcuts act on the row under the pointer', () => {
  it('targets the hovered thread, not the one last opened', () => {
    list.clearSelection();
    list.order = ['a', 'b', 'c'];
    list.setCursor('a');
    list.setHover('c');
    expect(list.targets()).toEqual(['c']);
    list.setHover(null);
    expect(list.targets()).toEqual(['a']);
  });
  it('keeps pointing at the row that slides under a still pointer after a removal', () => {
    list.order = ['a', 'b', 'c'];
    list.setCursor('a');
    list.setHover('b');
    list.settleAfterRemoval(['b']);
    expect(list.hoverId).toBe('c');
  });
  it('a key move starts from the pointed row and hands control back to the keyboard', () => {
    list.order = ['a', 'b', 'c'];
    list.setCursor('a');
    list.setHover('b');
    expect(list.move(1)).toBe('c');
    expect(list.hoverId).toBeNull();
  });
  it('ignores a hovered thread that left the list', () => {
    list.order = ['a', 'b'];
    list.setCursor('a');
    list.setHover('gone');
    expect(list.targets()).toEqual(['a']);
  });
});

describe('create label', () => {
  it('queues create_label before the label op that uses the new id', async () => {
    state.threads.set('x', thread('x', { account_id: 'a2' }));
    const id = await actions.createLabel(['1', '2', 'x'], 'a1', 'Receipts', 'mb-new');
    expect(id).toBe('mb-new');
    expect(ops()).toEqual([
      { op: 'create_label', mailbox_id: 'mb-new', account_id: 'a1', name: 'Receipts' },
      { op: 'label', thread_ids: ['1', '2'], add: ['mb-new'], remove: [] },
    ]);
  });

  it('makes fresh ids', () => {
    expect(actions.newLabelId()).toMatch(/^mb-[0-9a-f]{32}$/);
    expect(actions.newLabelId()).not.toBe(actions.newLabelId());
  });
});
