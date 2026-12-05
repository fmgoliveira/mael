import { api } from '../api';
import type { OAuthStartResponse } from '../proto/OAuthStartResponse';

/** Asks the server for the consent URL and sends the browser there. `accountId` reconnects one. */
export async function connectOAuth(
  provider: 'google' | 'microsoft',
  accountId: string | null,
): Promise<void> {
  const r = await api.post<OAuthStartResponse>(`/oauth/${provider}/start`, {
    account_id: accountId,
  });
  location.assign(r.url);
}
