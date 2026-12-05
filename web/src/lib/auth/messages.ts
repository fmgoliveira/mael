import { ApiException } from '../api/client';

/** Turns a login failure into one sentence the person can act on. */
export function loginErrorMessage(e: unknown): string {
  if (e instanceof ApiException) {
    switch (e.code) {
      case 'invalid_credentials':
        return 'The email, password or code is not right. Check all three and try again.';
      case 'rate_limited':
        return e.retryAfter
          ? `Too many attempts. Try again in ${e.retryAfter} seconds.`
          : 'Too many attempts. Try again in a little while.';
      case 'network':
        return 'Cannot reach the server. Check your connection.';
      default:
        return e.message;
    }
  }
  return 'Something went wrong. Try again.';
}
