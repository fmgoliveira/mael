import { afterEach, describe, expect, it, vi } from 'vitest';
import { copyText, toastBodyWithCode } from './code';

afterEach(() => vi.unstubAllGlobals());

describe('copyText', () => {
  it('writes to the clipboard', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { clipboard: { writeText } });
    expect(await copyText('482913')).toBe(true);
    expect(writeText).toHaveBeenCalledWith('482913');
  });
  it('reports a refused copy', async () => {
    vi.stubGlobal('navigator', {
      clipboard: { writeText: vi.fn().mockRejectedValue(new Error('no')) },
    });
    expect(await copyText('1')).toBe(false);
  });
});

describe('toastBodyWithCode', () => {
  it('shows the code in front of the subject when there is one', () => {
    expect(toastBodyWithCode('Your sign-in code', '482913')).toBe(
      'Code 482913 · Your sign-in code',
    );
    expect(toastBodyWithCode('Lunch?', null)).toBe('Lunch?');
  });
});
