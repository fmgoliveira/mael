import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test.beforeEach(async ({ context }) => {
  await seedSession(context);
  await installMock(context, new MockServer({ threads: 30 }));
});

const splitLayout = () => {
  if (!localStorage.getItem('mael.settings'))
    localStorage.setItem('mael.settings', JSON.stringify({ layout: 'split' }));
};

test('single page is the default: opening a conversation replaces the list', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  await expect(page.getByRole('region', { name: 'Messages' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Reader' })).toHaveCount(0);
  await page.locator('[data-thread-id]').first().click();
  await expect(page.getByRole('region', { name: 'Conversation' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Messages' })).toHaveCount(0);
  await expect(page.getByRole('toolbar', { name: 'Conversation actions' })).toBeVisible();
  await page.screenshot({ path: 'test-results/shell-conversation-page.png' });
  // The sidebar's inbox item and Esc both go back to the list.
  await page.keyboard.press('Escape');
  await expect(page.getByRole('region', { name: 'Messages' })).toBeVisible();
});

test('the sidebar collapses to icons, remembers it, and shows a tooltip', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const nav = page.getByRole('navigation', { name: 'Mailboxes' });
  await expect.poll(async () => (await nav.boundingBox())?.width).toBeGreaterThan(200);
  await page.getByRole('button', { name: 'Collapse sidebar' }).click();
  await expect.poll(async () => (await nav.boundingBox())?.width).toBeLessThanOrEqual(64);
  await page.screenshot({ path: 'test-results/shell-collapsed.png' });
  // Every icon button in the rail is centred on the same line.
  const centre = async (name: string) => {
    const b = await page.getByRole('button', { name, exact: true }).first().boundingBox();
    return b!.x + b!.width / 2;
  };
  const compose = await centre('Compose');
  for (const name of ['Search', 'Pinned', 'Sent']) {
    expect(Math.abs((await centre(name)) - compose), name).toBeLessThan(1);
  }
  await nav.getByRole('button', { name: 'Pinned', exact: true }).hover();
  await expect(page.getByRole('tooltip')).toHaveText('Pinned');
  await page.reload();
  await expect.poll(async () => (await nav.boundingBox())?.width).toBeLessThanOrEqual(64);
  await page.keyboard.press('[');
  await expect.poll(async () => (await nav.boundingBox())?.width).toBeGreaterThan(200);
});

test('split view shows the list and the reader side by side', async ({ page, context }) => {
  await context.addInitScript(splitLayout);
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
  expect((await nav.boundingBox())!.width).toBeLessThanOrEqual(64);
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

test('resizing the list pane persists across reloads', async ({ page, context }) => {
  await context.addInitScript(splitLayout);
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
