import { describe, expect, it } from 'vitest';
import { mentionMatch } from './mention';

describe('mentionMatch', () => {
  it('finds a word that starts with @', () => {
    expect(mentionMatch('hello @an')).toEqual({ query: 'an', length: 3 });
    expect(mentionMatch('@')).toEqual({ query: '', length: 1 });
    expect(mentionMatch('(@ann')).toEqual({ query: 'ann', length: 4 });
  });
  it('ignores addresses and finished words', () => {
    expect(mentionMatch('mail ann@x.com')).toBeNull();
    expect(mentionMatch('hi @ann ')).toBeNull();
    expect(mentionMatch('no at here')).toBeNull();
  });
});
