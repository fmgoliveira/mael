import type { ChangesResponse } from '../proto/ChangesResponse';
import type { Draft } from '../proto/Draft';
import type { Message } from '../proto/Message';
import type { ThreadSummary } from '../proto/ThreadSummary';
import { isDesktop, serverBase } from '../platform';
import type { QueuedOp, Snapshot, Store } from './types';

const DB_VERSION = 1;
const STORES = [
  'meta',
  'accounts',
  'identities',
  'mailboxes',
  'threads',
  'messages',
  'drafts',
  'ops',
] as const;
type StoreName = (typeof STORES)[number];

function req<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

function done(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error ?? new Error('transaction aborted'));
  });
}

/** IndexedDB implementation of [`Store`], hand-rolled to avoid a dependency. */
export class IdbStore implements Store {
  private constructor(private readonly db: IDBDatabase) {}

  /** Opens (and creates) the database. `name` is per user so accounts never mix. */
  static open(name = 'mael'): Promise<IdbStore> {
    return new Promise((resolve, reject) => {
      const open = indexedDB.open(name, DB_VERSION);
      open.onupgradeneeded = () => {
        const db = open.result;
        db.createObjectStore('meta');
        for (const s of [
          'accounts',
          'identities',
          'mailboxes',
          'threads',
          'drafts',
          'ops',
        ] as const) {
          db.createObjectStore(s, { keyPath: 'id' });
        }
        const messages = db.createObjectStore('messages', { keyPath: 'id' });
        messages.createIndex('thread_id', 'thread_id');
      };
      open.onsuccess = () => {
        const db = open.result;
        // A newer tab upgraded the schema: close so it is not blocked.
        db.onversionchange = () => db.close();
        resolve(new IdbStore(db));
      };
      open.onerror = () => reject(open.error);
    });
  }

  close(): void {
    this.db.close();
  }

  private tx(names: StoreName | StoreName[], mode: IDBTransactionMode = 'readonly') {
    return this.db.transaction(names, mode);
  }

  async load(): Promise<Snapshot> {
    const tx = this.tx([...STORES]);
    const all = <T>(s: StoreName) => req<T[]>(tx.objectStore(s).getAll());
    const [accounts, identities, mailboxes, threads, drafts, ops, state] = await Promise.all([
      all<Snapshot['accounts'][number]>('accounts'),
      all<Snapshot['identities'][number]>('identities'),
      all<Snapshot['mailboxes'][number]>('mailboxes'),
      all<ThreadSummary>('threads'),
      all<Draft & { id: string }>('drafts'),
      all<QueuedOp>('ops'),
      req<number | undefined>(tx.objectStore('meta').get('state')),
    ]);
    ops.sort((a, b) => a.createdAt - b.createdAt);
    return { state: state ?? 0, accounts, identities, mailboxes, threads, drafts, ops };
  }

  async applyChanges(c: ChangesResponse): Promise<void> {
    const tx = this.tx([...STORES], 'readwrite');
    const put = (s: StoreName, rows: object[]) => {
      const os = tx.objectStore(s);
      for (const r of rows) os.put(r);
    };
    const del = (s: StoreName, ids: string[]) => {
      const os = tx.objectStore(s);
      for (const id of ids) os.delete(id);
    };
    put('accounts', c.upserts.accounts);
    put('identities', c.upserts.identities);
    put('mailboxes', c.upserts.mailboxes);
    put('threads', c.upserts.threads);
    put('messages', c.upserts.messages);
    del('accounts', c.deletes.accounts);
    del('identities', c.deletes.identities);
    del('mailboxes', c.deletes.mailboxes);
    del('threads', c.deletes.threads);
    del('messages', c.deletes.messages);
    tx.objectStore('meta').put(c.state, 'state');
    await done(tx);
  }

  async messagesOf(threadId: string): Promise<Message[]> {
    const tx = this.tx('messages');
    const rows = await req<Message[]>(
      tx.objectStore('messages').index('thread_id').getAll(threadId),
    );
    return rows.sort((a, b) => a.headers.date - b.headers.date);
  }

  async putThreads(threads: ThreadSummary[]): Promise<void> {
    const tx = this.tx('threads', 'readwrite');
    for (const t of threads) tx.objectStore('threads').put(t);
    await done(tx);
  }

  async replaceDrafts(drafts: Draft[], keep = new Set<string>()): Promise<void> {
    const tx = this.tx('drafts', 'readwrite');
    const os = tx.objectStore('drafts');
    const existing = await req<string[]>(os.getAllKeys() as IDBRequest<string[]>);
    for (const id of existing) if (!keep.has(id)) os.delete(id);
    for (const d of drafts) if (!keep.has(d.id)) os.put(d);
    await done(tx);
  }

  async putDraft(d: Draft): Promise<void> {
    const tx = this.tx('drafts', 'readwrite');
    tx.objectStore('drafts').put(d);
    await done(tx);
  }

  async deleteDraft(id: string): Promise<void> {
    const tx = this.tx('drafts', 'readwrite');
    tx.objectStore('drafts').delete(id);
    await done(tx);
  }

  async putOp(op: QueuedOp): Promise<void> {
    const tx = this.tx('ops', 'readwrite');
    tx.objectStore('ops').put(op);
    await done(tx);
  }

  async deleteOps(ids: string[]): Promise<void> {
    if (!ids.length) return;
    const tx = this.tx('ops', 'readwrite');
    for (const id of ids) tx.objectStore('ops').delete(id);
    await done(tx);
  }

  async listOps(): Promise<QueuedOp[]> {
    const tx = this.tx('ops');
    const ops = await req<QueuedOp[]>(tx.objectStore('ops').getAll());
    return ops.sort((a, b) => a.createdAt - b.createdAt);
  }

  async getMeta<T>(key: string): Promise<T | undefined> {
    return req<T | undefined>(this.tx('meta').objectStore('meta').get(key));
  }

  async setMeta(key: string, value: unknown): Promise<void> {
    const tx = this.tx('meta', 'readwrite');
    tx.objectStore('meta').put(value, key);
    await done(tx);
  }

  async resetSynced(): Promise<void> {
    const tx = this.tx([...STORES], 'readwrite');
    for (const s of ['accounts', 'identities', 'mailboxes', 'threads', 'messages'] as const)
      tx.objectStore(s).clear();
    tx.objectStore('meta').delete('state');
    await done(tx);
  }

  async clear(): Promise<void> {
    const tx = this.tx([...STORES], 'readwrite');
    for (const s of STORES) tx.objectStore(s).clear();
    await done(tx);
  }
}

/** Opens IndexedDB, or a memory store when the browser refuses (private mode, no storage). */
export async function openStore(name?: string): Promise<Store> {
  if (isDesktop()) {
    // The Windows app keeps its cache in SQLite on the Rust side; fall back to IndexedDB if that fails.
    try {
      const { TauriStore } = await import('./tauri');
      return await TauriStore.open(serverBase() || 'default');
    } catch {
      /* fall through */
    }
  }
  try {
    return await IdbStore.open(name);
  } catch {
    const { MemoryStore } = await import('./memory');
    return new MemoryStore();
  }
}
