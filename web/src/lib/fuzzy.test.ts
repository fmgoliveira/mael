import { describe, expect, it } from 'vitest';
import { fuzzyFilter, fuzzyScore } from './fuzzy';

describe('fuzzy', () => {
  it('matches subsequences case-insensitively and rejects others', () => {
    expect(fuzzyScore('arc', 'Archive')).not.toBeNull();
    expect(fuzzyScore('xyz', 'Archive')).toBeNull();
    expect(fuzzyScore('', 'anything')).toBe(0);
  });

  it('ranks prefix and word-start matches first', () => {
    const items = ['Spam folder', 'Mail archive', 'Archive', 'Project: Aurora'];
    expect(fuzzyFilter('arch', items, (x) => x)).toEqual(['Archive', 'Mail archive']);
    expect(fuzzyFilter('pa', items, (x) => x)[0]).toBe('Project: Aurora');
  });

  it('keeps order for an empty query', () => {
    expect(fuzzyFilter(' ', ['b', 'a'], (x) => x)).toEqual(['b', 'a']);
  });
});
