import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { settings } from '../settings.svelte';
import { describe as describeWarning, forgottenAttachment, preSend } from './presend';

const none: { content_id: string | null }[] = [];
const inline = [{ content_id: 'cid1' }];
const file = [{ content_id: null }];

describe('forgotten attachment', () => {
  it.each([
    '<p>Please see the attached report.</p>',
    '<p>I have enclosed the contract.</p>',
    '<p>Attachments below.</p>',
    '<p>Segue em anexo o relatório.</p>',
    '<p>Segue anexo o documento.</p>',
    '<p>Anexei a fatura.</p>',
    '<p>Os ficheiros em anexo estão corretos.</p>',
    '<p>Em Anexo vai o ficheiro</p>',
  ])('flags %s', (html) => {
    expect(forgottenAttachment(html, none)).toBe(true);
  });

  it.each([
    '<p>Thanks, talk soon.</p>',
    '<p>I am unattached to the outcome.</p>',
    '<p>Sem novidades.</p>',
  ])('leaves %s alone', (html) => {
    expect(forgottenAttachment(html, none)).toBe(false);
  });

  it('stays quiet when a file is attached, but inline images do not count', () => {
    const html = '<p>See attached.</p>';
    expect(forgottenAttachment(html, file)).toBe(false);
    expect(forgottenAttachment(html, inline)).toBe(true);
  });

  it('ignores the word inside quoted replies', () => {
    const html = '<p>Thanks!</p><blockquote><p>I attached the file</p></blockquote>';
    expect(forgottenAttachment(html, none)).toBe(false);
  });
});

describe('describe', () => {
  it('lets only recipient warnings be trusted', () => {
    const typo = describeWarning({
      kind: 'recipient_typo',
      recipient: 'jhon@x.test',
      other: 'john@x.test',
      count: null,
    });
    expect(typo.text).toContain('john@x.test');
    expect(typo.trust).toBe('jhon@x.test');
    const acct = describeWarning({
      kind: 'account_usual_other',
      recipient: 'a@x',
      other: 'me@y',
      count: null,
    });
    expect(acct.trust).toBeUndefined();
    expect(
      describeWarning({ kind: 'recipient_reply_all', recipient: null, other: null, count: 12 })
        .text,
    ).toContain('12');
  });
});

describe('preSend', () => {
  const input = {
    editorHtml: '<p>Hello</p>',
    attachments: none,
    identityId: 'i1',
    kind: 'new' as const,
    source: null,
    to: ['a@x.test'],
    cc: [],
    bcc: [],
  };
  afterEach(() => {
    vi.restoreAllMocks();
    settings.set('presendAccount', true);
    settings.set('presendRecipient', true);
    settings.set('presendAttachment', true);
  });

  it('lists the local and the server findings together', async () => {
    vi.spyOn(api, 'post').mockResolvedValue({
      warnings: [{ kind: 'recipient_reply_all', recipient: null, other: null, count: 11 }],
    });
    const f = await preSend({ ...input, editorHtml: '<p>see attached</p>' });
    expect(f.map((x) => x.id)).toEqual(['attachment', 'reply-all']);
  });

  it('sends without the server checks when the endpoint fails', async () => {
    vi.spyOn(api, 'post').mockRejectedValue(new Error('offline'));
    expect(await preSend(input)).toEqual([]);
  });

  it('does not wait longer than the timeout for the server', async () => {
    vi.useFakeTimers();
    vi.spyOn(api, 'post').mockImplementation(
      (_p, _b, signal) =>
        new Promise((_, reject) =>
          signal?.addEventListener('abort', () => reject(new Error('aborted'))),
        ),
    );
    const p = preSend(input);
    await vi.advanceTimersByTimeAsync(800);
    expect(await p).toEqual([]);
    vi.useRealTimers();
  });

  it('skips what is switched off', async () => {
    const post = vi.spyOn(api, 'post').mockResolvedValue({ warnings: [] });
    settings.set('presendAttachment', false);
    settings.set('presendAccount', false);
    settings.set('presendRecipient', false);
    expect(await preSend({ ...input, editorHtml: '<p>see attached</p>' })).toEqual([]);
    expect(post).not.toHaveBeenCalled();
    settings.set('presendAccount', true);
    await preSend(input);
    expect(post.mock.calls[0]![1]).toMatchObject({ check_account: true, check_recipients: false });
  });
});
