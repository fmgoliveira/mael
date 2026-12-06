import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

// The Windows app's title bar: hidden until the pointer reaches the page's top margin.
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

test('the title bar pushes the page down when the top margin is hovered and lets go after', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await page.goto('/mail/all_inboxes');
  const app = page.locator('#app');
  // A pointer resting at (0, 0) when the page loads counts as hovering the top margin: move it away first.
  await page.mouse.move(600, 300);
  await expect(app).toHaveCSS('padding-top', '0px');
  await page.mouse.move(600, 4);
  await expect(app).toHaveCSS('padding-top', '32px');
  await page.getByRole('button', { name: 'Minimise' }).hover();
  await expect(app).toHaveCSS('padding-top', '32px');
  await page.mouse.move(600, 300);
  await expect(app).toHaveCSS('padding-top', '0px');
});

test('a keyboard user can reach the window buttons', async ({ page }) => {
  await page.goto('/mail/all_inboxes');
  await page.getByRole('button', { name: 'Close' }).focus();
  await expect(page.locator('#app')).toHaveCSS('padding-top', '32px');
});
