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

/** What to tell the person when the provider sent them back with `oauth_error`. */
export function oauthMessage(code: string, detail: string | null): string {
  const why = detail ? ` (${detail})` : '';
  switch (code) {
    case 'denied':
      return 'Sign-in was cancelled.';
    case 'expired':
      return 'The sign-in took too long or was opened twice. Try again.';
    case 'unreachable':
      return `Your Mael server could not reach the provider${why}. Try again in a moment.`;
    case 'exchange':
      return `The provider refused the sign-in${why}. Check the client ID, client secret and redirect URI against the setup guide.`;
    case 'profile':
      return `Signed in, but the provider would not share your email address${why}. Check that the account's scopes include email.`;
    case 'no_refresh_token':
      return 'The provider did not grant lasting access. Remove Mael from your account permissions and sign in again.';
    case 'wrong_account':
      return 'You signed in with a different account than the one being reconnected.';
    default:
      return `Sign-in failed${why}. The server log has the details (look for "oauth sign-in did not complete").`;
  }
}
