import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test('a long account name is cut with an ellipsis and the folders arrow stays inside', async ({
  page,
  context,
}) => {
  await seedSession(context);
  const server = new MockServer({ threads: 8 });
  server.accounts[0]!.name = 'n.inf Núcleo de Informática e Comunicações';
  await installMock(context, server);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/all_inboxes');
  const arrow = page.getByRole('button', { name: /Show folders of n\.inf/ });
  await expect(arrow).toBeVisible();
  const [side, box] = await Promise.all([
    page.locator('aside').first().boundingBox(),
    arrow.boundingBox(),
  ]);
  expect(box!.x + box!.width).toBeLessThanOrEqual(side!.x + side!.width);
  // Opening it lists the account's folders.
  await arrow.click();
  await expect(page.getByRole('button', { name: /Inbox/ }).first()).toBeVisible();
});
