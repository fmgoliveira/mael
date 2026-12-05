import { describe, expect, it } from 'vitest';
import { SequenceMatcher, displaySpec, normalizeStep, parseSpec, tokenOf } from './parser';

const k = (
  key: string,
  mods: Partial<Record<'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey', boolean>> = {},
) => tokenOf({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });

describe('tokenOf', () => {
  it('lower-cases letters and keeps Shift only where it means something', () => {
    expect(k('E', { shiftKey: true })).toBe('Shift+e');
    expect(k('e')).toBe('e');
    expect(k('#', { shiftKey: true })).toBe('#');
    expect(k('?', { shiftKey: true })).toBe('?');
    expect(k('Enter', { shiftKey: true })).toBe('Shift+Enter');
  });
  it('treats ⌘ and Ctrl alike and ignores bare modifiers', () => {
    expect(k('k', { metaKey: true })).toBe('Ctrl+k');
    expect(k('k', { ctrlKey: true })).toBe('Ctrl+k');
    expect(k('D', { ctrlKey: true, shiftKey: true })).toBe('Ctrl+Shift+d');
    expect(k('Shift', { shiftKey: true })).toBeNull();
  });
});

describe('specs', () => {
  it('normalises', () => {
    expect(normalizeStep('ctrl+K')).toBe('Ctrl+k');
    expect(normalizeStep('shift+ctrl+d')).toBe('Ctrl+Shift+d');
    expect(parseSpec('G  I')).toEqual(['g', 'i']);
    expect(normalizeStep('Esc')).toBe('Escape');
  });
  it('draws key caps', () => {
    expect(displaySpec('g i')).toEqual(['G', 'I']);
    expect(displaySpec('Shift+e')).toEqual(['Shift', 'E']);
    expect(displaySpec('Escape')).toEqual(['Esc']);
  });
});

describe('SequenceMatcher', () => {
  const m = () =>
    new SequenceMatcher([
      { specs: ['e'], value: 'done' },
      { specs: ['g i'], value: 'inbox' },
      { specs: ['g d'], value: 'drafts' },
      { specs: ['Shift+e', 'x'], value: 'undone' },
    ]);

  it('matches single keys and alternatives', () => {
    const s = m();
    expect(s.feed('e', 0)).toEqual({ kind: 'match', value: 'done' });
    expect(s.feed('x', 10)).toEqual({ kind: 'match', value: 'undone' });
    expect(s.feed('z', 20)).toEqual({ kind: 'none' });
  });
  it('matches sequences and reports the pending prefix', () => {
    const s = m();
    expect(s.feed('g', 0)).toEqual({ kind: 'pending', prefix: ['g'] });
    expect(s.feed('d', 100)).toEqual({ kind: 'match', value: 'drafts' });
  });
  it('abandons a stale sequence', () => {
    const s = m();
    s.feed('g', 0);
    expect(s.feed('i', 5000)).toEqual({ kind: 'none' });
  });
  it('restarts when the next key cannot continue', () => {
    const s = m();
    s.feed('g', 0);
    expect(s.feed('e', 100)).toEqual({ kind: 'match', value: 'done' });
  });
  it('reset clears the prefix', () => {
    const s = m();
    s.feed('g', 0);
    s.reset();
    expect(s.pending).toEqual([]);
  });
});
