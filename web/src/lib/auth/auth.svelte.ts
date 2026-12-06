import { api, ApiException, onSignedOut, tokenStore, sessionFromPair } from '../api';
import type { LoginRequest } from '../proto/LoginRequest';
import type { TokenPair } from '../proto/TokenPair';
import { clientPlatform } from '../platform';
import { router } from '../router.svelte';

/** A short name for this browser, shown in Settings › Devices. */
export function deviceName(ua = navigator.userAgent): string {
  const browser = /Edg\//.test(ua)
    ? 'Edge'
    : /Firefox\//.test(ua)
      ? 'Firefox'
      : /Chrome\//.test(ua)
        ? 'Chrome'
        : /Safari\//.test(ua)
          ? 'Safari'
          : 'Browser';
  const os = /Windows/.test(ua)
    ? 'Windows'
    : /Android/.test(ua)
      ? 'Android'
      : /iPhone|iPad/.test(ua)
        ? 'iOS'
        : /Mac OS X/.test(ua)
          ? 'macOS'
          : /Linux/.test(ua)
            ? 'Linux'
            : '';
  return os ? `${browser} on ${os}` : browser;
}

class Auth {
  /** True while a session is stored. Sign-out in any tab flips it everywhere. */
  signedIn = $state(tokenStore.load() !== null);

  constructor() {
    onSignedOut(() => this.endLocally());
    // Another tab signed in or out.
    addEventListener('storage', (e) => {
      if (e.key !== 'mael.session') return;
      const has = tokenStore.load() !== null;
      if (has !== this.signedIn) {
        this.signedIn = has;
        if (!has) router.go({ name: 'login' }, true);
      }
    });
  }

  /** Password + TOTP login. Throws `ApiException` (`invalid_credentials`, `rate_limited`, `network`). */
  async login(email: string, password: string, totp: string): Promise<void> {
    const body: LoginRequest = {
      email: email.trim(),
      password,
      totp: totp.replace(/\s+/g, ''),
      device_name: deviceName(),
      platform: clientPlatform(),
    };
    const pair = await api.anonymous<TokenPair>('POST', '/auth/login', body);
    tokenStore.save(sessionFromPair(pair));
    this.signedIn = true;
  }

  /** Signs this device out on the server (best effort) and locally. */
  async logout(): Promise<void> {
    try {
      await api.post('/auth/logout');
    } catch (e) {
      if (!(e instanceof ApiException)) throw e;
    }
    this.endLocally();
  }

  /** Drops the local session without telling the server (it already revoked it, or we are offline). */
  endLocally(): void {
    tokenStore.clear();
    this.signedIn = false;
    router.go({ name: 'login' }, true);
  }
}

export const auth = new Auth();
