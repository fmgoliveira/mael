import { ApiException } from '../api/client';
import type { Op } from '../proto/Op';
import type { OpEnvelope } from '../proto/OpEnvelope';
import type { OpsRequest } from '../proto/OpsRequest';
import type { OpsResponse } from '../proto/OpsResponse';
import type { QueuedOp, Store } from '../store/types';

export interface QueueApi {
  post<T>(path: string, body?: unknown): Promise<T>;
}

export interface QueueOptions {
  api: QueueApi;
  store: Store;
  /** The queued list changed (enqueue, send, settle, failure). */
  onChange: (ops: QueuedOp[]) => void;
  /** An op was rejected for good; the owner reverts the UI (the overlay is already gone) and tells the user. */
  onFailed: (op: QueuedOp, reason: string) => void;
  /** After a successful send: pull changes so the overlay can be dropped. */
  catchUp: () => Promise<void>;
  /** Cross-tab lock so only one tab sends at a time. */
  withLock?: <T>(fn: () => Promise<T>) => Promise<T>;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (h: unknown) => void;
  newId?: () => string;
  now?: () => number;
  /** Delay before a flush after enqueue, to batch bursts (bulk actions). */
  debounceMs?: number;
}

const MAX_BATCH = 200;
const BACKOFF = [1000, 2000, 5000, 15000, 30000, 60000];

/**
 * Persistent queue of optimistic ops. Callers apply the effect locally first (the overlay), then
 * `enqueue`. The queue persists the op, sends batches, retries with backoff and reconciles results.
 */
export class OpQueue {
  /** In memory copy, oldest first; includes ops already sent but not yet settled. */
  ops: QueuedOp[] = [];
  private flushing: Promise<void> | null = null;
  private timer: unknown = null;
  private lastAt = 0;
  private offline = false;
  /** Ops in the request that is on the wire right now: too late to cancel. */
  private inflight = new Set<string>();
  private readonly setTimer: (fn: () => void, ms: number) => unknown;
  private readonly clearTimer: (h: unknown) => void;
  private readonly lock: <T>(fn: () => Promise<T>) => Promise<T>;

  constructor(private readonly o: QueueOptions) {
    this.setTimer = o.setTimer ?? ((fn, ms) => setTimeout(fn, ms));
    this.clearTimer = o.clearTimer ?? ((h) => clearTimeout(h as ReturnType<typeof setTimeout>));
    this.lock = o.withLock ?? ((fn) => fn());
  }

  /** Loads ops persisted by an earlier session or another tab and starts sending. */
  async init(): Promise<void> {
    await this.reload();
    if (this.ops.some((q) => !q.sent)) this.schedule(0);
  }

  /** Re-reads the persisted queue (another tab changed it). */
  async reload(): Promise<void> {
    this.ops = await this.o.store.listOps();
    this.o.onChange(this.ops);
  }

  /** Persists `op` and schedules sending. Returns the queued record (its id is the idempotency key). */
  async enqueue(op: Op): Promise<QueuedOp> {
    const now = (this.o.now ?? Date.now)();
    this.lastAt = Math.max(now, this.lastAt + 1);
    const q: QueuedOp = {
      id: (this.o.newId ?? (() => crypto.randomUUID()))(),
      op,
      createdAt: this.lastAt,
      attempts: 0,
      sent: false,
    };
    this.ops = [...this.ops, q];
    this.o.onChange(this.ops);
    await this.o.store.putOp(q);
    this.schedule(this.o.debounceMs ?? 30);
    return q;
  }

  /** Drops an op that has not been sent yet (undo before send). Returns false if it already left. */
  async cancel(id: string): Promise<boolean> {
    const q = this.ops.find((x) => x.id === id);
    if (!q || q.sent || this.inflight.has(id)) return false;
    this.ops = this.ops.filter((x) => x.id !== id);
    this.o.onChange(this.ops);
    await this.o.store.deleteOps([id]);
    return true;
  }

  /** Ops whose effect the UI must still overlay on the server's state. */
  pendingOps(): Op[] {
    return this.ops.map((q) => q.op);
  }

  flush(): Promise<void> {
    this.clearTimer(this.timer);
    this.timer = null;
    this.flushing ??= this.lock(() => this.sendAll()).finally(() => {
      this.flushing = null;
    });
    return this.flushing;
  }

  private schedule(ms: number): void {
    this.clearTimer(this.timer);
    this.timer = this.setTimer(() => void this.flush(), ms);
  }

  private async sendAll(): Promise<void> {
    for (;;) {
      // Read from the store: another tab may have sent or enqueued meanwhile.
      this.ops = await this.o.store.listOps();
      const batch = this.ops.filter((q) => !q.sent).slice(0, MAX_BATCH);
      if (!batch.length) {
        this.o.onChange(this.ops);
        return;
      }
      const body: OpsRequest = { ops: batch.map((q) => ({ id: q.id, ...q.op }) as OpEnvelope) };
      let res: OpsResponse;
      for (const q of batch) this.inflight.add(q.id);
      try {
        res = await this.o.api.post<OpsResponse>('/ops', body);
      } catch (e) {
        this.inflight.clear();
        if (e instanceof ApiException && !e.transient && e.status !== 401) {
          // The server refuses the batch itself (malformed, too large): drop it and tell the user.
          await this.fail(batch, e.message);
          continue;
        }
        for (const q of batch) {
          q.attempts++;
          await this.o.store.putOp(q);
        }
        this.offline = true;
        const wait = BACKOFF[Math.min(batch[0]!.attempts - 1, BACKOFF.length - 1)]!;
        this.schedule(wait);
        this.o.onChange(this.ops);
        return;
      }
      this.inflight.clear();
      this.offline = false;
      const sent: QueuedOp[] = [];
      const failed: [QueuedOp, string][] = [];
      const byId = new Map(batch.map((q) => [q.id, q]));
      for (const r of res.results) {
        const q = byId.get(r.id);
        if (!q) continue;
        byId.delete(r.id);
        if (r.status === 'failed') failed.push([q, r.reason]);
        else sent.push(q);
      }
      // Ops the server did not answer stay queued and go out again.
      for (const q of sent) {
        q.sent = true;
        await this.o.store.putOp(q);
      }
      for (const [q, reason] of failed) await this.fail([q], reason);
      this.ops = await this.o.store.listOps();
      this.o.onChange(this.ops);
      if (sent.length) {
        await this.o.catchUp();
        await this.settle(sent.map((q) => q.id));
      }
    }
  }

  private async fail(qs: QueuedOp[], reason: string): Promise<void> {
    await this.o.store.deleteOps(qs.map((q) => q.id));
    this.ops = this.ops.filter((x) => !qs.some((q) => q.id === x.id));
    this.o.onChange(this.ops);
    for (const q of qs) this.o.onFailed(q, reason);
  }

  /** The server's changes now include these ops: stop overlaying them. */
  private async settle(ids: string[]): Promise<void> {
    await this.o.store.deleteOps(ids);
    this.ops = this.ops.filter((q) => !ids.includes(q.id));
    this.o.onChange(this.ops);
  }

  /** Settles ops that were sent in an earlier session once the first sync has caught up. */
  async settleSent(): Promise<void> {
    const ids = this.ops.filter((q) => q.sent).map((q) => q.id);
    if (ids.length) await this.settle(ids);
  }

  /** True while the last send failed on the network. */
  get isOffline(): boolean {
    return this.offline;
  }

  /** Call when the browser comes back online. */
  retryNow(): void {
    if (this.ops.some((q) => !q.sent)) this.schedule(0);
  }
}
