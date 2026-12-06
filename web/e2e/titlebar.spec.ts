import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

// The Windows app's window buttons: hidden until the pointer reaches the page's top margin.
test.beforeEach(async ({ context }) => {
  await seedSession(context);
  await installMock(context, new MockServer({ threads: 10 }));
  await context.addInitScript(() => {
    localStorage.setItem('mael.server', location.origin);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
      invoke: async (cmd: string) => {
        if (cmd.startsWith('cache')) throw new Error('no cache');
        if (cmd === 'desktop_prefs_get')
          return { close_to_tray: true, autostart: false, notifications: true, cache_cap_mb: 2048 };
        if (cmd === 'take_pending_links') return [];
        return false;
      },
      transformCallback: () => 1,
    };
  });
});

test('window buttons appear when the top margin is hovered and fade away after', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await page.goto('/mail/all_inboxes');
  const controls = page.locator('.controls');
  await expect(controls).toHaveCSS('opacity', '0');
  await page.mouse.move(600, 4);
  await expect(controls).toHaveCSS('opacity', '1');
  await page.getByRole('button', { name: 'Minimise' }).hover();
  await expect(controls).toHaveCSS('opacity', '1');
  await page.mouse.move(600, 300);
  await expect(controls).toHaveCSS('opacity', '0');
});

test('a keyboard user can reach the window buttons', async ({ page }) => {
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'Close' }).focus();
  await expect(page.locator('.controls')).toHaveCSS('opacity', '1');
});
