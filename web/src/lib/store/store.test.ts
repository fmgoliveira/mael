import { beforeEach, describe, expect, it } from 'vitest';
import { IdbStore } from './idb';
import { MemoryStore } from './memory';
import type { Store } from './types';
import { account, mailboxes, message, page, thread } from '../testing/fixtures';

const impls: [string, () => Promise<Store>][] = [
  ['IdbStore', async () => IdbStore.open(`t-${Math.random()}`)],
  ['MemoryStore', async () => new MemoryStore()],
];

describe.each(impls)('%s', (_name, make) => {
  let store: Store;
  beforeEach(async () => {
    store = await make();
  });

  it('persists a changes page with its state, and deletes tombstoned rows', async () => {
    await store.applyChanges(
      page(7, {
        accounts: [account()],
        mailboxes: mailboxes(),
        threads: [thread('1'), thread('2')],
        messages: [message('m1', '1')],
      }),
    );
    await store.applyChanges(page(9, {}, false, { threads: ['2'] }));
    const snap = await store.load();
    expect(snap.state).toBe(9);
    expect(snap.threads.map((t) => t.id)).toEqual(['1']);
    expect(snap.mailboxes).toHaveLength(6);
    expect((await store.messagesOf('1')).map((m) => m.id)).toEqual(['m1']);
    expect(await store.messagesOf('2')).toEqual([]);
  });

  it('keeps ops in creation order and survives a resync reset', async () => {
    await store.putOp({
      id: 'b',
      op: { op: 'pin', thread_ids: ['1'], pinned: true },
      createdAt: 2,
      attempts: 0,
      sent: false,
    });
    await store.putOp({
      id: 'a',
      op: { op: 'archive', thread_ids: ['1'] },
      createdAt: 1,
      attempts: 0,
      sent: false,
    });
    await store.applyChanges(page(3, { threads: [thread('1')] }));
    await store.resetSynced();
    const snap = await store.load();
    expect(snap.ops.map((o) => o.id)).toEqual(['a', 'b']);
    expect(snap.threads).toEqual([]);
    expect(snap.state).toBe(0);
    await store.clear();
    expect((await store.load()).ops).toEqual([]);
  });

  it('replaces drafts but keeps those with unsent edits', async () => {
    const d = (id: string) => ({
      id,
      identity_id: 'i',
      in_reply_to: null,
      to: [],
      cc: [],
      bcc: [],
      subject: id,
      body_html: '',
      attachments: [],
      body_text: '',
    });
    await store.putDraft(d('local'));
    await store.putDraft(d('old'));
    await store.replaceDrafts([d('server')], new Set(['local']));
    expect((await store.load()).drafts.map((x) => x.id).sort()).toEqual(['local', 'server']);
  });
});
