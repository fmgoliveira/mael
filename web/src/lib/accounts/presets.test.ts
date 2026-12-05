import { describe, expect, it } from 'vitest';
import { PRESETS, defaultPort, presetForEmail, statusText } from './presets';

describe('presets', () => {
  it('picks a preset from the address domain', () => {
    expect(presetForEmail('a@icloud.com')?.id).toBe('icloud');
    expect(presetForEmail('a@me.com')?.id).toBe('icloud');
    expect(presetForEmail('a@yahoo.co.uk')?.id).toBe('yahoo');
    expect(presetForEmail('a@fastmail.com')?.id).toBe('fastmail');
    expect(presetForEmail('a@example.org')).toBeUndefined();
    expect(presetForEmail('nonsense')).toBeUndefined();
  });
  it('never offers an unencrypted preset', () => {
    for (const p of PRESETS) {
      expect(p.imapSecurity).not.toBe('plain');
      expect(p.smtpSecurity).not.toBe('plain');
    }
  });
  it('knows default ports', () => {
    expect(defaultPort('imap', 'tls')).toBe(993);
    expect(defaultPort('smtp', 'starttls')).toBe(587);
    expect(defaultPort('smtp', 'tls')).toBe(465);
  });
  it('explains statuses', () => {
    expect(statusText('auth_error').tone).toBe('bad');
    expect(statusText('auth_error').text).toMatch(/password/);
    expect(statusText('ok').tone).toBe('ok');
  });
});
