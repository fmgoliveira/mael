import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test('typing in the search box is never overwritten by an older query', async ({
  page,
  context,
}) => {
  await seedSession(context);
  await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/search:');
  const box = page.getByRole('searchbox', { name: 'Search mail' });
  await expect(box).toBeVisible();
  // Slower than a keystroke, faster than the pause that triggers a search: the route updates
  // while typing continues.
  await box.pressSequentially('from:ann has:attachment budget', { delay: 90 });
  await page.waitForTimeout(600);
  await expect(box).toHaveValue('from:ann has:attachment budget');
  await expect(page).toHaveURL(/search%3Afrom%3Aann/);
});
