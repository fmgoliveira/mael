import { describe, expect, it } from 'vitest';
import { DEFAULT_QUIET, decide, isQuiet, policyFrom, type NotifyPolicy } from './policy';

// 2024-12-04 (Wednesday) 23:30 UTC.
const WED_2330 = 1_733_355_000_000;
const HOUR = 3_600_000;
const night = { ...DEFAULT_QUIET, enabled: true };
const base = (over: Partial<NotifyPolicy> = {}): NotifyPolicy => ({
  ...policyFrom({}),
  ...over,
});

describe('quiet hours', () => {
  it('suppress overnight and resume after', () => {
    expect(isQuiet(night, WED_2330)).toBe(true);
    expect(isQuiet(night, WED_2330 + 6 * HOUR)).toBe(true); // Thu 05:30
    expect(isQuiet(night, WED_2330 + 8 * HOUR)).toBe(false); // Thu 07:30
    expect(isQuiet(night, WED_2330 - 3 * HOUR)).toBe(false); // Wed 20:30
  });
  it('days pick the day the window starts on', () => {
    const wed = { ...night, days: [2] };
    expect(isQuiet(wed, WED_2330)).toBe(true);
    expect(isQuiet(wed, WED_2330 + 6 * HOUR)).toBe(true);
    expect(isQuiet(wed, WED_2330 + 24 * HOUR)).toBe(false);
  });
  it('follow the offset', () => {
    const lisbonSummer = { ...night, utc_offset_min: 120 };
    expect(isQuiet(lisbonSummer, WED_2330)).toBe(true);
    expect(isQuiet(lisbonSummer, WED_2330 + 6.5 * HOUR)).toBe(false);
  });
  it('are off when disabled or empty', () => {
    expect(isQuiet({ ...night, enabled: false }, WED_2330)).toBe(false);
    expect(isQuiet({ ...night, start_min: 60, end_min: 60 }, WED_2330)).toBe(false);
    expect(isQuiet(null, WED_2330)).toBe(false);
  });
});

describe('decide', () => {
  it('defaults to people and invitations', () => {
    const p = base();
    expect(decide(p, 'a', 'people', [], 0).notify).toBe(true);
    expect(decide(p, 'a', 'invitations', [], 0).notify).toBe(true);
    expect(decide(p, 'a', 'newsletters', [], 0)).toEqual({
      notify: false,
      reason: 'category turned off',
    });
  });
  it('a muted account is silent, but a VIP always gets through', () => {
    const p = base({ mutedAccounts: ['a1'], vips: ['boss@work.test'], quiet: night });
    expect(decide(p, 'a1', 'people', ['x@y.z'], WED_2330).notify).toBe(false);
    expect(decide(p, 'a1', 'notifications', ['Boss@Work.test'], WED_2330).notify).toBe(true);
  });
  it('quiet hours suppress and then resume', () => {
    const p = base({ quiet: night });
    expect(decide(p, 'a', 'people', [], WED_2330)).toEqual({
      notify: false,
      reason: 'quiet hours',
    });
    expect(decide(p, 'a', 'people', [], WED_2330 + 8 * HOUR).notify).toBe(true);
  });
});

describe('policyFrom', () => {
  it('reads synced preferences and ignores malformed ones', () => {
    const p = policyFrom({
      'notify.categories': ['notifications'],
      'notify.vips': [' Boss@Work.test '],
      'notify.quiet': {
        enabled: true,
        start_min: 60,
        end_min: 120,
        days: [0, 'x'],
        utc_offset_min: 60,
      },
    });
    expect(p.categories).toEqual(['notifications']);
    expect(p.vips).toEqual(['boss@work.test']);
    expect(p.quiet).toEqual({
      enabled: true,
      start_min: 60,
      end_min: 120,
      days: [0],
      utc_offset_min: 60,
    });
    expect(policyFrom({ 'notify.categories': 5, 'notify.quiet': 'x' })).toEqual(policyFrom({}));
  });
});
