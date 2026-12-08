import { describe, expect, it } from 'vitest';
import { formatInviteTime, inviteInstant } from './invite';

const t = (iso: string, time_zone: string | null = null, all_day = false) => ({
  iso,
  time_zone,
  all_day,
});

describe('inviteInstant', () => {
  it('reads UTC times as they are', () => {
    expect(inviteInstant(t('2024-12-05T15:00:00Z'))?.toISOString()).toBe(
      '2024-12-05T15:00:00.000Z',
    );
  });
  it('converts a named zone, winter and summer', () => {
    expect(inviteInstant(t('2024-12-05T15:00:00', 'America/New_York'))?.toISOString()).toBe(
      '2024-12-05T20:00:00.000Z',
    );
    expect(inviteInstant(t('2024-07-05T15:00:00', 'America/New_York'))?.toISOString()).toBe(
      '2024-07-05T19:00:00.000Z',
    );
    expect(inviteInstant(t('2024-12-05T15:00:00', 'Europe/Lisbon'))?.toISOString()).toBe(
      '2024-12-05T15:00:00.000Z',
    );
  });
  it('gives up on a zone name it does not know', () => {
    expect(inviteInstant(t('2024-12-05T15:00:00', 'W. Europe Standard Time'))).toBeNull();
  });
  it('reads floating times and whole days as local', () => {
    const d = inviteInstant(t('2024-12-05T15:00:00'))!;
    expect([d.getFullYear(), d.getMonth(), d.getDate(), d.getHours()]).toEqual([2024, 11, 5, 15]);
    const day = inviteInstant(t('2025-01-01', null, true))!;
    expect([day.getMonth(), day.getDate()]).toEqual([0, 1]);
  });
  it('rejects nonsense', () => {
    expect(inviteInstant(t('tomorrow'))).toBeNull();
  });
});

describe('formatInviteTime', () => {
  it('shows a range on one day', () => {
    const s = formatInviteTime(t('2024-12-05T15:00:00Z'), t('2024-12-05T15:30:00Z'), 'en-US');
    expect(s).toMatch(/Dec 5/);
    expect(s).toContain('–');
  });
  it('shows one date for a single whole day and a span for several', () => {
    expect(
      formatInviteTime(t('2025-01-01', null, true), t('2025-01-02', null, true), 'en-US'),
    ).toBe('Wed, Jan 1');
    expect(
      formatInviteTime(t('2025-01-01', null, true), t('2025-01-04', null, true), 'en-US'),
    ).toBe('Wed, Jan 1 – Fri, Jan 3');
  });
  it('falls back to the written time when the zone is unknown', () => {
    expect(formatInviteTime(t('2024-12-05T15:00:00', 'Mars/Base'), null)).toContain('Mars/Base');
  });
});
