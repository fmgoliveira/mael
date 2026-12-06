import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installScrollbars } from './scrollbars';

let off: () => void;
beforeEach(() => {
  vi.useFakeTimers();
  document.body.innerHTML = '<div id="a"></div>';
  off = installScrollbars();
});
afterEach(() => {
  off();
  vi.useRealTimers();
});

describe('installScrollbars', () => {
  it('marks a scrolling element, then clears the mark', () => {
    const a = document.getElementById('a')!;
    a.dispatchEvent(new Event('scroll'));
    expect(a.hasAttribute('data-scrolling')).toBe(true);
    vi.advanceTimersByTime(500);
    a.dispatchEvent(new Event('scroll'));
    vi.advanceTimersByTime(500);
    expect(a.hasAttribute('data-scrolling'), 'a new scroll extends the time').toBe(true);
    vi.advanceTimersByTime(500);
    expect(a.hasAttribute('data-scrolling')).toBe(false);
  });
  it('marks the page itself when the document scrolls', () => {
    document.dispatchEvent(new Event('scroll'));
    expect(document.documentElement.hasAttribute('data-scrolling')).toBe(true);
  });
});
