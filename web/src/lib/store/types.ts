import type { Account } from '../proto/Account';
import type { ChangesResponse } from '../proto/ChangesResponse';
import type { Draft } from '../proto/Draft';
import type { Identity } from '../proto/Identity';
import type { Mailbox } from '../proto/Mailbox';
import type { Message } from '../proto/Message';
import type { MessageBody } from '../proto/MessageBody';
import type { Op } from '../proto/Op';
import type { OpId } from '../proto/OpId';
import type { ThreadSummary } from '../proto/ThreadSummary';

/** An op waiting to be sent, persisted so it survives reloads and offline periods. */
export interface QueuedOp {
  id: OpId;
  op: Op;
  /** Epoch ms when the user did it. */
  createdAt: number;
  /** Number of failed delivery attempts. */
  attempts: number;
  /** True once the server accepted it (`applied`/`pending`) but the changes feed has not caught up. */
  sent: boolean;
}

/** Everything the UI needs at start-up, read from the store in one go. */
export interface Snapshot {
  state: number;
  accounts: Account[];
  identities: Identity[];
  mailboxes: Mailbox[];
  threads: ThreadSummary[];
  drafts: Draft[];
  ops: QueuedOp[];
}

/**
 * Persistent client cache. The web build uses IndexedDB; the Windows app can provide a
 * SQLite-backed implementation through Tauri commands behind this same interface.
 */
export interface Store {
  load(): Promise<Snapshot>;
  /** Applies one page of `/changes` and the new state atomically. */
  applyChanges(c: ChangesResponse): Promise<void>;
  messagesOf(threadId: string): Promise<Message[]>;
  putThreads(threads: ThreadSummary[]): Promise<void>;
  /** Replaces all drafts with the server's list, keeping the ones in `keep`. */
  replaceDrafts(drafts: Draft[], keep?: Set<string>): Promise<void>;
  putDraft(draft: Draft): Promise<void>;
  deleteDraft(id: string): Promise<void>;
  putOp(op: QueuedOp): Promise<void>;
  deleteOps(ids: string[]): Promise<void>;
  listOps(): Promise<QueuedOp[]>;
  getMeta<T>(key: string): Promise<T | undefined>;
  setMeta(key: string, value: unknown): Promise<void>;
  /** Forgets synced mail and the state but keeps drafts and queued ops (after `410 resync_required`). */
  resetSynced(): Promise<void>;
  /** Forgets everything (sign-out). */
  clear(): Promise<void>;
  /** Cached message bodies, for stores that keep them (the Windows app, for offline reading). */
  getBody?(messageId: string): Promise<MessageBody | undefined>;
  putBody?(body: MessageBody): Promise<void>;
}
