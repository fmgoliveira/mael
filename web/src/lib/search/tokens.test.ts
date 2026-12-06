import { describe, expect, it } from 'vitest';
import { addressPrefix, isOperator, joinQuery, splitQuery } from './tokens';

describe('search tokens', () => {
  it('recognises complete operators only', () => {
    expect(isOperator('from:ann@x.test')).toBe(true);
    expect(isOperator('-is:read')).toBe(true);
    expect(isOperator('subject:"q1 plan"')).toBe(true);
    expect(isOperator('from:')).toBe(false);
    expect(isOperator('budget')).toBe(false);
    expect(isOperator('colour:red')).toBe(false);
  });

  it('splits and joins a query', () => {
    const s = splitQuery('from:ann budget has:attachment "exact phrase" -is:read');
    expect(s.chips).toEqual(['from:ann', 'has:attachment', '-is:read']);
    expect(s.text).toBe('budget "exact phrase"');
    expect(joinQuery(s.chips, s.text)).toBe(
      'from:ann has:attachment -is:read budget "exact phrase"',
    );
    expect(splitQuery('')).toEqual({ chips: [], text: '' });
  });

  it('finds an address being typed', () => {
    expect(addressPrefix('from:an')).toEqual({ op: 'from', q: 'an', start: 0 });
    expect(addressPrefix('budget to:bo')).toEqual({ op: 'to', q: 'bo', start: 7 });
    expect(addressPrefix('from:')).toBeNull();
    expect(addressPrefix('subject:an')).toBeNull();
  });
});
