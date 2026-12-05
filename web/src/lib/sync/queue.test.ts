import { describe, expect, it, vi } from 'vitest';
import { OpQueue } from './queue';
import { ApiException } from '../api/client';
import { MemoryStore } from '../store/memory';
import type { OpsRequest } from '../proto/OpsRequest';
import type { OpsResponse } from '../proto/OpsResponse';

function setup(handler: (req: OpsRequest) => OpsResponse | ApiException) {
  const store = new MemoryStore();
  const timers: { fn: () => void; ms: number }[] = [];
  const sent: OpsRequest[] = [];
  const onFailed = vi.fn();
  const catchUp = vi.fn(async () => {});
  const changes: number[] = [];
  let n = 0;
  const q = new OpQueue({
    api: {
      post: vi.fn(async (_p: string, body: unknown) => {
        sent.push(body as OpsRequest);
        const r = handler(body as OpsRequest);
        if (r instanceof ApiException) throw r;
        return r as never;
      }),
    },
    store,
    onChange: (ops) => changes.push(ops.length),
    onFailed,
    catchUp,
    setTimer: (fn, ms) => {
      timers.push({ fn, ms });
      return timers.length;
    },
    clearTimer: () => {},
    newId: () => `op${++n}`,
    now: () => 1000,
  });
  return { q, store, timers, sent, onFailed, catchUp, changes };
}

const ok = (req: OpsRequest): OpsResponse => ({
  results: req.ops.map((o) => ({ id: o.id, status: 'applied' })),
});

describe('OpQueue', () => {
  it('persists, batches in order and removes ops once the changes feed caught up', async () => {
    const { q, store, sent, catchUp } = setup(ok);
    await q.enqueue({ op: 'archive', thread_ids: ['1'] });
    await q.enqueue({ op: 'pin', thread_ids: ['2'], pinned: true });
    expect(q.pendingOps()).toHaveLength(2);
    expect(await store.listOps()).toHaveLength(2);
    await q.flush();
    expect(sent).toHaveLength(1);
    expect(sent[0]!.ops.map((o) => o.op)).toEqual(['archive', 'pin']);
    expect(sent[0]!.ops[0]!.id).toBe('op1');
    expect(catchUp).toHaveBeenCalled();
    expect(q.pendingOps()).toEqual([]);
    expect(await store.listOps()).toEqual([]);
  });

  it('keeps the op overlaid while sent but not yet caught up', async () => {
    const { q, store } = setup(ok);
    let during = -1;
    (q as unknown as { o: { catchUp: () => Promise<void> } }).o.catchUp = async () => {
      during = q.pendingOps().length;
      expect((await store.listOps())[0]!.sent).toBe(true);
    };
    await q.enqueue({ op: 'archive', thread_ids: ['1'] });
    await q.flush();
    expect(during).toBe(1);
  });

  it('retries with growing backoff when offline and keeps the ops', async () => {
    let down = true;
    const { q, timers, store, sent } = setup((req) =>
      down ? new ApiException(0, 'network', 'x') : ok(req),
    );
    await q.enqueue({ op: 'archive', thread_ids: ['1'] });
    await q.flush();
    expect(q.isOffline).toBe(true);
    expect(timers.at(-1)!.ms).toBe(1000);
    await q.flush();
    expect(timers.at(-1)!.ms).toBe(2000);
    expect((await store.listOps())[0]!.attempts).toBe(2);
    down = false;
    await q.flush();
    expect(sent.at(-1)!.ops[0]!.id).toBe('op1');
    expect(q.pendingOps()).toEqual([]);
    expect(q.isOffline).toBe(false);
  });

  it('reverts failed ops and tells the user', async () => {
    const { q, onFailed } = setup((req) => ({
      results: req.ops.map((o, i) =>
        i === 0
          ? { id: o.id, status: 'failed' as const, reason: 'no such folder' }
          : { id: o.id, status: 'applied' as const },
      ),
    }));
    await q.enqueue({ op: 'move', thread_ids: ['1'], mailbox_id: 'x' });
    await q.enqueue({ op: 'pin', thread_ids: ['2'], pinned: true });
    await q.flush();
    expect(onFailed).toHaveBeenCalledTimes(1);
    expect(onFailed.mock.calls[0]![1]).toBe('no such folder');
    expect(q.pendingOps()).toEqual([]);
  });

  it('drops a batch the server rejects outright', async () => {
    const { q, onFailed } = setup(() => new ApiException(400, 'bad_request', 'bad op'));
    await q.enqueue({ op: 'archive', thread_ids: ['1'] });
    await q.flush();
    expect(onFailed).toHaveBeenCalledWith(expect.anything(), 'bad op');
    expect(q.pendingOps()).toEqual([]);
  });

  it('cancel removes an unsent op, and sends nothing', async () => {
    const { q, sent } = setup(ok);
    const a = await q.enqueue({ op: 'archive', thread_ids: ['1'] });
    expect(await q.cancel(a.id)).toBe(true);
    await q.flush();
    expect(sent).toEqual([]);
  });

  it('resumes ops persisted by an earlier session', async () => {
    const { q, store, timers } = setup(ok);
    await store.putOp({
      id: 'old',
      op: { op: 'archive', thread_ids: ['1'] },
      createdAt: 1,
      attempts: 3,
      sent: false,
    });
    await q.init();
    expect(q.pendingOps()).toHaveLength(1);
    expect(timers.at(-1)!.ms).toBe(0);
  });
});
