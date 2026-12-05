import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
  await installMock(context, new MockServer({ threads: 30 }));
});

test('shows three panes on a wide screen', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByRole('navigation', { name: 'Mailboxes' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Messages' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Reader' })).toBeVisible();
  await page.screenshot({ path: 'test-results/shell-wide.png' });
});

test('collapses the sidebar to a rail on medium screens', async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 700 });
  await page.goto('/mail/all_inboxes');
  const nav = page.getByRole('navigation', { name: 'Mailboxes' });
  await expect(nav).toBeVisible();
  expect((await nav.boundingBox())!.width).toBeLessThanOrEqual(56);
});

test('shows one pane at 360 px without horizontal scroll', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByRole('region', { name: 'Messages' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Reader' })).toHaveCount(0);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  );
  expect(overflow).toBe(false);
  await page.getByRole('button', { name: 'Open menu' }).click();
  await expect(page.getByRole('navigation', { name: 'Mailboxes' })).toBeVisible();
});

test('resizing the list pane persists across reloads', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const handle = page.getByRole('slider', { name: 'Resize message list' });
  await handle.focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(handle).toHaveAttribute('aria-valuenow', '412');
  await page.reload();
  await expect(page.getByRole('slider', { name: 'Resize message list' })).toHaveAttribute(
    'aria-valuenow',
    '412',
  );
});
