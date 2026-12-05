import type { ChangesResponse } from '../proto/ChangesResponse';
import type { Draft } from '../proto/Draft';
import type { Message } from '../proto/Message';
import type { ThreadSummary } from '../proto/ThreadSummary';
import type { QueuedOp, Snapshot, Store } from './types';

/** Volatile store: used in tests and as the fallback when IndexedDB is unavailable. */
export class MemoryStore implements Store {
  private state = 0;
  private accounts = new Map<string, Snapshot['accounts'][number]>();
  private identities = new Map<string, Snapshot['identities'][number]>();
  private mailboxes = new Map<string, Snapshot['mailboxes'][number]>();
  private threads = new Map<string, ThreadSummary>();
  private messages = new Map<string, Message>();
  private drafts = new Map<string, Draft>();
  private ops = new Map<string, QueuedOp>();
  private meta = new Map<string, unknown>();

  async load(): Promise<Snapshot> {
    return {
      state: this.state,
      accounts: [...this.accounts.values()],
      identities: [...this.identities.values()],
      mailboxes: [...this.mailboxes.values()],
      threads: [...this.threads.values()],
      drafts: [...this.drafts.values()],
      ops: await this.listOps(),
    };
  }
  async applyChanges(c: ChangesResponse): Promise<void> {
    for (const a of c.upserts.accounts) this.accounts.set(a.id, a);
    for (const a of c.upserts.identities) this.identities.set(a.id, a);
    for (const a of c.upserts.mailboxes) this.mailboxes.set(a.id, a);
    for (const a of c.upserts.threads) this.threads.set(a.id, a);
    for (const a of c.upserts.messages) this.messages.set(a.id, a);
    for (const id of c.deletes.accounts) this.accounts.delete(id);
    for (const id of c.deletes.identities) this.identities.delete(id);
    for (const id of c.deletes.mailboxes) this.mailboxes.delete(id);
    for (const id of c.deletes.threads) this.threads.delete(id);
    for (const id of c.deletes.messages) this.messages.delete(id);
    this.state = c.state;
  }
  async messagesOf(threadId: string): Promise<Message[]> {
    return [...this.messages.values()].filter((m) => m.thread_id === threadId);
  }
  async putThreads(threads: ThreadSummary[]): Promise<void> {
    for (const t of threads) this.threads.set(t.id, t);
  }
  async replaceDrafts(drafts: Draft[], keep = new Set<string>()): Promise<void> {
    for (const id of [...this.drafts.keys()]) if (!keep.has(id)) this.drafts.delete(id);
    for (const d of drafts) if (!keep.has(d.id)) this.drafts.set(d.id, d);
  }
  async putDraft(d: Draft): Promise<void> {
    this.drafts.set(d.id, d);
  }
  async deleteDraft(id: string): Promise<void> {
    this.drafts.delete(id);
  }
  async putOp(op: QueuedOp): Promise<void> {
    this.ops.set(op.id, op);
  }
  async deleteOps(ids: string[]): Promise<void> {
    for (const id of ids) this.ops.delete(id);
  }
  async listOps(): Promise<QueuedOp[]> {
    return [...this.ops.values()].sort((a, b) => a.createdAt - b.createdAt);
  }
  async getMeta<T>(key: string): Promise<T | undefined> {
    return this.meta.get(key) as T | undefined;
  }
  async setMeta(key: string, value: unknown): Promise<void> {
    this.meta.set(key, value);
  }
  async resetSynced(): Promise<void> {
    this.state = 0;
    for (const m of [this.accounts, this.identities, this.mailboxes, this.threads, this.messages])
      m.clear();
  }
  async clear(): Promise<void> {
    this.state = 0;
    for (const m of [
      this.accounts,
      this.identities,
      this.mailboxes,
      this.threads,
      this.messages,
      this.drafts,
      this.ops,
      this.meta,
    ])
      m.clear();
  }
}
