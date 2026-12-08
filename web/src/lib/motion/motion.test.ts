import { afterEach, describe, expect, it, vi } from 'vitest';
import { currentLeave, dur, ease, flyOut, leaveVector, markLeave, sink } from './index';

afterEach(() => vi.unstubAllGlobals());

const rect = (left: number, top: number, width = 100, height = 32) =>
  ({ left, top, width, height }) as DOMRect;

describe('tokens', () => {
  it('fall back to the design values when the CSS variables are missing', () => {
    expect(dur('dur-base')).toBe(220);
    expect(ease('ease-in')).toBe('cubic-bezier(0.4, 0, 1, 1)');
  });
  it('read the CSS variables when present', () => {
    document.documentElement.style.setProperty('--dur-fast', '0.2s');
    expect(dur('dur-fast')).toBe(200);
    document.documentElement.style.removeProperty('--dur-fast');
  });
});

describe('leaving rows', () => {
  it('Done slides 24px toward the action side', () => {
    expect(leaveVector('done', rect(0, 0), null)).toEqual({ x: 24, y: 0 });
  });
  it('Snooze lifts and slides toward the nav item, capped', () => {
    const v = leaveVector('snooze', rect(400, 300), rect(10, 150, 180));
    expect(v.x).toBe(-160);
    expect(v.y).toBe(-126);
    const near = leaveVector('snooze', rect(100, 100), rect(60, 90));
    expect(near.x).toBeLessThan(0);
    expect(near.y).toBeLessThan(0);
  });
  it('reduced motion replaces movement with nothing but the fade', () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    expect(leaveVector('snooze', rect(400, 300), rect(10, 150))).toEqual({ x: 0, y: 0 });
  });
  it('the reason resets by itself', () => {
    vi.useFakeTimers();
    markLeave('snooze');
    expect(currentLeave()).toBe('snooze');
    vi.advanceTimersByTime(600);
    expect(currentLeave()).toBe('done');
    vi.useRealTimers();
  });
});

describe('sink', () => {
  it('moves only transform and opacity', () => {
    const t = sink(document.body);
    expect(t.duration).toBe(320);
    const css = t.css(0.5, 0.5);
    expect(css).toMatch(/opacity/);
    expect(css).toMatch(/transform/);
    expect(css).not.toMatch(/height|width|filter|shadow/);
  });
  it('is a 100ms fade under reduced motion', () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    const t = sink(document.body);
    expect(t.duration).toBe(100);
    expect(t.css(0.5, 0.5)).not.toMatch(/transform/);
  });
});

describe('flyOut', () => {
  it('animates up and to the right with the spring curve', () => {
    const animate = vi.fn();
    flyOut({ animate } as unknown as Element);
    const [frames, opts] = animate.mock.calls[0]!;
    expect(frames[1].transform).toBe('translate(28px, -28px)');
    expect(opts.duration).toBe(220);
    expect(opts.easing).toContain('1.4');
  });
  it('ignores a missing element', () => {
    expect(() => flyOut(null)).not.toThrow();
  });
});
