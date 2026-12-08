import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TauriStore } from './tauri';

type Call = { cmd: string; args?: Record<string, unknown> };
let calls: Call[];
let answers: Record<string, unknown>;

beforeEach(() => {
  calls = [];
  answers = {};
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
    invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
      calls.push({ cmd, args });
      return answers[cmd];
    }),
    transformCallback: () => 1,
  };
});
afterEach(() => delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__);

describe('TauriStore', () => {
  it('opens the cache of its server first', async () => {
    await TauriStore.open('https://mail.example.com');
    expect(calls[0]).toEqual({ cmd: 'cache_open', args: { scope: 'https://mail.example.com' } });
  });

  it('parses the JSON text the Rust side returns', async () => {
    const s = await TauriStore.open('x');
    answers.cache_load = JSON.stringify({ state: 4, accounts: [], threads: [{ id: 't' }] });
    expect((await s.load()).state).toBe(4);
    answers.cache_messages_of = '[{"id":"m1"}]';
    expect(await s.messagesOf('t')).toEqual([{ id: 'm1' }]);
    expect(calls.at(-1)).toEqual({ cmd: 'cache_messages_of', args: { threadId: 't' } });
    answers.cache_list_ops = '[]';
    expect(await s.listOps()).toEqual([]);
  });

  it('maps a missing meta value or body to undefined', async () => {
    const s = await TauriStore.open('x');
    answers.cache_get_meta = null;
    expect(await s.getMeta('k')).toBeUndefined();
    answers.cache_get_meta = '{"a":1}';
    expect(await s.getMeta('k')).toEqual({ a: 1 });
    answers.cache_get_body = null;
    expect(await s.getBody('m')).toBeUndefined();
    answers.cache_get_body = '{"message_id":"m","html":null,"text":"t"}';
    expect((await s.getBody('m'))?.text).toBe('t');
  });

  it('sends keep sets as arrays and skips empty op deletes', async () => {
    const s = await TauriStore.open('x');
    await s.replaceDrafts([], new Set(['d1']));
    expect(calls.at(-1)).toEqual({
      cmd: 'cache_replace_drafts',
      args: { drafts: [], keep: ['d1'] },
    });
    const n = calls.length;
    await s.deleteOps([]);
    expect(calls.length).toBe(n);
    await s.putBody({
      message_id: 'm',
      html: null,
      text: 'x',
      attachments: [],
      unsubscribe: null,
      invite: null,
    });
    expect(calls.at(-1)?.cmd).toBe('cache_put_body');
    expect(calls.at(-1)?.args?.messageId).toBe('m');
  });
});
