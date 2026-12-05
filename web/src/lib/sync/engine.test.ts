import { describe, expect, it, vi } from 'vitest';
import { SyncEngine, type Socket, type SyncApi } from './engine';
import { ApiException } from '../api/client';
import { MemoryStore } from '../store/memory';
import type { ChangesResponse } from '../proto/ChangesResponse';
import { page, thread } from '../testing/fixtures';

class FakeSocket implements Socket {
  sent: string[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onclose: ((e: { code: number }) => void) | null = null;
  onerror: (() => void) | null = null;
  send(d: string) {
    this.sent.push(d);
  }
  close() {}
  emit(ev: object) {
    this.onmessage?.({ data: JSON.stringify(ev) });
  }
}

function setup(responses: (since: number) => ChangesResponse | ApiException) {
  const sockets: FakeSocket[] = [];
  const timers: { fn: () => void; ms: number }[] = [];
  const calls: number[] = [];
  const api: SyncApi = {
    get: vi.fn(async (path: string) => {
      const since = Number(/since=(\d+)/.exec(path)![1]);
      calls.push(since);
      const r = responses(since);
      if (r instanceof ApiException) throw r;
      return r as never;
    }),
    accessToken: async () => 'tok',
    url: (p) => `http://x/api/v1${p}`,
  };
  const pages: ChangesResponse[] = [];
  const onReset = vi.fn();
  const onRevoked = vi.fn();
  const store = new MemoryStore();
  const engine = new SyncEngine({
    api,
    store,
    onPage: (p) => pages.push(p),
    onReset,
    onRevoked,
    createSocket: () => {
      const s = new FakeSocket();
      sockets.push(s);
      return s;
    },
    setTimer: (fn, ms) => {
      timers.push({ fn, ms });
      return timers.length;
    },
    clearTimer: () => {},
  });
  return { engine, sockets, timers, calls, pages, onReset, onRevoked, store, api };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('SyncEngine', () => {
  it('pulls pages until has_more is false and persists the state', async () => {
    const { engine, calls, pages, store } = setup((since) =>
      since === 0 ? page(5, { threads: [thread('1')] }, true) : page(9, { threads: [thread('2')] }),
    );
    await engine.syncNow();
    expect(calls).toEqual([0, 5]);
    expect(pages).toHaveLength(2);
    expect((await store.load()).state).toBe(9);
    expect(engine.state).toBe(9);
    engine.stop();
  });

  it('authenticates the socket and syncs when a newer state arrives', async () => {
    const { engine, sockets, calls } = setup((since) => page(since + 1));
    engine.start(3);
    await tick();
    sockets[0]!.onopen!();
    await tick();
    expect(JSON.parse(sockets[0]!.sent[0]!)).toEqual({ token: 'tok' });
    calls.length = 0;
    sockets[0]!.emit({ t: 'state', state: 10 });
    await tick();
    expect(calls).toEqual([4]);
    // Same state as ours: nothing to fetch.
    calls.length = 0;
    sockets[0]!.emit({ t: 'state', state: engine.state });
    await tick();
    expect(calls).toEqual([]);
    engine.stop();
  });

  it('starts over on 410 without losing queued ops', async () => {
    let first = true;
    const { engine, onReset, calls, store } = setup((since) => {
      if (since === 40 && first) {
        first = false;
        return new ApiException(410, 'resync_required', 'old');
      }
      return page(50, { threads: [thread('1')] });
    });
    await store.putOp({
      id: 'op',
      op: { op: 'pin', thread_ids: ['1'], pinned: true },
      createdAt: 1,
      attempts: 0,
      sent: false,
    });
    engine.state = 40;
    await engine.syncNow();
    expect(onReset).toHaveBeenCalledTimes(1);
    expect(calls).toEqual([40, 0]);
    expect((await store.load()).ops).toHaveLength(1);
    engine.stop();
  });

  it('retries with backoff when the server is unreachable', async () => {
    let fail = true;
    const { engine, timers, calls } = setup((since) =>
      fail ? new ApiException(0, 'network', 'down') : page(since + 1),
    );
    engine.start(0);
    await tick();
    await tick();
    expect(timers.at(-1)!.ms).toBe(1000);
    await engine.syncNow();
    expect(timers.at(-1)!.ms).toBe(2000);
    fail = false;
    timers.at(-1)!.fn();
    await tick();
    expect(calls.length).toBe(3);
    engine.stop();
  });

  it('reconnects after a normal socket close and reports revocation after repeated 4401', async () => {
    const { engine, sockets, timers, onRevoked } = setup((since) => page(since));
    engine.start(1);
    await tick();
    sockets[0]!.onclose!({ code: 1006 });
    expect(timers.at(-1)!.ms).toBe(1000);
    timers.at(-1)!.fn();
    expect(sockets).toHaveLength(2);
    sockets[1]!.onclose!({ code: 4401 });
    await tick();
    timers.at(-1)!.fn();
    expect(sockets).toHaveLength(3);
    sockets[2]!.onclose!({ code: 4401 });
    await tick();
    expect(onRevoked).toHaveBeenCalledTimes(1);
    engine.stop();
  });
});
