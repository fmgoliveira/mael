import { describe, expect, it } from 'vitest';
import { buildContacts, parseAddresses, suggest } from './contacts';
import { pickIdentity, prefixedSubject, quoteHtml, replyRecipients } from './recipients';
import { message, thread } from '../testing/fixtures';

const own = new Set(['me@example.com', 'alias@example.com']);
const m = (over: Partial<ReturnType<typeof message>['headers']> = {}) => {
  const base = message('m1', 't1');
  return { ...base, headers: { ...base.headers, ...over } };
};

describe('replyRecipients', () => {
  it('reply goes to Reply-To, else From', () => {
    expect(replyRecipients(m(), 'reply', own).to.map((a) => a.email)).toEqual(['ada@example.com']);
    const withReplyTo = m({ reply_to: [{ name: null, email: 'list@example.com' }] });
    expect(replyRecipients(withReplyTo, 'reply', own).to.map((a) => a.email)).toEqual([
      'list@example.com',
    ]);
  });

  it('reply all adds the other recipients, never yourself, never duplicates', () => {
    const msg = m({
      to: [
        { name: null, email: 'me@example.com' },
        { name: null, email: 'bob@example.com' },
      ],
      cc: [
        { name: null, email: 'Ada@example.com' },
        { name: null, email: 'carol@example.com' },
        { name: null, email: 'alias@example.com' },
      ],
    });
    const r = replyRecipients(msg, 'reply_all', own);
    expect(r.to.map((a) => a.email)).toEqual(['ada@example.com', 'bob@example.com']);
    expect(r.cc.map((a) => a.email)).toEqual(['carol@example.com']);
  });

  it('replying to your own message answers the people you wrote to', () => {
    const mine = m({
      from: [{ name: null, email: 'me@example.com' }],
      to: [{ name: null, email: 'bob@example.com' }],
    });
    expect(replyRecipients(mine, 'reply', own).to.map((a) => a.email)).toEqual(['bob@example.com']);
    expect(replyRecipients(mine, 'reply_all', own).to.map((a) => a.email)).toEqual([
      'bob@example.com',
    ]);
  });
});

describe('identity and subject', () => {
  const ids = [
    {
      id: 'i1',
      account_id: 'a1',
      name: 'Me',
      email: 'me@example.com',
      is_default: true,
      kind: 'primary' as const,
      signature_new: null,
      signature_reply: null,
      hidden: false,
    },
    {
      id: 'i2',
      account_id: 'a1',
      name: 'Me',
      email: 'alias@example.com',
      is_default: false,
      kind: 'primary' as const,
      signature_new: null,
      signature_reply: null,
      hidden: false,
    },
    {
      id: 'i3',
      account_id: 'a2',
      name: 'Me',
      email: 'me@work.example',
      is_default: true,
      kind: 'primary' as const,
      signature_new: null,
      signature_reply: null,
      hidden: false,
    },
  ];
  it('replies from the address the message was sent to', () => {
    expect(
      pickIdentity(ids, m({ to: [{ name: null, email: 'alias@example.com' }] }), 'a1')?.id,
    ).toBe('i2');
    expect(pickIdentity(ids, m(), 'a1')?.id).toBe('i1');
    expect(pickIdentity(ids, undefined, 'a2')?.id).toBe('i3');
  });
  it('prefixes subjects once', () => {
    expect(prefixedSubject('Lunch', 'reply')).toBe('Re: Lunch');
    expect(prefixedSubject('Re: Re: Lunch', 'reply')).toBe('Re: Lunch');
    expect(prefixedSubject('RE: Lunch', 'forward')).toBe('Fwd: Lunch');
    expect(prefixedSubject('Fwd: Lunch', 'forward')).toBe('Fwd: Lunch');
  });
});

describe('quoted history', () => {
  it('quotes a reply, dropping images and scripts', () => {
    const q = quoteHtml(m(), '<p>Hello</p><img src="x"><script>1</script>', null, 'reply');
    expect(q).toContain('<blockquote');
    expect(q).toContain('<p>Hello</p>');
    expect(q).not.toMatch(/<img|<script/);
    expect(q).toContain('Ada &lt;ada@example.com&gt;');
  });
  it('wraps a forward with the original headers and escapes text bodies', () => {
    const q = quoteHtml(m(), null, '<b>text</b>', 'forward');
    expect(q).toContain('Forwarded message');
    expect(q).toContain('&lt;b&gt;text&lt;/b&gt;');
    expect(q).toContain('Subject:');
  });
});

describe('contacts', () => {
  const book = buildContacts(
    [
      thread('1', {
        participants: [
          { name: 'Ada Lovelace', email: 'ada@x.com' },
          { name: null, email: 'me@example.com' },
        ],
        last_date: 100,
      }),
      thread('2', { participants: [{ name: null, email: 'ada@x.com' }], last_date: 300 }),
      thread('3', {
        participants: [{ name: 'Grace Hopper', email: 'grace@navy.mil' }],
        last_date: 200,
      }),
    ],
    new Set(['me@example.com']),
  );
  it('collects participants, merges by address and skips yourself', () => {
    expect(book).toHaveLength(2);
    expect(book.find((c) => c.email === 'ada@x.com')).toMatchObject({
      name: 'Ada Lovelace',
      count: 2,
      last: 300,
    });
  });
  it('suggests by name word or address, excluding chosen ones', () => {
    expect(suggest(book, 'love', new Set()).map((c) => c.email)).toEqual(['ada@x.com']);
    expect(suggest(book, 'gr', new Set()).map((c) => c.email)).toEqual(['grace@navy.mil']);
    expect(suggest(book, 'a', new Set(['ada@x.com'])).map((c) => c.email)).toEqual([
      'grace@navy.mil',
    ]);
    expect(suggest(book, '', new Set())).toEqual([]);
  });
  it('parses typed and pasted addresses', () => {
    expect(parseAddresses('Ada <ada@x.com>, "Grace H" <g@y.com>; plain@z.org, junk')).toEqual([
      { name: 'Ada', email: 'ada@x.com' },
      { name: 'Grace H', email: 'g@y.com' },
      { name: null, email: 'plain@z.org' },
    ]);
  });
});
