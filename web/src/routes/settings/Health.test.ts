import { mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { health } from '../../lib/health.svelte';
import type { StatusResponse } from '../../lib/proto/StatusResponse';
import Health from './Health.svelte';

let cmp: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

const status = (over: Partial<StatusResponse> = {}): StatusResponse =>
  ({
    attention: {
      level: 'error',
      reasons: [
        { code: 'auth_error', message: 'Work needs to be reconnected.', account_id: 'a1' },
        { code: 'jobs_failing', message: '1 background job(s) are failing.', account_id: null },
      ],
    },
    server: {
      version: '1.2.3',
      uptime_seconds: 120,
      db_bytes: 2048,
      blob_bytes: null,
      search_index_bytes: 0,
      message_count: 42,
      public_host: 'mail.example.com',
    },
    accounts: [
      {
        id: 'a1',
        name: 'Work',
        email: 'me@work.test',
        provider: 'gmail',
        status: 'auth_error',
        status_detail: 'Google rejected the token',
        last_synced_at: Date.now() - 600_000,
        mailboxes: [{ name: 'INBOX', role: 'inbox', last_synced_at: Date.now() - 600_000 }],
        bodies_missing: 12,
        backfill: 'paused',
        quota_events_24h: 2,
        recent_quota_events: [
          { kind: 'rate_limited', detail: 'rate limited: slow down', at: Date.now() },
        ],
      },
    ],
    jobs: {
      by_kind: [{ kind: 'reminder', pending: 1, retrying: 1, failed: 0 }],
      oldest_due_age_seconds: 300,
      recent_failures: [{ kind: 'reminder', error: 'boom', at: Date.now(), permanent: false }],
    },
    outbox: { pending: 0, scheduled: 2, failed: 1 },
    push: {
      fcm_configured: true,
      devices: [
        {
          device: 'Pixel',
          platform: 'android',
          last_success_at: null,
          last_failure_at: Date.now(),
          last_failure_reason: 'FCM answered 500',
        },
      ],
      skipped_24h: [{ reason: 'muted', count: 3 }],
    },
    ...over,
  }) as StatusResponse;

beforeEach(() => {
  target = document.body.appendChild(document.createElement('div'));
});
afterEach(() => {
  if (cmp) unmount(cmp);
  cmp = undefined;
  target.remove();
  health.status = null;
  vi.restoreAllMocks();
});
const flush = async () => {
  for (let i = 0; i < 6; i++) await tick();
};

describe('server health page', () => {
  it('shows what is wrong, per section, and offers Reconnect', async () => {
    vi.spyOn(api, 'get').mockResolvedValue(status());
    cmp = mount(Health, { target });
    await flush();
    const text = target.textContent ?? '';
    expect(text).toContain('Something needs your attention');
    expect(text).toContain('Work needs to be reconnected.');
    expect(text).toContain('Throttled 2 times');
    expect(text).toContain('1 retrying');
    expect(text).toContain('1 failed');
    expect(text).toContain('FCM answered 500');
    expect(text).toContain('3× muted');
    expect(text).toContain('mail.example.com');
    expect(
      [...target.querySelectorAll('button')].some((b) => b.textContent?.trim() === 'Reconnect'),
    ).toBe(true);
  });

  it('expands an account to show provider errors', async () => {
    vi.spyOn(api, 'get').mockResolvedValue(status());
    cmp = mount(Health, { target });
    await flush();
    expect(target.textContent).not.toContain('Google rejected the token');
    (target.querySelector('[aria-label="Details for Work"]') as HTMLButtonElement).click();
    await flush();
    expect(target.textContent).toContain('Google rejected the token');
    expect(target.textContent).toContain('INBOX');
  });

  it('refreshes on demand and drives the shared level', async () => {
    const get = vi
      .spyOn(api, 'get')
      .mockResolvedValue(status({ attention: { level: 'ok', reasons: [] } }));
    cmp = mount(Health, { target });
    await flush();
    expect(health.level).toBe('ok');
    const before = get.mock.calls.length;
    (
      [...target.querySelectorAll('button')].find((b) =>
        /Refresh/.test(b.textContent ?? ''),
      ) as HTMLButtonElement
    ).click();
    await flush();
    expect(get.mock.calls.length).toBe(before + 1);
    expect(target.textContent).toContain('Everything is working');
  });
});
