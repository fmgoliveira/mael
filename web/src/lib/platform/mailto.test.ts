import { describe, expect, it } from 'vitest';
import { parseMailto } from './mailto';

describe('parseMailto', () => {
  it('reads a plain address', () => {
    expect(parseMailto('mailto:ana@example.com')).toEqual({ kind: 'new', to: 'ana@example.com' });
  });
  it('reads every field and decodes them', () => {
    expect(
      parseMailto(
        'mailto:a@x.io,b@x.io?cc=c%40x.io&bcc=d@x.io&subject=Hello%20there&body=Hi%0D%0Abye+now',
      ),
    ).toEqual({
      kind: 'new',
      to: 'a@x.io, b@x.io',
      cc: 'c@x.io',
      bcc: 'd@x.io',
      subject: 'Hello there',
      body: 'Hi\nbye now',
    });
  });
  it('accepts an address only in to=', () => {
    expect(parseMailto('mailto:?to=a@x.io&subject=s')).toEqual({
      kind: 'new',
      to: 'a@x.io',
      subject: 's',
    });
  });
  it('opens an empty composer for a bare mailto:', () => {
    expect(parseMailto('mailto:')).toEqual({ kind: 'new' });
  });
  it('drops invalid addresses and strips line breaks from the subject', () => {
    const r = parseMailto('mailto:not-an-address,ok@x.io?subject=a%0D%0ABcc:%20evil@x.io');
    expect(r?.to).toBe('ok@x.io');
    expect(r?.subject).toBe('a Bcc: evil@x.io');
  });
  it('ignores other schemes', () => {
    expect(parseMailto('https://x.io')).toBeNull();
    expect(parseMailto('javascript:alert(1)')).toBeNull();
  });
});
