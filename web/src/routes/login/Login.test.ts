import { mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Login from './Login.svelte';
import { auth } from '../../lib/auth/auth.svelte';
import { ApiException } from '../../lib/api/client';

let cmp: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

beforeEach(() => {
  target = document.body.appendChild(document.createElement('div'));
});
afterEach(() => {
  if (cmp) unmount(cmp);
  cmp = undefined;
  target.remove();
  vi.restoreAllMocks();
});

async function type(el: HTMLInputElement, value: string) {
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  await tick();
}

function render(onsuccess = vi.fn()) {
  cmp = mount(Login, { target, props: { onsuccess } });
  return onsuccess;
}

describe('Login two-step form', () => {
  it('asks for email and password first, then the code', async () => {
    render();
    expect(target.querySelector('input[type=email]')).not.toBeNull();
    expect(target.querySelector('.code')).toBeNull();
    await type(target.querySelector('input[type=email]')!, 'me@example.com');
    await type(target.querySelector('input[type=password]')!, 'hunter2hunter2');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await tick();
    expect(target.querySelector('.code')).not.toBeNull();
    expect(target.textContent).toContain('6-digit code');
  });

  it('submits all three values once the sixth digit is typed and calls onsuccess', async () => {
    const login = vi.spyOn(auth, 'login').mockResolvedValue();
    const onsuccess = render();
    await type(target.querySelector('input[type=email]')!, 'me@example.com');
    await type(target.querySelector('input[type=password]')!, 'pw');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await tick();
    await type(target.querySelector('.code')!, '123456');
    await tick();
    expect(login).toHaveBeenCalledWith('me@example.com', 'pw', '123456');
    expect(onsuccess).toHaveBeenCalled();
  });

  it('shows a clear error and clears the code on bad credentials', async () => {
    vi.spyOn(auth, 'login').mockRejectedValue(new ApiException(401, 'invalid_credentials', 'x'));
    const onsuccess = render();
    await type(target.querySelector('input[type=email]')!, 'me@example.com');
    await type(target.querySelector('input[type=password]')!, 'pw');
    target.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await tick();
    await type(target.querySelector('.code')!, '000000');
    await tick();
    await tick();
    expect(target.querySelector('[role=alert]')?.textContent).toContain('not right');
    expect((target.querySelector('.code') as HTMLInputElement).value).toBe('');
    expect(onsuccess).not.toHaveBeenCalled();
  });
});
