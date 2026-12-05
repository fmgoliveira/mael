import { beforeEach, describe, expect, it, vi } from 'vitest';

describe('settings', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.resetModules();
  });

  it('defaults to single page, expanded sidebar and Smart Inbox rows', async () => {
    const { settings } = await import('./settings.svelte');
    expect(settings.value.layout).toBe('single');
    expect(settings.value.sidebarCollapsed).toBe(false);
    expect(settings.value.smartInbox).toBe('rows');
  });

  it('migrates the old `groups` Smart Inbox mode to `rows`', async () => {
    localStorage.setItem('mael.settings', JSON.stringify({ smartInbox: 'groups' }));
    const { settings } = await import('./settings.svelte');
    expect(settings.value.smartInbox).toBe('rows');
  });

  it('toggles and remembers the collapsed sidebar', async () => {
    const { settings } = await import('./settings.svelte');
    settings.toggleSidebar();
    expect(settings.value.sidebarCollapsed).toBe(true);
    expect(JSON.parse(localStorage.getItem('mael.settings')!).sidebarCollapsed).toBe(true);
  });
});
