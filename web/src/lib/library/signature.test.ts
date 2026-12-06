import { describe, expect, it } from 'vitest';
import { assemble, extractSignature, signatureText, wrapSignature } from './signature';

describe('signature blocks', () => {
  it('wraps and extracts without touching the rest', () => {
    const own = '<p>Hello <b>there</b></p>';
    const sig = '<table><tr><td>Ann</td></tr></table>';
    const body = own + wrapSignature('s1', sig);
    const out = extractSignature(body);
    expect(out.id).toBe('s1');
    expect(out.html).toContain('<td>Ann</td>');
    expect(out.rest).toBe(own);
  });

  it('finds nothing in a body without a block', () => {
    expect(extractSignature('<p>x</p>')).toEqual({ id: null, html: '', rest: '<p>x</p>' });
    expect(wrapSignature('s1', '  ')).toBe('');
  });

  it('places the signature above or below the quote', () => {
    expect(assemble('A', 'S', 'Q', true)).toBe('ASQ');
    expect(assemble('A', 'S', 'Q', false)).toBe('AQS');
    expect(assemble('A', 'S', null, true)).toBe('AS');
  });

  it('adds the RFC 3676 delimiter only when asked', () => {
    const t = (h: string) => h.replace(/<[^>]+>/g, '');
    expect(signatureText('<p>Ann</p>', true, t)).toBe('-- \nAnn');
    expect(signatureText('<p>Ann</p>', false, t)).toBe('Ann');
    expect(signatureText('', true, t)).toBe('');
  });
});
