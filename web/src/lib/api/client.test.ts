import { describe, expect, it, vi } from 'vitest';
import { ApiClient, ApiException, sessionFromPair, type Session } from './client';
import { MemoryTokenStore } from '../auth/storage';

const pair = (n: number) => ({
  access_token: `access-${n}`,
  access_expires_in: 900,
  refresh_token: `refresh-${n}`,
  device_id: 'dev',
});

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

function setup(
  handler: (url: string, init: RequestInit) => Response | Promise<Response>,
  start?: Session,
) {
  const store = new MemoryTokenStore(start ?? sessionFromPair(pair(1), 0));
  const fetchMock = vi.fn(async (url: string | URL | Request, init?: RequestInit) =>
    handler(String(url), init ?? {}),
  );
  const onSignedOut = vi.fn();
  const client = new ApiClient({
    store,
    fetch: fetchMock as unknown as typeof fetch,
    onSignedOut,
    now: () => 1_000,
  });
  return { store, client, fetchMock, onSignedOut };
}

describe('ApiClient', () => {
  it('sends the bearer token', async () => {
    const { client, fetchMock } = setup(() => json({ ok: true }));
    await client.get('/accounts');
    const init = fetchMock.mock.calls[0]![1]!;
    expect((init.headers as Record<string, string>).Authorization).toBe('Bearer access-1');
  });

  it('refreshes once on 401 and retries with the new token', async () => {
    const calls: string[] = [];
    const { client, store } = setup((url, init) => {
      calls.push(url);
      if (url.endsWith('/auth/refresh')) return json(pair(2));
      const auth = (init.headers as Record<string, string>).Authorization;
      return auth === 'Bearer access-2'
        ? json({ done: 1 })
        : json({ code: 'unauthorized', message: 'no' }, 401);
    });
    await expect(client.get('/accounts')).resolves.toEqual({ done: 1 });
    expect(calls.map((u) => u.replace('/api/v1', ''))).toEqual([
      '/accounts',
      '/auth/refresh',
      '/accounts',
    ]);
    expect(store.load()?.refreshToken).toBe('refresh-2');
  });

  it('shares one refresh between concurrent 401s', async () => {
    let refreshes = 0;
    const { client } = setup((url, init) => {
      if (url.endsWith('/auth/refresh')) {
        refreshes++;
        return json(pair(2));
      }
      const auth = (init.headers as Record<string, string>).Authorization;
      return auth === 'Bearer access-2'
        ? json({})
        : json({ code: 'unauthorized', message: '' }, 401);
    });
    await Promise.all([client.get('/a'), client.get('/b'), client.get('/c')]);
    expect(refreshes).toBe(1);
  });

  it('refreshes before the request when the access token expired', async () => {
    const start = { ...sessionFromPair(pair(1), 0), accessExpiresAt: 500 };
    const urls: string[] = [];
    const { client } = setup((url) => {
      urls.push(url.replace('/api/v1', ''));
      return url.endsWith('/auth/refresh') ? json(pair(2)) : json({});
    }, start);
    await client.get('/x');
    expect(urls).toEqual(['/auth/refresh', '/x']);
  });

  it('signs out and clears the session when refresh is rejected', async () => {
    const { client, store, onSignedOut } = setup((url) =>
      url.endsWith('/auth/refresh')
        ? json({ code: 'unauthorized', message: 'revoked' }, 401)
        : json({ code: 'unauthorized', message: '' }, 401),
    );
    await expect(client.get('/x')).rejects.toBeInstanceOf(ApiException);
    expect(store.load()).toBeNull();
    expect(onSignedOut).toHaveBeenCalledTimes(1);
  });

  it('keeps the session when refresh fails because the server is unreachable', async () => {
    const { client, store, onSignedOut } = setup((url) => {
      if (url.endsWith('/auth/refresh')) throw new TypeError('network');
      return json({ code: 'unauthorized', message: '' }, 401);
    });
    await expect(client.get('/x')).rejects.toMatchObject({ status: 401 });
    expect(store.load()).not.toBeNull();
    expect(onSignedOut).not.toHaveBeenCalled();
  });

  it('uses the tokens another tab already rotated instead of refreshing again', async () => {
    const stale = sessionFromPair(pair(1), 0);
    const fresh = { ...sessionFromPair(pair(2), 0), accessExpiresAt: 99_999 };
    let refreshes = 0;
    const { client, store } = setup(() => {
      refreshes++;
      return json(pair(3));
    }, fresh);
    const got = await client.refresh(stale);
    expect(got?.refreshToken).toBe('refresh-2');
    expect(refreshes).toBe(0);
    expect(store.load()?.refreshToken).toBe('refresh-2');
  });

  it('maps error bodies to ApiException', async () => {
    const { client } = setup(() =>
      json({ code: 'rate_limited', message: 'slow down', retry_after: 7 }, 429),
    );
    await expect(client.get('/x')).rejects.toMatchObject({
      status: 429,
      code: 'rate_limited',
      retryAfter: 7,
    });
  });
});
