import { mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { ApiException } from '../../lib/api/client';
import type { Account } from '../../lib/proto/Account';
import { mail } from '../../lib/sync/mail.svelte';
import Accounts from './Accounts.svelte';

let cmp: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

const acct = (over: Partial<Account> = {}): Account =>
  ({
    id: 'a1',
    name: 'Work',
    email: 'me@work.test',
    provider: 'imap',
    color: 1,
    status: 'ok',
    status_detail: null,
    position: 0,
    ...over,
  }) as Account;

beforeEach(() => {
  target = document.body.appendChild(document.createElement('div'));
  mail.applyAccount(acct());
});
afterEach(() => {
  if (cmp) unmount(cmp);
  cmp = undefined;
  target.remove();
  mail.dropAccount('a1');
  mail.dropAccount('a2');
  vi.restoreAllMocks();
});

async function type(el: HTMLInputElement, value: string) {
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  await tick();
}
const flush = async () => {
  for (let i = 0; i < 5; i++) await tick();
};
const button = (name: RegExp) =>
  [...target.querySelectorAll('button')].find((b) => name.test(b.textContent ?? '')) as
    HTMLButtonElement | undefined;

describe('account list', () => {
  it('changes the colour at once and keeps it when the server agrees', async () => {
    const patch = vi.spyOn(api, 'patch').mockResolvedValue(acct({ color: 4 }));
    cmp = mount(Accounts, { target });
    await tick();
    (target.querySelector('[aria-label="Colour 4"]') as HTMLButtonElement).click();
    await tick();
    // Optimistic: the shared store already has the new colour before the server answered.
    expect(mail.account('a1')?.color).toBe(4);
    expect(patch).toHaveBeenCalledWith('/accounts/a1', { color: 4 });
    await flush();
    expect(mail.account('a1')?.color).toBe(4);
  });

  it('puts the old colour back and says why when the server refuses', async () => {
    vi.spyOn(api, 'patch').mockRejectedValue(
      new ApiException(400, 'bad_request', 'color must be between 1 and 6'),
    );
    cmp = mount(Accounts, { target });
    await tick();
    (target.querySelector('[aria-label="Colour 5"]') as HTMLButtonElement).click();
    await flush();
    expect(mail.account('a1')?.color).toBe(1);
    expect(target.querySelector('[role=alert]')?.textContent).toContain('color must be');
  });

  it('renames on blur', async () => {
    const patch = vi.spyOn(api, 'patch').mockResolvedValue(acct({ name: 'Job' }));
    cmp = mount(Accounts, { target });
    await tick();
    const input = target.querySelector('input.name') as HTMLInputElement;
    await type(input, 'Job');
    input.dispatchEvent(new Event('blur'));
    await flush();
    expect(patch).toHaveBeenCalledWith('/accounts/a1', { name: 'Job' });
  });

  it('asks twice before removing and then drops the account', async () => {
    const del = vi.spyOn(api, 'delete').mockResolvedValue(undefined);
    cmp = mount(Accounts, { target });
    await tick();
    button(/^Remove$/)!.click();
    await tick();
    expect(del).not.toHaveBeenCalled();
    button(/Remove for sure/)!.click();
    await flush();
    expect(del).toHaveBeenCalledWith('/accounts/a1');
    expect(mail.account('a1')).toBeUndefined();
  });

  it('explains a rejected login on the account row', async () => {
    mail.applyAccount(acct({ status: 'auth_error' }));
    cmp = mount(Accounts, { target });
    await tick();
    expect(target.textContent).toContain('rejected the username or password');
  });
});

describe('add account form', () => {
  async function open() {
    cmp = mount(Accounts, { target });
    await tick();
    button(/Add account/)!.click();
    await tick();
  }
  const fill = async (email: string, password: string) => {
    await type(target.querySelector('input[type=email]')!, email);
    await type(target.querySelector('input[type=password]')!, password);
  };

  it('keeps Connect disabled until the form is complete', async () => {
    await open();
    expect(button(/Connect account/)!.disabled).toBe(true);
    await fill('me@icloud.com', 'abcd-efgh');
    expect(button(/Connect account/)!.disabled).toBe(false);
  });

  it('picks the preset from the address and fills the servers', async () => {
    const post = vi.spyOn(api, 'post').mockResolvedValue(acct({ id: 'a2', status: 'syncing' }));
    await open();
    await fill('me@icloud.com', 'abcd-efgh');
    expect(target.querySelector('[role=radio][aria-checked=true]')?.textContent).toBe('iCloud');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await flush();
    const body = post.mock.calls[0]![1] as {
      imap: { imap_host: string; smtp_port: number; username: string };
    };
    expect(body.imap.imap_host).toBe('imap.mail.me.com');
    expect(body.imap.smtp_port).toBe(587);
    expect(body.imap.username).toBe('me@icloud.com');
  });

  it('shows the server error text when the form is refused', async () => {
    vi.spyOn(api, 'post').mockRejectedValue(
      new ApiException(409, 'conflict', 'this account is already connected'),
    );
    await open();
    await fill('me@icloud.com', 'pw');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await flush();
    expect(target.querySelector('form [role=alert]')?.textContent).toContain('already connected');
  });

  it('turns a wrong password into a clear message and offers a retry', async () => {
    vi.spyOn(api, 'post').mockResolvedValue(
      acct({ id: 'a2', email: 'me@icloud.com', status: 'syncing' }),
    );
    const del = vi.spyOn(api, 'delete').mockResolvedValue(undefined);
    await open();
    await fill('me@icloud.com', 'wrong');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await flush();
    expect(target.textContent).toContain('Connecting');
    // The server's sync task reports the failed login through the account status.
    mail.applyAccount(acct({ id: 'a2', email: 'me@icloud.com', status: 'auth_error' }));
    await flush();
    const alert = [...target.querySelectorAll('[role=alert]')].map((e) => e.textContent).join(' ');
    expect(alert).toContain('rejected the username or password');
    button(/Remove and try again/)!.click();
    await flush();
    expect(del).toHaveBeenCalledWith('/accounts/a2');
    expect(target.querySelector('input[type=password]')).not.toBeNull();
  });
});
