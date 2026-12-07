import { expect, test } from '@playwright/test';
import { MockServer, installMock, seedSession } from './mock';

test('search operators become chips and typing is never overwritten by an older query', async ({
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
  // Finished operators became chips; the free text stayed in the box.
  await expect(box).toHaveValue('budget');
  await expect(page.getByRole('button', { name: 'Remove from:ann' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Remove has:attachment' })).toBeVisible();
  await expect(page).toHaveURL(/search%3Afrom%3Aann%20has%3Aattachment%20budget/);
  // Backspace at the start turns the last chip back into text.
  await box.press('Home');
  await box.press('Backspace');
  await expect(box).toHaveValue('has:attachment budget');
});

test('picking a contact suggestion adds it as a chip and searches for it', async ({
  page,
  context,
}) => {
  await seedSession(context);
  const server = await installMock(context, new MockServer({ threads: 8 }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/mail/search:');
  const box = page.getByRole('searchbox', { name: 'Search mail' });
  for (const how of ['click', 'Enter', 'Tab'] as const) {
    await box.pressSequentially('from:jlei', { delay: 40 });
    const option = page.getByRole('option').filter({ hasText: 'Joana Leite' });
    await expect(option).toBeVisible();
    if (how === 'click') await option.click();
    else await box.press(how);
    await expect(
      page.getByRole('button', { name: 'Remove from:jleite@example.com' }),
    ).toBeVisible();
    await expect(box).toHaveValue('');
    await expect(box).toBeFocused();
    await expect(page).toHaveURL(/search%3Afrom%3Ajleite%40example\.com$/);
    await expect.poll(() => server.searches.at(-1)).toBe('from:jleite@example.com');
    await expect(page.locator('[data-thread-id]').first()).toBeVisible();
    await page.getByRole('button', { name: 'Remove from:jleite@example.com' }).click();
  }
});
