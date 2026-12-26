import { describe, expect, it } from 'vitest';
import { noteChanged, notePreview } from './notes';

describe('notePreview', () => {
  it('uses the first non-empty line', () => {
    expect(notePreview('\n  call back Monday \nsecond')).toBe('call back Monday');
  });
  it('cuts long lines with an ellipsis', () => {
    const p = notePreview('x'.repeat(200), 10);
    expect(p).toHaveLength(10);
    expect(p.endsWith('…')).toBe(true);
  });
  it('is empty without a note', () => {
    expect(notePreview(undefined)).toBe('');
  });
});

describe('noteChanged', () => {
  it('ignores surrounding whitespace', () => {
    expect(noteChanged('hi', ' hi\n')).toBe(false);
  });
  it('treats a missing note as empty', () => {
    expect(noteChanged(undefined, '')).toBe(false);
    expect(noteChanged(undefined, 'a')).toBe(true);
  });
});
