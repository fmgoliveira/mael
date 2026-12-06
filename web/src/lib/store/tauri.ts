import { invoke } from '../platform/tauri';
import type { ChangesResponse } from '../proto/ChangesResponse';
import type { Draft } from '../proto/Draft';
import type { Message } from '../proto/Message';
import type { MessageBody } from '../proto/MessageBody';
import type { ThreadSummary } from '../proto/ThreadSummary';
import type { QueuedOp, Snapshot, Store } from './types';

/**
 * [`Store`] for the Windows app: every call goes to a Rust command that keeps the data in SQLite
 * (`desktop/cache`). Rows cross the bridge as JSON text, so nothing is re-encoded on the way.
 */
export class TauriStore implements Store {
  private constructor() {}

  /** Opens the cache for one server (a different server gets a different file). */
  static async open(scope: string): Promise<TauriStore> {
    await invoke('cache_open', { scope });
    return new TauriStore();
  }

  private json<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    return invoke<string>(cmd, args).then((s) => JSON.parse(s) as T);
  }

  load(): Promise<Snapshot> {
    return this.json<Snapshot>('cache_load');
  }
  applyChanges(c: ChangesResponse): Promise<void> {
    return invoke('cache_apply_changes', { changes: c });
  }
  messagesOf(threadId: string): Promise<Message[]> {
    return this.json<Message[]>('cache_messages_of', { threadId });
  }
  putThreads(threads: ThreadSummary[]): Promise<void> {
    return invoke('cache_put_threads', { threads });
  }
  replaceDrafts(drafts: Draft[], keep = new Set<string>()): Promise<void> {
    return invoke('cache_replace_drafts', { drafts, keep: [...keep] });
  }
  putDraft(draft: Draft): Promise<void> {
    return invoke('cache_put_draft', { draft });
  }
  deleteDraft(id: string): Promise<void> {
    return invoke('cache_delete_draft', { id });
  }
  putOp(op: QueuedOp): Promise<void> {
    return invoke('cache_put_op', { op });
  }
  deleteOps(ids: string[]): Promise<void> {
    return ids.length ? invoke('cache_delete_ops', { ids }) : Promise.resolve();
  }
  listOps(): Promise<QueuedOp[]> {
    return this.json<QueuedOp[]>('cache_list_ops');
  }
  async getMeta<T>(key: string): Promise<T | undefined> {
    const raw = await invoke<string | null>('cache_get_meta', { key });
    return raw === null ? undefined : (JSON.parse(raw) as T);
  }
  setMeta(key: string, value: unknown): Promise<void> {
    return invoke('cache_set_meta', { key, value });
  }
  resetSynced(): Promise<void> {
    return invoke('cache_reset_synced');
  }
  clear(): Promise<void> {
    return invoke('cache_clear');
  }
  async getBody(messageId: string): Promise<MessageBody | undefined> {
    const raw = await invoke<string | null>('cache_get_body', { messageId });
    return raw === null ? undefined : (JSON.parse(raw) as MessageBody);
  }
  putBody(body: MessageBody): Promise<void> {
    return invoke('cache_put_body', { messageId: body.message_id, body });
  }
}
