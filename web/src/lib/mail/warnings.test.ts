import { describe, expect, it } from 'vitest';
import { dismissWarnings, isDismissed, warningText } from './warnings';

describe('warningText', () => {
  it('names the detail in plain words', () => {
    expect(warningText({ kind: 'lookalike_domain', detail: 'paypal.com' })).toContain('paypal.com');
    expect(warningText({ kind: 'auth_failed', detail: 'DKIM' })).toContain('DKIM');
    expect(warningText({ kind: 'reply_to_mismatch', detail: null })).toContain('another domain');
  });
});

describe('dismissed banners', () => {
  it('remembers a dismissed message for the session', () => {
    expect(isDismissed('m1')).toBe(false);
    dismissWarnings('m1');
    expect(isDismissed('m1')).toBe(true);
    expect(isDismissed('m2')).toBe(false);
  });
});
