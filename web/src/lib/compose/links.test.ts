import { describe, expect, it } from 'vitest';
import { EXPIRY_DAYS, expiryLabel, linksBlock } from './links';
import { forgottenAttachment, preSend } from './presend';

const file = {
  id: 's1',
  filename: 'Q4 <report>.pdf',
  size: 84 * 1024 * 1024,
  url: 'https://mail.example.test/s/abc-_123',
  expires_at: Date.UTC(2027, 0, 8, 12),
};

describe('links block', () => {
  it('shows name, size, expiry and the whole address, escaped', () => {
    const html = linksBlock([file], 'en-GB');
    expect(html).toContain('Download link:');
    expect(html).toContain('<strong>Q4 &lt;report&gt;.pdf</strong>');
    expect(html).toContain('84.0 MB');
    expect(html).toContain('8 January 2027');
    expect(html).toContain(`<a href="${file.url}">${file.url}</a>`);
    expect(html).not.toContain('<report>');
  });

  it('is plural for several files and empty for none', () => {
    expect(linksBlock([file, { ...file, id: 's2' }], 'en-GB')).toContain('Download links:');
    expect(linksBlock([])).toBe('');
  });

  it('offers the expiries the server accepts', () => {
    expect([...EXPIRY_DAYS]).toEqual([1, 7, 14, 30]);
    expect(expiryLabel(1)).toBe('1 day');
    expect(expiryLabel(14)).toBe('14 days');
  });
});

describe('pre-send with links', () => {
  const base = {
    editorHtml: '<p>See attached.</p>',
    attachments: [],
    identityId: 'i1',
    kind: 'new' as const,
    source: null,
    to: [],
    cc: [],
    bcc: [],
  };
  it('does not call a message with links a forgotten attachment', async () => {
    expect(forgottenAttachment(base.editorHtml, [])).toBe(true);
    const f = await preSend({ ...base, linked: 1 });
    expect(f.map((x) => x.id)).not.toContain('attachment');
  });

  it('warns about a link that dies before a scheduled send', async () => {
    const f = await preSend({
      ...base,
      editorHtml: '<p>Hi</p>',
      linked: 1,
      expiring: [{ filename: 'a.pdf', expires_at: Date.UTC(2027, 0, 8) }],
    });
    expect(f).toHaveLength(1);
    expect(f[0]!.text).toContain('a.pdf');
    expect(f[0]!.text).toContain('before this message is sent');
  });
});
